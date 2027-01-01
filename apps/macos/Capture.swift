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

/// What a lens shows: a picture of its display and the words that were found on it, or nothing.
struct Shot: @unchecked Sendable {
    /// The capture that it came from.
    var number = 0
    var picture: CVPixelBuffer?
    var patches: [Patch] = []
}

/// The newest picture that the library knows, with its words, and whether the main thread was told of it.
private let latest = OSAllocatedUnfairLock(initialState: (shot: Shot(), isTold: false))
/// Whether a lens_read is waiting for its turn. One is enough, since it reads whatever frame is newest by then.
private let waiting = OSAllocatedUnfairLock(initialState: false)

/// What there is to show now. The words and the picture of a shot always belong together.
func newest() -> Shot {
    latest.withLock { latest in
        latest.isTold = false
        return latest.shot
    }
}

/// `context` points at the `Shot` that lens_follow got, and is null from lens_read. The library makes one call at a time.
private func show(context: UnsafeMutableRawPointer?, patches: UnsafePointer<LensPatch>?, count: Int) {
    let new = context?.assumingMemoryBound(to: Shot.self).pointee
    let copy = UnsafeBufferPointer(start: patches, count: count).map(Patch.init)
    // The main thread shows what is newest when it gets there, so it is told once.
    let isTold = latest.withLock { latest in
        if let new {
            // A capture that is over must not keep a picture of the whole display here.
            guard new.number == wanted.withLock({ $0 }) else { return true }
            latest.shot = new
        }
        latest.shot.patches = copy
        defer { latest.isTold = true }
        return latest.isTold
    }
    if isTold { return }
    DispatchQueue.main.async {
        MainActor.assumeIsolated { (NSApp.delegate as? App)?.show() }
    }
}

/// One stream of one display, for a lens that is anywhere on it. SCStream does not keep its output alive, so the lens holds
/// this for as long as it runs.
final class Capture: NSObject, SCStreamOutput, SCStreamDelegate, Sendable {
    /// Points around the lens that are read too. A line is found well only with 48 points around it, and a page under two
    /// fingers goes about a thousand points in a second, so a line has an eighth of a second to become hangul before it comes
    /// into the lens. A page in columns goes sideways.
    private static let margin: CGFloat = 128

    private struct State: @unchecked Sendable {
        var area: CGRect
        /// The newest picture, and the places in it that changed since the library was asked last.
        var picture: CVPixelBuffer?
        var dirty: [CGRect] = []
        /// The part of the display that the library got last, and where the lens was then.
        var part = CGRect.null
        var followed = CGRect.null
        /// Whether a turn on `frames` will see all this.
        var isQueued = false
    }

    @MainActor private var stream: SCStream?
    private let number: Int
    private let engine: Engine
    private let display: Display
    private let state: OSAllocatedUnfairLock<State>

    /// `area` is where the lens is, in points from the top left of the display.
    init(number: Int, engine: Engine, display: Display, area: CGRect) {
        (self.number, self.engine, self.display) = (number, engine, display)
        state = OSAllocatedUnfairLock(initialState: State(area: area))
    }

    /// Streams the display's own pixels without the windows of this app. All of the display costs no more than a part of it,
    /// and a stream that gets another area pauses for longer than a new one takes.
    @MainActor func start() async throws {
        // The lens is on the screen by now. Asking for all windows takes a second when thousands have piled up.
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        // Without this app in the list the lens would read what it drew, so there is no stream then.
        guard let shared = content.displays.first(where: { $0.displayID == display.number }),
              let own = content.applications.first(where: { $0.processID == getpid() })
        else { throw CocoaError(.featureUnsupported) }

        let configuration = SCStreamConfiguration()
        configuration.width = Int(display.frame.width * display.scale)
        configuration.height = Int(display.frame.height * display.scale)
        configuration.pixelFormat = kCVPixelFormatType_32BGRA
        configuration.colorSpaceName = CGColorSpace.sRGB
        configuration.showsCursor = false
        configuration.capturesAudio = false
        configuration.minimumFrameInterval = .zero  // As often as the display changes.
        // The lens shows one, the next is on its way to the screen, and the newest waits for the lens to move.
        configuration.queueDepth = 6

        let filter = SCContentFilter(display: shared, excludingApplications: [own], exceptingWindows: [])
        let stream = SCStream(filter: filter, configuration: configuration, delegate: self)
        try stream.addStreamOutput(
            self, type: .screen, sampleHandlerQueue: DispatchQueue(label: "samples", qos: .userInteractive))
        self.stream = stream
        try await stream.startCapture()
        // It may have been stopped while it was starting.
        if wanted.withLock({ $0 }) != number { try? await stream.stopCapture() }
    }

    @MainActor func stop() {
        latest.withLock { $0 = (Shot(), false) }
        guard let stream else { return }
        self.stream = nil
        Task {
            try? await stream.stopCapture()
            withExtendedLifetime(self) {}
        }
    }

    /// The lens is over another `area` of the display. The library gets it even when the screen sends no new frame.
    func move(to area: CGRect) {
        queue { $0.area = area }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard let attachments = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                  as? [[SCStreamFrameInfo: Any]],
              let status = attachments.first?[.status] as? Int, SCFrameStatus(rawValue: status) == .complete,
              let picture = sample.imageBuffer
        else { return }
        let dirty = attachments.first?[.dirtyRects] as? [NSDictionary]
        let places = dirty?.compactMap { CGRect(dictionaryRepresentation: $0) } ?? [.infinite]
        queue { state in
            state.picture = picture
            state.dirty += places
        }
    }

    /// Makes a change that the library has to follow. However many come during one turn, the next one does them all.
    private func queue(_ change: (inout State) -> Void) {
        let isQueued = state.withLockUnchecked { state in
            change(&state)
            defer { state.isQueued = true }
            return state.isQueued
        }
        if !isQueued { frames.async { [self] in follow() } }
    }

    /// Gives the library the newest picture around the lens, unless nothing changed there.
    private func follow() {
        let whole = CGRect(origin: .zero, size: display.frame.size)
        let (old, part) = state.withLock { state in
            let old = state
            let area = state.area.insetBy(dx: -Self.margin, dy: -Self.margin).intersection(whole)
            let part = area.applying(CGAffineTransform(scaleX: display.scale, y: display.scale))
            if state.picture != nil { (state.part, state.followed) = (part, state.area) }
            (state.dirty, state.isQueued) = ([], false)
            return (old, part)
        }
        guard let picture = old.picture, wanted.withLock({ $0 }) == number else { return }

        let isMoved = part != old.part
        // The first picture of a stream does not say what changed since the last one of another stream.
        let changed = (isMoved ? [part] : old.dirty).map(part.intersection).filter { !$0.isEmpty }
        if !changed.isEmpty {
            CVPixelBufferLockBaseAddress(picture, .readOnly)
            defer { CVPixelBufferUnlockBaseAddress(picture, .readOnly) }
            guard let base = CVPixelBufferGetBaseAddress(picture) else { return }
            let stride = CVPixelBufferGetBytesPerRow(picture)
            let first = base + Int(part.minY) * stride + Int(part.minX) * 4
            var shot = Shot(number: number, picture: picture)
            withUnsafeMutablePointer(to: &shot) { shot in
                lens_follow(
                    engine.lens, first.assumingMemoryBound(to: UInt8.self), stride, LensRect(part), UInt32(display.scale),
                    changed.map(LensRect.init), changed.count, isMoved, show, shot)
            }
            read()
        } else if old.area != old.followed {
            // At the edge of the display the lens can change without its margin. Other words are in it, and the title follows
            // the end of a read.
            read()
        }
        // The words did not change, and elsewhere the picture is newer: the lens can be there next.
        latest.withLockUnchecked { if $0.shot.number == number { $0.shot.picture = picture } }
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
            let slow = DispatchWorkItem { [number] in
                MainActor.assumeIsolated { (NSApp.delegate as? App)?.reading(number) }
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: slow)
            let succeeded = lens_read(engine.lens, show, nil)
            slow.cancel()
            let (number, isLast) = (latest.withLock { $0.shot.number }, !waiting.withLock { $0 })
            DispatchQueue.main.async {
                MainActor.assumeIsolated { (NSApp.delegate as? App)?.read(number, succeeded: succeeded, isLast: isLast) }
            }
            if succeeded { return }
            // No frame comes from a screen that stays as it is, so the next try has to come from here. This one can have read
            // a frame of the capture after this.
            reads.asyncAfter(deadline: .now() + 2) { [self] in
                if wanted.withLock({ $0 }) == number { read() }
            }
        }
    }

    func stream(_ stream: SCStream, didStopWithError error: any Error) {
        DispatchQueue.main.async { [number] in
            MainActor.assumeIsolated { (NSApp.delegate as? App)?.stopped(number, error) }
        }
    }
}

private extension LensRect {
    /// The pixels that hold some of `rect`.
    init(_ rect: CGRect) {
        let rect = rect.integral
        self.init(x: UInt32(rect.minX), y: UInt32(rect.minY), width: UInt32(rect.width), height: UInt32(rect.height))
    }
}
