import AppKit

/// What the header says about the area under the lens.
enum Status {
    case reading, shown, empty, failed

    var title: String {
        switch self {
        case .reading: "읽는 중…"
        case .shown: "국한문 렌즈"
        case .empty: "바꿀 한자가 없습니다"
        case .failed: "글자를 읽지 못했습니다"
        }
    }
}

extension NSScreen {
    /// Where the area of a lens can be, so that its header and its band stay within reach.
    var room: CGRect {
        let (band, frame) = (LensWindow.band, frame)
        let top = visibleFrame.maxY - LensWindow.header
        return CGRect(x: frame.minX + band, y: frame.minY + band, width: frame.width - 2 * band, height: top - frame.minY - band)
    }
}

/// A display as it was when the lens came to it.
struct Display: Equatable {
    let number: CGDirectDisplayID
    let frame: CGRect
    let scale: CGFloat

    init(_ screen: NSScreen) {
        (number, frame, scale) = (screen.number, screen.frame, screen.backingScaleFactor)
    }
}

/// A lens on the screen: a header to move it by, a band around its area to resize it by, and the hangul over the area.
///
/// What covers the area is in a window of its own. A window gets the clicks where it draws something and lets them through
/// to the app below where it is clear, and clicks on the area are for the app below.
@MainActor final class LensWindow {
    nonisolated static let band: CGFloat = 5
    nonisolated static let header: CGFloat = 28
    nonisolated static let least = CGSize(width: 160, height: 40)

    private let glass = LensView()
    private let holder = HolderView()
    private let panels: [OverlayPanel]
    /// Called when the lens or a side of it went somewhere, and whether that is on another display. What the lens shows there
    /// has to come before `moved` returns.
    private let moved: (Bool) -> Void
    /// Called when the user lets go of a lens that went somewhere.
    fileprivate let dropped: () -> Void

    init(area: CGRect, on display: Display, moved: @escaping (Bool) -> Void, dropped: @escaping () -> Void) {
        (self.area, self.display, self.moved, self.dropped) = (area, display, moved, dropped)
        panels = [holder, glass].map { OverlayPanel(frame: display.frame, level: .statusBar, view: $0) }
        panels[0].title = Status.shown.title
        panels[1].ignoresMouseEvents = true
        holder.lens = self
        arrange()
        // The holder is in front: it can be a step behind the glass, and the glass must not cover the band then.
        panels.reversed().forEach { $0.orderFrontRegardless() }
    }

    /// In screen coordinates, in whole points.
    private(set) var area: CGRect
    private(set) var display: Display

    /// The area in points from the top left of the display.
    var place: CGRect {
        CGRect(x: area.minX - display.frame.minX, y: display.frame.maxY - area.maxY, width: area.width, height: area.height)
    }

    fileprivate func move(to area: CGRect, on display: Display) {
        let isElsewhere = display != self.display
        (self.area, self.display) = (area, display)
        if isElsewhere {
            show(Shot())
            panels[1].setFrame(display.frame, display: true)
        }
        arrange()
        moved(isElsewhere)
    }

    var status = Status.reading {
        didSet { if status != oldValue { holder.show(status) } }
    }

    var isEmpty: Bool { glass.isEmpty }

    func show(_ shot: Shot) {
        glass.show(shot, in: place, scale: display.scale)
    }

    func close() {
        panels.forEach { $0.orderOut(nil) }
    }

    private func arrange() {
        var frame = area.insetBy(dx: -Self.band, dy: -Self.band)
        frame.size.height += Self.header - Self.band
        panels[0].setFrame(frame, display: true)
    }
}

/// The sides of a lens that follow the pointer. None of them means all of the lens.
struct Sides: OptionSet {
    let rawValue: Int
    static let left = Sides(rawValue: 1)
    static let right = Sides(rawValue: 2)
    static let top = Sides(rawValue: 4)
    static let bottom = Sides(rawValue: 8)

    /// `area` after `sides` went `x` and `y` points, as far as `room` and the least size let them.
    func move(_ area: CGRect, x: CGFloat, y: CGFloat, in room: CGRect) -> CGRect {
        let least = LensWindow.least
        if isEmpty {
            let size = CGSize(width: min(area.width, room.width), height: min(area.height, room.height))
            return CGRect(
                x: min(max(area.minX + x, room.minX), room.maxX - size.width),
                y: min(max(area.minY + y, room.minY), room.maxY - size.height),
                width: size.width, height: size.height
            ).integral
        }
        var (left, right, bottom, top) = (area.minX, area.maxX, area.minY, area.maxY)
        if contains(.left) { left = max(min(left + x, right - least.width), room.minX) }
        if contains(.right) { right = min(max(right + x, left + least.width), room.maxX) }
        if contains(.bottom) { bottom = max(min(bottom + y, top - least.height), room.minY) }
        if contains(.top) { top = min(max(top + y, bottom + least.height), room.maxY) }
        return CGRect(x: left, y: bottom, width: right - left, height: top - bottom).integral
    }
}

/// The header and the band of a lens.
private final class HolderView: NSView {
    weak var lens: LensWindow?
    private let title = NSTextField(labelWithString: "")
    private let (bar, band, outline, inline) = (CALayer(), CALayer(), CALayer(), CALayer())
    private var hold: (sides: Sides, pointer: CGPoint, area: CGRect, hasMoved: Bool)?
    /// Whether the pointer is where a drag resizes the lens. The band shows it with its color, because the pointer keeps its
    /// shape over an app that is not in front.
    private var isOverBand = false {
        didSet { if isOverBand != oldValue { needsDisplay = true } }
    }

    init() {
        super.init(frame: .zero)
        wantsLayer = true
        [bar, band, outline, inline].forEach { layer?.addSublayer($0) }
        [bar, band, outline].forEach { $0.cornerRadius = 5 }
        bar.maskedCorners = [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]
        band.borderWidth = LensWindow.band
        (outline.borderWidth, inline.borderWidth) = (1, 1)
        let closer = HeaderButton("xmark", "렌즈 닫기", #selector(App.closeLens))
        let setter = HeaderButton("gearshape", "설정", #selector(App.openSettings))
        title.font = .systemFont(ofSize: 12, weight: .medium)
        title.textColor = .secondaryLabelColor
        title.alignment = .center
        title.lineBreakMode = .byTruncatingTail
        for view in [closer, title, setter] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
            view.centerYAnchor.constraint(equalTo: topAnchor, constant: LensWindow.header / 2).isActive = true
        }
        NSLayoutConstraint.activate([
            closer.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6),
            title.leadingAnchor.constraint(equalTo: closer.trailingAnchor, constant: 4),
            title.trailingAnchor.constraint(equalTo: setter.leadingAnchor, constant: -4),
            setter.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
        ])
        show(.reading)
    }

    required init?(coder: NSCoder) { nil }

    func show(_ status: Status) {
        title.stringValue = status.title
    }

    // The app below keeps the keyboard, so the window is never key, and a click on it is always the first one.
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    // The title is a part of the header that the lens is moved by.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let view = super.hitTest(point)
        return view is NSButton ? view : view.map { _ in self }
    }

    private func sides(at event: NSEvent) -> Sides {
        let point = convert(event.locationInWindow, from: nil)
        let (band, corner) = (LensWindow.band, 3 * LensWindow.band)
        if bounds.insetBy(dx: band, dy: band).contains(point) { return [] }
        var sides: Sides = []
        if point.x < bounds.minX + corner { sides.insert(.left) }
        if point.x >= bounds.maxX - corner { sides.insert(.right) }
        if point.y < bounds.minY + corner { sides.insert(.bottom) }
        if point.y >= bounds.maxY - corner { sides.insert(.top) }
        return sides
    }

    override func mouseDown(with event: NSEvent) {
        guard let lens else { return }
        hold = (sides(at: event), NSEvent.mouseLocation, lens.area, false)
    }

    override func mouseDragged(with event: NSEvent) {
        guard let lens, let hold else { return }
        let pointer = NSEvent.mouseLocation
        // A lens goes to the display where the pointer is, and its sides stay on the display where it is.
        let anchor = hold.sides.isEmpty ? pointer : CGPoint(x: hold.area.midX, y: hold.area.midY)
        guard let screen = NSScreen.screens.first(where: { NSMouseInRect(anchor, $0.frame, false) }) else { return }
        // The pointer can stand between two points, and a lens cannot.
        let (x, y) = ((pointer.x - hold.pointer.x).rounded(), (pointer.y - hold.pointer.y).rounded())
        let area = hold.sides.move(hold.area, x: x, y: y, in: screen.room)
        if area == lens.area { return }
        self.hold?.hasMoved = true
        lens.move(to: area, on: Display(screen))
    }

    override func mouseUp(with event: NSEvent) {
        mouseDragged(with: event)  // The last of the way can come without an event of its own.
        // The pointer can leave the lens behind where there is no room for it.
        isOverBand = bounds.contains(convert(event.locationInWindow, from: nil)) && !sides(at: event).isEmpty
        if hold?.hasMoved == true { lens?.dropped() }
        hold = nil
    }

    override func updateTrackingAreas() {
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(
            rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self))
        super.updateTrackingAreas()
    }

    override func mouseEntered(with event: NSEvent) { mouseMoved(with: event) }
    override func mouseMoved(with event: NSEvent) { isOverBand = !sides(at: event).isEmpty }
    override func mouseExited(with event: NSEvent) { if hold == nil { isOverBand = false } }

    override func layout() {
        super.layout()
        needsDisplay = true
    }

    // Layers of one color take no memory. A picture of all of this would be as large as the lens, and new for each step of a
    // side.
    override var wantsUpdateLayer: Bool { true }

    override func updateLayer() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let inside = CGRect(
            x: LensWindow.band, y: LensWindow.band, width: bounds.width - 2 * LensWindow.band,
            height: bounds.height - LensWindow.band - LensWindow.header)
        bar.frame = CGRect(x: 0, y: inside.maxY, width: bounds.width, height: LensWindow.header)
        bar.backgroundColor = NSColor.windowBackgroundColor.cgColor
        band.frame = bounds
        band.borderColor = (isOverBand ? NSColor.controlAccentColor : .windowBackgroundColor).cgColor
        // One line on each side, so that the band shows on a page of its own color.
        for (line, frame) in [(outline, bounds), (inline, inside.insetBy(dx: -1, dy: -1))] {
            line.frame = frame
            line.borderColor = NSColor.tertiaryLabelColor.cgColor
        }
        CATransaction.commit()
    }
}

private final class HeaderButton: NSButton {
    convenience init(_ symbol: String, _ name: String, _ action: Selector) {
        self.init(image: NSImage(systemSymbolName: symbol, accessibilityDescription: name) ?? NSImage(), target: nil, action: action)
        isBordered = false
        contentTintColor = .labelColor
        symbolConfiguration = .init(pointSize: 12, weight: .semibold)
        toolTip = name
        widthAnchor.constraint(equalToConstant: 22).isActive = true
        heightAnchor.constraint(equalToConstant: 22).isActive = true
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}
