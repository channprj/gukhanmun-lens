import AppKit

/// A `LensPatch` that outlives the call it came in.
struct Patch: Equatable, Sendable {
    let box: CGRect  // frame pixels from the top left
    let hangul: String
    let foreground, background: SIMD3<UInt8>

    init(_ patch: LensPatch) {
        box = CGRect(x: Int(patch.x), y: Int(patch.y), width: Int(patch.width), height: Int(patch.height))
        hangul = String(cString: patch.hangul)
        foreground = [patch.foreground_red, patch.foreground_green, patch.foreground_blue]
        background = [patch.background_red, patch.background_green, patch.background_blue]
    }
}

private func color(_ rgb: SIMD3<UInt8>) -> CGColor {
    CGColor(srgbRed: CGFloat(rgb.x) / 255, green: CGFloat(rgb.y) / 255, blue: CGFloat(rgb.z) / 255, alpha: 1)
}

/// A borderless window over other apps, on every space, that does not activate this app.
final class OverlayPanel: NSPanel {
    convenience init(frame: CGRect, level: NSWindow.Level, view: NSView) {
        self.init(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        self.level = level
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        isOpaque = false
        backgroundColor = .clear
        hasShadow = false
        hidesOnDeactivate = false
        canHide = false  // The app hides itself after an alert.
        animationBehavior = .none
        contentView = view
        makeFirstResponder(view)
    }

    override var canBecomeKey: Bool { true }

    // The border of a lens at the edge of a screen hangs over it.
    override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect { frame }
}

/// Draws the patches, with a border around the area they are in.
final class LensView: NSView {
    static let border: CGFloat = 2

    var scale: CGFloat = 2
    var patches: [Patch] = [] {
        didSet { if patches != oldValue { needsDisplay = true } }
    }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        // Dark outside and light inside, so that one of the two shows on any content.
        context.setLineWidth(1)
        context.setStrokeColor(gray: 0, alpha: 0.6)
        context.stroke(bounds.insetBy(dx: 0.5, dy: 0.5))
        context.setStrokeColor(gray: 1, alpha: 0.9)
        context.stroke(bounds.insetBy(dx: 1.5, dy: 1.5))

        context.clip(to: bounds.insetBy(dx: Self.border, dy: Self.border))
        let boxes = patches.map { patch in
            CGRect(
                x: Self.border + patch.box.minX / scale, y: Self.border + patch.box.minY / scale,
                width: patch.box.width / scale, height: patch.box.height / scale)
        }
        // All boxes before any text, so that a box never covers the hangul of its neighbor.
        for (patch, box) in zip(patches, boxes) {
            context.setFillColor(color(patch.background))
            context.fill(box)
        }
        for (patch, box) in zip(patches, boxes) {
            write(patch.hangul, in: box, color: color(patch.foreground), context)
        }
    }

    /// Spreads the characters evenly over the width of the box, and shrinks them when they do not fit.
    private func write(_ text: String, in box: CGRect, color: CGColor, _ context: CGContext) {
        func line(_ text: String, _ size: CGFloat) -> CTLine {
            CTLineCreateWithAttributedString(
                NSAttributedString(
                    string: text,
                    attributes: [
                        .font: NSFont.systemFont(ofSize: size),
                        NSAttributedString.Key(kCTForegroundColorAttributeName as String): color,
                    ]))
        }
        func width(_ line: CTLine) -> CGFloat { CTLineGetTypographicBounds(line, nil, nil, nil) }

        // The box is the ink of the hanja, which is about 0.9 em tall.
        var size = box.height / 0.9
        let natural = width(line(text, size))
        if natural > box.width { size *= box.width / natural }

        let middle = CTLineGetBoundsWithOptions(line(text, size), .useGlyphPathBounds).midY
        let step = box.width / CGFloat(text.count)
        context.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        for (index, character) in text.enumerated() {
            let glyph = line(String(character), size)
            context.textPosition = CGPoint(
                x: box.minX + step * (CGFloat(index) + 0.5) - width(glyph) / 2, y: box.midY + middle)
            CTLineDraw(glyph, context)
        }
    }
}

/// Dims a screen until the user drags a rectangle on it or gives up.
final class SelectionView: NSView {
    private let done: (CGRect?) -> Void
    private var start: CGPoint?
    private var drawn = CGRect.zero

    /// `done` gets the rectangle in screen coordinates, or nil.
    init(done: @escaping (CGRect?) -> Void) {
        self.done = done
        super.init(frame: .zero)
    }

    required init?(coder: NSCoder) { nil }

    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .crosshair) }

    override func mouseDown(with event: NSEvent) {
        start = convert(event.locationInWindow, from: nil)
    }

    override func mouseDragged(with event: NSEvent) {
        guard let start else { return }
        let end = convert(event.locationInWindow, from: nil)
        drawn = CGRect(
            x: min(start.x, end.x), y: min(start.y, end.y), width: abs(end.x - start.x), height: abs(end.y - start.y)
        ).intersection(bounds).integral
        needsDisplay = true
    }

    override func mouseUp(with event: NSEvent) {
        // A click, or a rectangle too small for a line of text, gives up.
        let large = drawn.width >= 40 && drawn.height >= 20
        done(large ? window?.convertToScreen(convert(drawn, to: nil)) : nil)
    }

    override func keyDown(with event: NSEvent) {
        if event.keyCode == 53 { done(nil) }  // Esc
    }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.black.withAlphaComponent(0.3).setFill()
        bounds.fill()
        if !drawn.isEmpty {
            NSColor.clear.setFill()
            drawn.fill(using: .copy)
            NSColor.white.setStroke()
            NSBezierPath(rect: drawn.insetBy(dx: -0.5, dy: -0.5)).stroke()
        }

        let guide = NSAttributedString(
            string: "한글로 볼 영역을 드래그하세요. 취소하려면 Esc를 누르세요.",
            attributes: [.font: NSFont.systemFont(ofSize: 17, weight: .medium), .foregroundColor: NSColor.white])
        let size = guide.size()
        let origin = CGPoint(x: bounds.midX - size.width / 2, y: bounds.maxY - 100)
        NSColor.black.withAlphaComponent(0.7).setFill()
        NSBezierPath(
            roundedRect: CGRect(origin: origin, size: size).insetBy(dx: -16, dy: -10), xRadius: 10, yRadius: 10
        ).fill()
        guide.draw(at: origin)
    }
}
