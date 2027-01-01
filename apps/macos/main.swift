import AppKit
@preconcurrency import ScreenCaptureKit

// Writing to a gukhanmun that died would end the app.
signal(SIGPIPE, SIG_IGN)

extension NSScreen {
    var number: CGDirectDisplayID {
        deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? CGDirectDisplayID ?? 0
    }
}

/// `area` cut to the screen that holds most of it, in whole points. Nil when too little is left.
private func fit(_ area: CGRect) -> (CGRect, NSScreen)? {
    func overlap(_ screen: NSScreen) -> CGFloat {
        let common = screen.frame.intersection(area)
        return common.width * common.height
    }
    guard let screen = NSScreen.screens.max(by: { overlap($0) < overlap($1) }) else { return nil }
    let cut = area.integral.intersection(screen.frame)
    return cut.width >= 40 && cut.height >= 20 ? (cut, screen) : nil
}

@MainActor final class App: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private struct Placed {
        var area: CGRect
        var screen: CGRect
        var scale: CGFloat
        let display: CGDirectDisplayID
        let panel: OverlayPanel
        let view: LensView
        var capture: Capture?
    }

    private let defaults = UserDefaults.standard
    private var status: NSStatusItem?
    private var selection: [OverlayPanel] = []
    private var lens: Placed?
    private var engine: Task<Engine?, Never>?
    var failed = false

    private let failure = NSMenuItem(title: "글자를 읽지 못했습니다", action: nil, keyEquivalent: "")
    private let chooser = NSMenuItem(title: "", action: #selector(choose), keyEquivalent: "")
    private let remover = NSMenuItem(title: "렌즈 치우기", action: #selector(putAway), keyEquivalent: "")

    func applicationDidFinishLaunching(_ notification: Notification) {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        item.button?.image = NSImage(systemSymbolName: "text.viewfinder", accessibilityDescription: "Gukhanmun Lens")
        let menu = NSMenu()
        menu.delegate = self
        menu.autoenablesItems = false
        failure.isEnabled = false
        chooser.target = self
        remover.target = self
        menu.items = [
            failure, chooser, remover, .separator(),
            NSMenuItem(title: "끝내기", action: #selector(NSApplication.terminate), keyEquivalent: ""),
        ]
        item.menu = menu
        status = item

        NotificationCenter.default.addObserver(
            self, selector: #selector(screensChanged),
            name: NSApplication.didChangeScreenParametersNotification, object: nil)

        // UserDefaults takes `-lens "{{x, y}, {width, height}}"` for a broken property list and drops it.
        let argument = CommandLine.arguments.drop { $0 != "-lens" }.dropFirst().first
        if let (area, screen) = (argument ?? defaults.string(forKey: "lens")).flatMap({ fit(NSRectFromString($0)) }) {
            if mayRecord() { place(area, on: screen) }
        } else {
            choose()
        }
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        failure.isHidden = !failed
        chooser.title = lens == nil ? "영역 선택" : "영역 다시 선택"
        remover.isEnabled = lens != nil
    }

    // MARK: - Choosing an area

    @objc private func choose() {
        guard selection.isEmpty, mayRecord() else { return }
        selection = NSScreen.screens.map { screen in
            let view = SelectionView { [weak self] area in self?.chose(area) }
            return OverlayPanel(frame: screen.frame, level: .screenSaver, view: view)
        }
        selection.forEach { $0.orderFrontRegardless() }
        // A panel that does not activate its app gets the keyboard and leaves the other app in front.
        (selection.first { $0.frame.contains(NSEvent.mouseLocation) } ?? selection.first)?.makeKey()
    }

    private func chose(_ area: CGRect?) {
        selection.forEach { $0.orderOut(nil) }
        selection = []
        guard let (area, screen) = area.flatMap(fit) else { return }
        defaults.set(NSStringFromRect(area), forKey: "lens")
        place(area, on: screen)
    }

    // MARK: - The lens

    private func place(_ area: CGRect, on screen: NSScreen) {
        remove()
        let view = LensView()
        view.scale = screen.backingScaleFactor
        let frame = area.insetBy(dx: -LensView.border, dy: -LensView.border)
        let panel = OverlayPanel(frame: frame, level: .statusBar, view: view)
        panel.ignoresMouseEvents = true
        panel.orderFrontRegardless()
        lens = Placed(
            area: area, screen: screen.frame, scale: screen.backingScaleFactor, display: screen.number,
            panel: panel, view: view)
        capture()
    }

    /// Ends the stream of the lens, if any, and gives the number for the next one.
    @discardableResult private func endCapture() -> Int {
        let number = wanted.withLock { number in
            number += 1
            return number
        }
        lens?.capture?.stop()
        lens?.capture = nil
        lens?.view.patches = []
        failed = false
        return number
    }

    private func remove() {
        endCapture()
        lens?.panel.orderOut(nil)
        lens = nil
    }

    @objc private func putAway() {
        remove()
        defaults.removeObject(forKey: "lens")
    }

    private func capture() {
        let number = endCapture()
        Task {
            guard let engine = await load() else {
                guard lens != nil else { return }
                remove()
                alert("글자를 읽을 준비를 하지 못했습니다", "Gukhanmun Lens를 다시 설치해 주세요.")
                return
            }
            guard number == wanted.withLock({ $0 }), let lens,
                  let screen = NSScreen.screens.first(where: { $0.number == lens.display })
            else { return }
            let capture = Capture(number: number, engine: engine, scale: Int(lens.scale))
            self.lens?.capture = capture
            do {
                try await capture.start(area: lens.area, on: screen)
            } catch {
                stopped(number, error)
            }
        }
    }

    /// Loads the library for the first lens. It stays for the life of the process.
    private func load() async -> Engine? {
        let task = engine ?? Task.detached(priority: .userInitiated) {
            let program = Bundle.main.bundleURL.appending(path: "Contents/Helpers/gukhanmun").path
            let readings = Bundle.main.path(forResource: "readings", ofType: "gukfst") ?? ""
            return lens_new(program, readings).map(Engine.init)
        }
        engine = task
        let loaded = await task.value
        if loaded == nil { engine = nil }
        return loaded
    }

    func show(_ patches: [Patch], from number: Int) {
        if number == wanted.withLock({ $0 }) { lens?.view.patches = patches }
    }

    func stopped(_ number: Int, _ error: any Error) {
        guard number == wanted.withLock({ $0 }), lens != nil else { return }
        switch (error as? SCStreamError)?.code {
        case .userStopped:
            putAway()
        case .userDeclined:
            remove()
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
        guard let lens else { return }
        guard let screen = NSScreen.screens.first(where: { $0.number == lens.display }) else { return remove() }
        if screen.frame == lens.screen && screen.backingScaleFactor == lens.scale { return }
        // The same place on the display, wherever the display is now.
        let moved = lens.area.offsetBy(dx: screen.frame.minX - lens.screen.minX, dy: screen.frame.maxY - lens.screen.maxY)
        guard let (area, screen) = fit(moved) else { return remove() }
        place(area, on: screen)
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
        let alert = NSAlert()
        alert.messageText = message
        alert.informativeText = detail
        buttons.forEach { alert.addButton(withTitle: $0) }
        alert.window.level = .floating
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
