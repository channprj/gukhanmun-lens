import AppKit
import os
@preconcurrency import ScreenCaptureKit

/// The library's handle. The library does its own locking between the two queues that call it.
struct Engine: @unchecked Sendable {
    let lens: OpaquePointer
}

// Shared by all streams, so that the library never gets two lens_follow or two lens_read calls at once.
private let frames = DispatchQueue(label: "frames", qos: .userInteractive)
private let reads = DispatchQueue(label: "reads", qos: .userInitiated)

/// The number of the capture that may feed the library and draw. Any other is over.
let wanted = OSAllocatedUnfairLock(initialState: 0)
/// A frame, and the number of the capture that it came from.
private struct Shot: @unchecked Sendable {
    let number: Int
    let picture: CVPixelBuffer?
}

/// The frame that the library got last, which is what everything it shows is about.
private let latest = OSAllocatedUnfairLock(initialState: Shot(number: 0, picture: nil))
/// Whether a lens_read is waiting for its turn. One is enough, since it reads whatever frame is newest by then.
private let waiting = OSAllocatedUnfairLock(initialState: false)

/// `context` points at the `Shot` that lens_follow got, and is null from lens_read. The library makes one call at a time.
private func show(context: UnsafeMutableRawPointer?, patches: UnsafePointer<LensPatch>?, count: Int) {
    let new = context?.assumingMemoryBound(to: Shot.self).pointee
    let shot = latest.withLock { latest in
        latest = new ?? latest
        return latest
    }
    let copy = UnsafeBufferPointer(start: patches, count: count).map(Patch.init)
    DispatchQueue.main.async {
        MainActor.assumeIsolated { (NSApp.delegate as? App)?.show(copy, on: shot.picture, from: shot.number) }
    }
}

/// One stream of one area. SCStream does not keep its output alive, so the lens holds this for as long as it runs.
final class Capture: NSObject, SCStreamOutput, SCStreamDelegate, Sendable {
    @MainActor private var stream: SCStream?
    private let number: Int
    private let engine: Engine
    private let scale: Int

    init(number: Int, engine: Engine, scale: Int) {
        (self.number, self.engine, self.scale) = (number, engine, scale)
    }

    /// Streams the display's own pixels under `area`, without the windows of this app.
    @MainActor func start(area: CGRect, on screen: NSScreen) async throws {
        // The lens is on the screen by now. Asking for all windows takes a second when thousands have piled up.
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        // Without this app in the list the lens would read what it drew, so there is no stream then.
        guard let display = content.displays.first(where: { $0.displayID == screen.number }),
              let own = content.applications.first(where: { $0.processID == getpid() })
        else { throw CocoaError(.featureUnsupported) }

        let configuration = SCStreamConfiguration()
        configuration.sourceRect = CGRect(
            x: area.minX - screen.frame.minX, y: screen.frame.maxY - area.maxY,
            width: area.width, height: area.height)
        configuration.width = Int(area.width) * scale
        configuration.height = Int(area.height) * scale
        configuration.pixelFormat = kCVPixelFormatType_32BGRA
        configuration.colorSpaceName = CGColorSpace.sRGB
        configuration.showsCursor = false
        configuration.capturesAudio = false
        configuration.minimumFrameInterval = .zero  // As often as the display changes.
        configuration.queueDepth = 5  // The lens shows one, and the next is on its way to the screen.

        let filter = SCContentFilter(display: display, excludingApplications: [own], exceptingWindows: [])
        let stream = SCStream(filter: filter, configuration: configuration, delegate: self)
        try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: frames)
        self.stream = stream
        try await stream.startCapture()
        // It may have been stopped while it was starting.
        if wanted.withLock({ $0 }) != number { try? await stream.stopCapture() }
    }

    @MainActor func stop() {
        guard let stream else { return }
        self.stream = nil
        latest.withLock { $0 = Shot(number: 0, picture: nil) }
        Task { try? await stream.stopCapture() }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard wanted.withLock({ $0 }) == number,
              let attachments = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                  as? [[SCStreamFrameInfo: Any]],
              let status = attachments.first?[.status] as? Int, SCFrameStatus(rawValue: status) == .complete,
              let pixels = sample.imageBuffer
        else { return }

        CVPixelBufferLockBaseAddress(pixels, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixels, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(pixels) else { return }
        var shot = Shot(number: number, picture: pixels)
        // The same frame comes again when something else on the display changes, and that can be the lens itself.
        let isFirst = latest.withLock { $0.number != number }
        lens_follow(
            engine.lens, base.assumingMemoryBound(to: UInt8.self), CVPixelBufferGetBytesPerRow(pixels),
            0, 0, UInt32(CVPixelBufferGetWidth(pixels)), UInt32(CVPixelBufferGetHeight(pixels)), UInt32(scale),
            isFirst, show, &shot)
        read()
    }

    /// Reads what is new on the screen, unless a read already waits for its turn.
    private func read() {
        let queued = waiting.withLock { waiting in
            defer { waiting = true }
            return waiting
        }
        if queued { return }
        reads.async { [self] in
            waiting.withLock { $0 = false }
            let succeeded = lens_read(engine.lens, show, nil)
            let number = latest.withLock { $0.number }
            DispatchQueue.main.async {
                MainActor.assumeIsolated { (NSApp.delegate as? App)?.read(number, succeeded: succeeded) }
            }
            if succeeded { return }
            // No frame comes from a screen that stays as it is, so the next try has to come from here.
            reads.asyncAfter(deadline: .now() + 2) { [self] in
                if wanted.withLock({ $0 }) == self.number { read() }
            }
        }
    }

    func stream(_ stream: SCStream, didStopWithError error: any Error) {
        DispatchQueue.main.async { [number] in
            MainActor.assumeIsolated { (NSApp.delegate as? App)?.stopped(number, error) }
        }
    }
}
