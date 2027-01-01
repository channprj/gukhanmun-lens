import AppKit
import Carbon.HIToolbox

/// Shows the shortcut of an action, and takes the next keys as the new one after a click or a press of Space.
private final class ShortcutField: NSButton {
    private let shortcuts: Shortcuts
    private let purpose: Action
    private let sign = NSImageView(
        image: NSImage(systemSymbolName: "exclamationmark.triangle.fill", accessibilityDescription: "오류") ?? NSImage())
    private let reason = NSTextField(labelWithString: "")
    private var recording = false
    var refusal: String? { didSet { refresh() } }

    private var problem: String? { recording ? nil : refusal ?? shortcuts.failures[purpose] }

    /// The place for the sentence that says why the shortcut was refused or does not work.
    private(set) lazy var note = NSStackView(views: [sign, reason])

    init(_ purpose: Action, _ shortcuts: Shortcuts) {
        self.purpose = purpose
        self.shortcuts = shortcuts
        super.init(frame: .zero)
        bezelStyle = .rounded
        target = self
        action = #selector(record)
        note.spacing = 4
        sign.contentTintColor = .systemRed
        sign.symbolConfiguration = NSImage.SymbolConfiguration(textStyle: .subheadline)
        reason.font = .preferredFont(forTextStyle: .subheadline)
        refresh()
    }

    required init?(coder: NSCoder) { nil }

    // A button takes the keyboard only when the user has turned on keyboard navigation for the whole system.
    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { true }

    func refresh() {
        let shortcut = shortcuts[purpose]
        title = recording ? "새 단축키를 누르세요" : shortcut?.description ?? "없음"
        setAccessibilityLabel("\(purpose.title), \(recording ? title : shortcut?.spoken ?? title)")
        reason.stringValue = problem ?? ""
        sign.isHidden = problem == nil
    }

    @objc private func record() {
        window?.makeFirstResponder(self)
        recording = true
        shortcuts.pause()
        (window as? SettingsWindow)?.fields.forEach { $0.refusal = nil }
        announce()
    }

    func stop() {
        guard recording else { return }
        recording = false
        shortcuts.resume()
        refresh()
    }

    override func resignFirstResponder() -> Bool {
        stop()
        return super.resignFirstResponder()
    }

    override func keyDown(with event: NSEvent) {
        if recording {
            take(event)
        } else if Shortcut(event) == Shortcut(keyCode: kVK_Space, modifiers: []) {
            record()
        } else {
            super.keyDown(with: event)
        }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard recording else { return super.performKeyEquivalent(with: event) }
        take(event)
        return true
    }

    private func take(_ event: NSEvent) {
        // The Space that started the recording may still be down.
        if event.isARepeat { return }
        let shortcut = Shortcut(event)
        stop()
        switch (shortcut.keyCode, shortcut.modifiers) {
        case (kVK_Escape, []): announce()
        case (kVK_Tab, []): window?.selectNextKeyView(nil)
        case (kVK_Tab, .shift): window?.selectPreviousKeyView(nil)
        case (kVK_Delete, []): save(nil)
        default: save(shortcut)
        }
    }

    private func save(_ shortcut: Shortcut?) {
        refusal = shortcuts.set(shortcut, for: purpose)
        announce()
    }

    private func announce() {
        let text = problem ?? (recording ? nil : shortcuts[purpose]?.spoken) ?? title
        NSAccessibility.post(
            element: window ?? self, notification: .announcementRequested,
            userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue])
    }
}

extension NSWindow.Level {
    /// A lens shows the screen without the windows of this app, so one below it would be hidden.
    static let overLens = NSWindow.Level(rawValue: NSWindow.Level.statusBar.rawValue + 1)
}

@MainActor final class SettingsWindow: NSWindow {
    fileprivate let fields: [ShortcutField]
    private let shortcuts: Shortcuts

    init(shortcuts: Shortcuts) {
        self.shortcuts = shortcuts
        fields = Action.allCases.map { ShortcutField($0, shortcuts) }
        super.init(contentRect: .zero, styleMask: [.titled, .closable], backing: .buffered, defer: true)
        title = "Gukhanmun Lens 설정"
        isReleasedWhenClosed = false
        level = .overLens

        func small(_ text: String) -> NSTextField {
            let label = NSTextField(labelWithString: text)
            label.font = .preferredFont(forTextStyle: .subheadline)
            label.textColor = .secondaryLabelColor
            return label
        }
        let grid = NSGridView(views: zip(Action.allCases, fields).flatMap { action, field in
            [[NSTextField(labelWithString: action.title), field], [NSGridCell.emptyContentView, field.note]]
        })
        grid.rowSpacing = 4
        grid.columnSpacing = 12
        grid.rowAlignment = .firstBaseline
        grid.column(at: 0).xPlacement = .trailing
        for row in stride(from: 2, to: grid.numberOfRows, by: 2) { grid.row(at: row).topPadding = 8 }
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.0"
        let stack = NSStackView(views: [
            grid, small("단축키를 클릭한 다음 새 키를 누르세요. 지우려면 ⌫, 그만두려면 Esc를 누르세요."), small("버전 \(version)"),
        ])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 12
        stack.edgeInsets = NSEdgeInsets(top: 20, left: 20, bottom: 20, right: 20)
        NSLayoutConstraint.activate(fields.flatMap { field in
            [
                field.widthAnchor.constraint(equalToConstant: 260),
                field.note.widthAnchor.constraint(equalTo: field.widthAnchor),
            ]
        })
        contentView = stack
        setContentSize(stack.fittingSize)
        recalculateKeyViewLoop()
        initialFirstResponder = fields.first
        center()
    }

    func show() {
        fields.forEach { $0.stop() }
        shortcuts.resume()
        fields.forEach { $0.refusal = nil }
        // Closing the window hid the app.
        NSApp.unhideWithoutActivation()
        NSApp.activate()
        makeKeyAndOrderFront(nil)
    }

    override func close() {
        fields.forEach { $0.stop() }
        super.close()
        NSApp.hide(nil)  // Gives the keyboard back to the app that had it.
    }

    override func resignKey() {
        super.resignKey()
        fields.forEach { $0.stop() }
    }

    // A click on the empty part of a window leaves the first responder alone.
    override func sendEvent(_ event: NSEvent) {
        if event.type == .leftMouseDown || event.type == .rightMouseDown { fields.forEach { $0.stop() } }
        super.sendEvent(event)
    }

    // The app has no main menu to hold ⌘W.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if super.performKeyEquivalent(with: event) { return true }
        let shortcut = Shortcut(event)
        guard shortcut.modifiers == .command, shortcut.keyEquivalent == "w" else { return false }
        performClose(nil)
        return true
    }
}
