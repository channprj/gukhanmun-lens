import AppKit
@preconcurrency import ScreenCaptureKit

// Writing to a gukhanmun that died would end the app.
signal(SIGPIPE, SIG_IGN)

extension NSScreen {
    var number: CGDirectDisplayID {
        deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? CGDirectDisplayID ?? 0
    }
}

/// `area` cut to the screen that holds most of it, and made large enough for a lens. Nil when it is on no screen.
@MainActor private func fit(_ area: CGRect) -> CGRect? {
    func share(_ screen: NSScreen) -> CGFloat {
        let cut = screen.frame.intersection(area)
        return cut.width * cut.height
    }
    guard let screen = NSScreen.screens.max(by: { share($0) < share($1) }), share(screen) > 0 else { return nil }
    let room = screen.room
    // An area at the top of the screen can be all where the header has to be.
    let cut = room.intersects(area) ? room.intersection(area) : area
    let size = CGSize(width: max(cut.width, LensWindow.least.width), height: max(cut.height, LensWindow.least.height))
    return Sides().move(CGRect(origin: cut.origin, size: size), x: 0, y: 0, in: room)
}

@MainActor final class App: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private struct Lens {
        let window: LensWindow
        var capture: Capture?
    }

    private let defaults = UserDefaults.standard
    private var status: NSStatusItem?
    private var selection: [OverlayPanel] = []
    private var lens: Lens?
    /// The lens of a display that went away. It comes back with the display.
    private var away: Lens?
    private var engine: Task<Engine?, Never>?
    /// Since when all reads found no hanja in the lens.
    private var emptySince: ContinuousClock.Instant?

    private lazy var shortcuts = Shortcuts { [weak self] action in
        switch action {
        case .toggle: self?.toggle()
        case .choose: self?.choose()
        }
    }
    private lazy var settings = SettingsWindow(shortcuts: shortcuts)

    private let switcher = NSMenuItem(title: "", action: #selector(toggle), keyEquivalent: "")
    private let chooser = NSMenuItem(title: Action.choose.title, action: #selector(choose), keyEquivalent: "")

    func applicationDidFinishLaunching(_ notification: Notification) {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        item.button?.image = NSImage(systemSymbolName: "text.viewfinder", accessibilityDescription: "Gukhanmun Lens")
        let menu = NSMenu()
        menu.delegate = self
        menu.items = [
            switcher, chooser, .separator(),
            NSMenuItem(title: "설정…", action: #selector(openSettings), keyEquivalent: ","), .separator(),
            NSMenuItem(title: "끝내기", action: #selector(NSApplication.terminate), keyEquivalent: ""),
        ]
        item.menu = menu
        status = item

        NotificationCenter.default.addObserver(
            self, selector: #selector(screensChanged),
            name: NSApplication.didChangeScreenParametersNotification, object: nil)

        _ = shortcuts  // They work from here on.
        Task { await load() }
        openLens()
    }

    /// Opening the app again while it runs asks for the lens too.
    func applicationShouldHandleReopen(_ app: NSApplication, hasVisibleWindows: Bool) -> Bool {
        if lens == nil && selection.isEmpty { openLens() }
        return false
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        switcher.title = lens == nil ? "렌즈 켜기" : "렌즈 끄기"
        for (item, action) in [(switcher, Action.toggle), (chooser, .choose)] {
            item.keyEquivalent = shortcuts[action]?.keyEquivalent ?? ""
            item.keyEquivalentModifierMask = shortcuts[action]?.keyEquivalentModifierMask ?? []
        }
    }

    @objc func openSettings() { settings.show() }

    // MARK: - Choosing an area

    @objc private func choose() {
        if !selection.isEmpty { return chose(nil) }
        guard mayRecord() else { return }
        selection = NSScreen.screens.map { screen in
            let view = SelectionView { [weak self] area in self?.chose(area) }
            return OverlayPanel(frame: screen.frame, level: .screenSaver, view: view)
        }
        selection.forEach { $0.orderFrontRegardless() }
        // A panel that does not activate its app gets the keyboard and leaves the other app in front.
        (selection.first { NSMouseInRect(NSEvent.mouseLocation, $0.frame, false) } ?? selection.first)?.makeKey()
    }

    private func chose(_ area: CGRect?) {
        selection.forEach { $0.orderOut(nil) }
        selection = []
        if let area = area.flatMap(fit) { place(area) }
    }

    // MARK: - The lens

    @objc private func toggle() {
        if !selection.isEmpty { return chose(nil) }
        if lens == nil { openLens() } else { closeLens() }
    }

    /// Puts the lens where it was last. Without such a place the user chooses one.
    private func openLens() {
        guard let area = defaults.string(forKey: "lens").flatMap({ fit(NSRectFromString($0)) }) else { return choose() }
        if mayRecord() { place(area) }
    }

    @objc func closeLens() {
        endCapture()
        lens?.window.close()
        (lens, away) = (nil, nil)
    }

    private func place(_ area: CGRect) {
        closeLens()
        let middle = CGPoint(x: area.midX, y: area.midY)
        guard let screen = NSScreen.screens.first(where: { $0.frame.contains(middle) }) else { return }
        let window = LensWindow(
            area: area, on: Display(screen), moved: { [weak self] in self?.moved(elsewhere: $0) },
            dropped: { [weak self] in self?.remember() })
        lens = Lens(window: window)
        remember()
        capture()
    }

    private func remember() {
        if let lens { defaults.set(NSStringFromRect(lens.window.area), forKey: "lens") }
    }

    /// The stream has all of a display, so it goes on while the lens moves there.
    private func moved(elsewhere: Bool) {
        if elsewhere { return capture() }
        guard let lens else { return }
        lens.capture?.move(to: lens.window.place)
        show()
    }

    /// Ends the stream of the lens, if any, and gives the number for the next one.
    @discardableResult private func endCapture() -> Int {
        let number = wanted.withLock { number in
            number += 1
            return number
        }
        lens?.capture?.stop()
        lens?.capture = nil
        lens?.window.show(Shot())
        lens?.window.status = .reading
        emptySince = nil
        return number
    }

    private func capture() {
        let number = endCapture()
        Task {
            guard let engine = await load() else {
                guard lens != nil else { return }
                closeLens()
                alert("글자를 읽을 준비를 하지 못했습니다", "Gukhanmun Lens를 다시 설치해 주세요.")
                return
            }
            guard number == wanted.withLock({ $0 }), let window = lens?.window else { return }
            let capture = Capture(number: number, engine: engine, display: window.display, area: window.place)
            lens?.capture = capture
            do {
                try await capture.start()
            } catch {
                stopped(number, error)
            }
        }
    }

    /// Loads the library, which stays for the life of the process. The first time after an installation it takes seconds.
    @discardableResult private func load() async -> Engine? {
        let task = engine ?? Task.detached(priority: .userInitiated) {
            let program = Bundle.main.bundleURL.appending(path: "Contents/Helpers/gukhanmun").path
            let resources = Bundle.main.resourcePath ?? ""
            return lens_new(program, resources + "/readings.gukfst", resources).map(Engine.init)
        }
        engine = task
        let loaded = await task.value
        if loaded == nil { engine = nil }
        return loaded
    }

    /// Shows what is newest where the lens is now.
    func show() {
        let shot = newest()
        lens?.window.show(shot.number == wanted.withLock { $0 } ? shot : Shot())
    }

    /// A read of the capture `number` takes long.
    func reading(_ number: Int) {
        if number == wanted.withLock({ $0 }) { lens?.window.status = .reading }
    }

    /// A read of the capture `number` ended. It succeeds too when there was nothing to read. Unless it was the `isLast`, there
    /// may still be hanja in the lens that nobody has read, but not for long. Over a video no read is the last one.
    func read(_ number: Int, succeeded: Bool, isLast: Bool) {
        guard number == wanted.withLock({ $0 }), let window = lens?.window else { return }
        let since = emptySince ?? .now
        emptySince = succeeded && window.isEmpty ? since : nil
        if !succeeded {
            window.status = .failed
        } else if !window.isEmpty {
            window.status = .shown
        } else if isLast || .now - since > .seconds(1) {
            window.status = .empty
        }
    }

    func stopped(_ number: Int, _ error: any Error) {
        guard number == wanted.withLock({ $0 }), lens != nil else { return }
        switch (error as? SCStreamError)?.code {
        case .userStopped:
            closeLens()
        case .userDeclined:
            closeLens()
            askForAccess()
        default:  // Sleep, a change of display, and the like pass.
            let next = endCapture()
            Task {
                try? await Task.sleep(for: .seconds(2))
                if next == wanted.withLock({ $0 }) { capture() }
            }
        }
    }

    @objc private func screensChanged() {
        if !selection.isEmpty { chose(nil) }
        guard let last = lens ?? away else { return }
        let display = last.window.display
        guard let screen = NSScreen.screens.first(where: { $0.number == display.number }) else {
            closeLens()
            away = Lens(window: last.window)
            return
        }
        if lens != nil && Display(screen) == display { return }
        // The same place on the display, wherever the display is now.
        let moved = last.window.area.offsetBy(
            dx: screen.frame.minX - display.frame.minX, dy: screen.frame.maxY - display.frame.maxY)
        if let area = fit(moved) { place(area) } else { closeLens() }
    }

    // MARK: - Alerts

    private func mayRecord() -> Bool {
        if CGPreflightScreenCaptureAccess() { return true }
        // The system asks by itself only the first time.
        let asked = defaults.bool(forKey: "asked")
        defaults.set(true, forKey: "asked")
        if CGRequestScreenCaptureAccess() { return true }
        if asked { askForAccess() }
        return false
    }

    private func askForAccess() {
        let open = alert(
            "화면 기록 권한이 필요합니다",
            "시스템 설정의 ‘개인정보 보호 및 보안 > 화면 및 시스템 오디오 녹음’에서 Gukhanmun Lens를 켜 주세요. "
                + "켠 다음에는 앱을 다시 열어야 합니다.",
            buttons: ["시스템 설정 열기", "닫기"])
        if open, let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture") {
            NSWorkspace.shared.open(url)
        }
    }

    /// True when the first button was chosen.
    @discardableResult private func alert(_ message: String, _ detail: String, buttons: [String] = ["확인"]) -> Bool {
        if NSApp.modalWindow != nil { return false }  // The shortcuts work while an alert is open.
        let alert = NSAlert()
        alert.messageText = message
        alert.informativeText = detail
        buttons.forEach { alert.addButton(withTitle: $0) }
        alert.window.level = .overLens
        NSApp.activate()
        let first = alert.runModal() == .alertFirstButtonReturn
        NSApp.hide(nil)  // Gives the keyboard back to the app that had it.
        return first
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let delegate = App()
app.delegate = delegate
app.run()
