import AppKit

/// A `LensPatch` that outlives the call it came in.
struct Patch: Equatable, Sendable {
    let box: CGRect  // pixels from the top left of the display
    let hangul: String
    let isColumn: Bool
    let foreground, background: SIMD3<UInt8>

    init(_ patch: LensPatch) {
        box = CGRect(x: Int(patch.x), y: Int(patch.y), width: Int(patch.width), height: Int(patch.height))
        hangul = String(cString: patch.hangul)
        isColumn = patch.is_column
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
        becomesKeyOnlyIfNeeded = true  // A click on a lens leaves the keyboard to the app below.
        contentView = view
        makeFirstResponder(view)
    }

    override var canBecomeKey: Bool { true }

    // A lens keeps to its screen by itself.
    override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect { frame }
}

/// Shows a picture of the screen with the hangul on it, where the lens is.
///
/// Hangul alone would follow the text below a few frames late, and stand beside it while the page scrolls.
///
/// The view is as large as the display and stays there. Only `hole` goes with the lens, so the picture and the hangul are in
/// their places at any moment of a move, and a move changes nothing but the one layer.
final class LensView: NSView {
    /// Whether no word is inside the lens.
    private(set) var isEmpty = true
    private var patches: [Patch] = []
    /// What `picture` shows. The stream would draw the next frame over a picture that nobody holds.
    private var shown: CVPixelBuffer?
    // All boxes are below any word, so that a box never covers the hangul of its neighbor.
    private let (hole, picture, boxes, words) = (CALayer(), CALayer(), CALayer(), CALayer())

    init() {
        super.init(frame: .zero)
        layer = CALayer()
        wantsLayer = true
        layer?.addSublayer(hole)
        hole.masksToBounds = true
        hole.anchorPoint = .zero
        hole.sublayers = [picture, boxes, words]
    }

    required init?(coder: NSCoder) { nil }

    override var isFlipped: Bool { true }

    /// Shows the part of `shot` in `area`, which is in points from the top left of the display. Without a word there the screen
    /// itself shows.
    func show(_ shot: Shot, in area: CGRect, scale: CGFloat) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        (hole.position, hole.bounds) = (area.origin, area)
        picture.frame = bounds
        let pixels = area.applying(CGAffineTransform(scaleX: scale, y: scale))
        isEmpty = !shot.patches.contains { $0.box.intersects(pixels) }
        shown = isEmpty ? nil : shot.picture
        picture.contents = shown.flatMap { CVPixelBufferGetIOSurface($0)?.takeUnretainedValue() }
        if shot.patches != patches {
            patches = shot.patches
            arrange(scale)
        }
        CATransaction.commit()
    }

    /// Words that only moved keep their layers, because drawing text takes too long for every frame.
    private func arrange(_ scale: CGFloat) {
        var old = Dictionary(grouping: words.sublayers as? [WordLayer] ?? [], by: \.word)
        let layers = patches.map { patch in
            let word = Word(patch, scale)
            let layer = old[word]?.popLast() ?? WordLayer(word, scale)
            layer.position = CGPoint(x: patch.box.minX / scale, y: patch.box.minY / scale)
            layer.box.frame = layer.frame
            layer.box.backgroundColor = color(patch.background)
            return layer
        }
        words.sublayers = layers
        boxes.sublayers = layers.map(\.box)
    }
}

/// What a word looks like, wherever it is.
private struct Word: Hashable {
    let hangul: String
    let isColumn: Bool
    let size: CGSize
    let color: SIMD3<UInt8>

    init(_ patch: Patch, _ scale: CGFloat) {
        hangul = patch.hangul
        isColumn = patch.isColumn
        size = CGSize(width: patch.box.width / scale, height: patch.box.height / scale)
        color = patch.foreground
    }
}

private final class WordLayer: CALayer {
    let word: Word
    /// Covers the hanja. It is below all words.
    let box = CALayer()

    init(_ word: Word, _ scale: CGFloat) {
        self.word = word
        super.init()
        contentsScale = scale
        bounds.size = word.size
        anchorPoint = .zero
        setNeedsDisplay()
    }

    override init(layer: Any) {
        word = (layer as! WordLayer).word
        super.init(layer: layer)
    }

    required init?(coder: NSCoder) { nil }

    /// Spreads the characters evenly over the length of the word, and shrinks them when they do not fit. The text is laid out
    /// once, because hundreds of words can come at a time.
    override func draw(in context: CGContext) {
        let isColumn = word.isColumn
        let (length, thickness) = isColumn ? (bounds.height, bounds.width) : (bounds.width, bounds.height)
        // The box is the ink of the hanja, which is about 0.9 em thick.
        let line = CTLineCreateWithAttributedString(
            NSAttributedString(
                string: word.hangul,
                attributes: [
                    .font: NSFont.systemFont(ofSize: thickness / 0.9),
                    NSAttributedString.Key(kCTForegroundColorAttributeName as String): color(word.color),
                ]))
        // Hangul is about as tall as it is wide.
        let scale = min(1, length / CTLineGetTypographicBounds(line, nil, nil, nil))
        let middle = CTLineGetBoundsWithOptions(line, .useGlyphPathBounds).midY
        let runs = CTLineGetGlyphRuns(line) as! [CTRun]
        let step = length / CGFloat(runs.reduce(0) { $0 + CTRunGetGlyphCount($1) })

        context.translateBy(x: isColumn ? bounds.midX : step / 2, y: isColumn ? step / 2 : bounds.midY)
        context.scaleBy(x: scale, y: -scale)
        for run in runs {
            for glyph in 0..<CTRunGetGlyphCount(run) {
                let range = CFRange(location: glyph, length: 1)
                var (place, advance) = (CGPoint.zero, CGSize.zero)
                CTRunGetPositions(run, range, &place)
                CTRunGetAdvances(run, range, &advance)
                context.textPosition = CGPoint(x: -place.x - advance.width / 2, y: -middle)
                CTRunDraw(run, context, range)
                context.translateBy(x: isColumn ? 0 : step / scale, y: isColumn ? -step / scale : 0)
            }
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
