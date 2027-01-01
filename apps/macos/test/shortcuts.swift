// Checks the shortcuts and the settings window without showing it. It holds rare key combinations while it runs.

import AppKit
import Carbon.HIToolbox

@MainActor @main struct Check {
    static let suite = "gukhanmun-lens-shortcuts-test"
    static let defaults = UserDefaults(suiteName: suite)!
    static let rare: NSEvent.ModifierFlags = [.control, .option, .shift, .command]
    static let one = Shortcut(keyCode: kVK_F17, modifiers: rare)
    static let two = Shortcut(keyCode: kVK_F18, modifiers: rare)
    static let three = Shortcut(keyCode: kVK_F19, modifiers: rare)
    static var performed: [Action] = []
    static var failed = false

    static func check(_ passed: Bool, _ what: String) {
        print(passed ? "ok  " : "FAIL", what)
        if !passed { failed = true }
    }

    static func open() -> Shortcuts { Shortcuts(defaults: defaults) { performed.append($0) } }

    static func store(_ value: Any?, for action: Action) {
        defaults.set(value, forKey: "shortcut.\(action.rawValue)")
    }

    /// Takes the keys unless this process has them, which the system allows only once.
    static func take(_ shortcut: Shortcut) -> EventHotKeyRef? {
        var taken: EventHotKeyRef?
        let keys: [(NSEvent.ModifierFlags, Int)] = [
            (.control, controlKey), (.option, optionKey), (.shift, shiftKey), (.command, cmdKey),
        ]
        let carbon = keys.reduce(0) { shortcut.modifiers.contains($1.0) ? $0 | $1.1 : $0 }
        RegisterEventHotKey(
            UInt32(shortcut.keyCode), UInt32(carbon), EventHotKeyID(signature: 1, id: 99), GetEventDispatcherTarget(), 0,
            &taken)
        return taken
    }

    static func isRegistered(_ shortcut: Shortcut) -> Bool {
        guard let taken = take(shortcut) else { return true }
        UnregisterEventHotKey(taken)
        return false
    }

    /// Hands this process the event that the system sends for a registered shortcut.
    static func fire(_ number: UInt32) {
        var event: EventRef?
        CreateEvent(nil, OSType(kEventClassKeyboard), UInt32(kEventHotKeyPressed), 0, 0, &event)
        var id = EventHotKeyID(signature: 0, id: number)
        SetEventParameter(
            event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
            MemoryLayout<EventHotKeyID>.size, &id)
        SendEventToEventTarget(event, GetEventDispatcherTarget())
    }

    static func press(
        _ keyCode: Int, _ modifiers: NSEvent.ModifierFlags = [], _ characters: String = "", again: Bool = false,
        in window: NSWindow
    ) {
        let event = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: window.windowNumber,
            context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: again,
            keyCode: UInt16(keyCode))!
        if modifiers.contains(.command), window.performKeyEquivalent(with: event) { return }
        window.sendEvent(event)
    }

    static func texts(in view: NSView) -> [String] {
        ((view as? NSTextField).map { [$0.stringValue] } ?? []) + view.subviews.flatMap(texts)
    }

    static func main() {
        NSApplication.shared.setActivationPolicy(.prohibited)
        defaults.removePersistentDomain(forName: suite)
        labels()
        storing()
        refusals()
        window()
        defaults.removePersistentDomain(forName: suite)
        exit(failed ? 1 : 0)
    }

    static func labels() {
        let typed = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [.control, .option, .capsLock], timestamp: 0,
            windowNumber: 0, context: nil, characters: "ㅗ", charactersIgnoringModifiers: "ㅗ", isARepeat: false,
            keyCode: UInt16(kVK_ANSI_H))!
        let h = Shortcut(typed)
        check(h == Action.toggle.standard, "the H key under a Korean input source is the default")
        check(h.description == "⌃⌥H", "label: \(h.description)")
        check(h.spoken == "컨트롤 옵션 H", "spoken: \(h.spoken)")
        check(h.keyEquivalent == "h" && h.keyEquivalentModifierMask == [.control, .option], "menu item of ⌃⌥H")
        for (keyCode, label, equivalent) in [
            (kVK_Space, "⌃⇧스페이스", " "), (kVK_Return, "⌃⇧↩", "\r"), (kVK_LeftArrow, "⌃⇧←", "\u{F702}"),
            (kVK_F1, "⌃⇧F1", "\u{F704}"), (kVK_F20, "⌃⇧F20", "\u{F717}"), (kVK_ANSI_Keypad1, "⌃⇧숫자패드 1", "1"),
        ] {
            let key = Shortcut(keyCode: keyCode, modifiers: [.shift, .control])
            check(key.description == label && key.keyEquivalent == equivalent, "label: \(key.description)")
        }
    }

    static func storing() {
        var shortcuts = open()
        check(Action.allCases.allSatisfy { shortcuts[$0] == $0.standard }, "nothing stored gives the defaults")
        check(shortcuts.set(one, for: .toggle) == nil && isRegistered(one), "a new shortcut is registered at once")
        check(shortcuts.set(nil, for: .choose) == nil && shortcuts[.choose] == nil, "a shortcut can be removed")
        shortcuts.pause()

        shortcuts = open()
        check(shortcuts[.toggle] == one && isRegistered(one), "the new shortcut is read back")
        check(shortcuts[.choose] == nil, "the removed one stays removed")
        check(shortcuts.set(two, for: .choose) == nil, "a removed shortcut can be set again")
        performed = []
        fire(0)
        fire(1)
        check(performed == [.toggle, .choose], "each shortcut performs its own action")
        check(shortcuts.set(nil, for: .toggle) == nil && !isRegistered(one), "a removed shortcut is free at once")
        shortcuts.pause()

        for broken: Any in ["x", [1], [1, 2, 3], ["a", "b"], [-1, 0], [4, 0], [4, -1], [999, Int(rare.rawValue)]] {
            store(broken, for: .toggle)
            shortcuts = open()
            check(shortcuts[.toggle] == Action.toggle.standard, "broken value \(broken) gives the default")
            shortcuts.pause()
        }
    }

    static func refusals() {
        store([one.keyCode, Int(one.modifiers.rawValue)], for: .toggle)
        store([two.keyCode, Int(two.modifiers.rawValue)], for: .choose)
        let shortcuts = open()
        var list: Unmanaged<CFArray>?
        CopySymbolicHotKeys(&list)
        let system = (list?.takeRetainedValue() as? [[String: Any]] ?? []).first {
            let modifiers = $0[kHISymbolicHotKeyModifiers] as? Int ?? 0
            return $0[kHISymbolicHotKeyEnabled] as? Bool == true && $0[kHISymbolicHotKeyCode] as? Int ?? 999 < 128
                && (modifiers == cmdKey || modifiers == cmdKey | shiftKey)
        }
        let flags: NSEvent.ModifierFlags =
            system?[kHISymbolicHotKeyModifiers] as? Int == cmdKey ? .command : [.command, .shift]
        let taken = take(three)

        var sentences = Set<String>()
        for (shortcut, what) in [
            (Shortcut(keyCode: kVK_ANSI_K, modifiers: .shift), "no modifier"), (two, "the other action has it"),
            (Shortcut(keyCode: system?[kHISymbolicHotKeyCode] as? Int ?? 999, modifiers: flags), "the system has it"),
            (three, "registration fails"),
        ] {
            let refusal = shortcuts.set(shortcut, for: .toggle)
            check(refusal != nil && sentences.insert(refusal ?? "").inserted, "\(what): \(refusal ?? "accepted")")
            check(shortcuts[.toggle] == one && isRegistered(one), "the old one still works")
        }
        let stored = defaults.array(forKey: "shortcut.toggle") as? [Int]
        check(stored == [one.keyCode, Int(one.modifiers.rawValue)], "and stays stored")
        check(Shortcut(keyCode: kVK_F5, modifiers: []).isAllowed, "a function key needs no modifier")

        shortcuts.pause()
        store([three.keyCode, Int(three.modifiers.rawValue)], for: .toggle)
        let late = open()
        check(late.failures[.toggle] != nil && late[.toggle] == three, "a stored shortcut that is taken says so")
        UnregisterEventHotKey(taken)
        late.resume()
        check(late.failures.isEmpty && isRegistered(three), "and works once it is free")
        late.pause()
    }

    static func window() {
        store([one.keyCode, Int(one.modifiers.rawValue)], for: .toggle)
        store([two.keyCode, Int(two.modifiers.rawValue)], for: .choose)
        let shortcuts = open()
        let window = SettingsWindow(shortcuts: shortcuts)
        window.makeFirstResponder(window.initialFirstResponder)
        let field = window.firstResponder as! NSButton
        let waiting = "새 단축키를 누르세요"
        func record() {
            press(kVK_Space, [], " ", in: window)
            if field.title != waiting { check(false, "Space starts to record") }
        }
        func ended(_ how: String) {
            check(field.title != waiting && isRegistered(one) && isRegistered(two), "\(how) brings the shortcuts back")
        }

        check(field.title == one.description, "the field shows the shortcut")
        let heard = field.accessibilityLabel() ?? ""
        check(heard == "\(Action.toggle.title), \(one.spoken)", "VoiceOver: \(heard)")
        record()
        check(field.title == waiting && !isRegistered(one) && !isRegistered(two), "Space starts to record and pauses")
        press(kVK_Space, [], " ", again: true, in: window)
        check(field.title == waiting, "a Space held down is not the new shortcut")
        press(kVK_Escape, [], "\u{1B}", in: window)
        ended("Esc")
        record()
        window.resignKey()
        ended("losing the keyboard")
        record()
        window.sendEvent(
            NSEvent.mouseEvent(
                with: .leftMouseDown, location: NSPoint(x: 2, y: 2), modifierFlags: [], timestamp: 0,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!)
        ended("a click elsewhere")
        record()
        press(one.keyCode, one.modifiers, in: window)
        ended("the current shortcut")

        record()
        press(two.keyCode, two.modifiers, in: window)
        let refusal = "‘\(Action.choose.title)’에 쓰고 있는 단축키입니다."
        ended("a refused shortcut")
        check(texts(in: window.contentView!).contains(refusal), "the window says why")
        record()
        check(!texts(in: window.contentView!).contains(refusal), "until the next try")
        press(kVK_Tab, [], "\t", in: window)
        ended("Tab")
        check((window.firstResponder as? NSButton)?.title == two.description, "Tab moves to the next field")
        (window.firstResponder as? NSButton)?.performClick(nil)
        press(kVK_Tab, .shift, "\u{19}", in: window)
        check(window.firstResponder === field, "Shift-Tab moves back")

        record()
        press(three.keyCode, three.modifiers, in: window)
        check(shortcuts[.toggle] == three && isRegistered(three), "new keys are taken")
        check(field.title == three.description, "and shown")
        record()
        press(kVK_Delete, [], "\u{7F}", in: window)
        check(shortcuts[.toggle] == nil && field.title == "없음" && !isRegistered(three), "Delete removes the shortcut")

        var closed = false
        NotificationCenter.default.addObserver(
            forName: NSWindow.willCloseNotification, object: window, queue: nil
        ) { _ in MainActor.assumeIsolated { closed = true } }
        press(kVK_ANSI_W, .command, "ㅈ", in: window)
        check(closed, "⌘W closes the window")
        let second = SettingsWindow(shortcuts: shortcuts)
        (second.initialFirstResponder as! NSButton).performClick(nil)
        check(!isRegistered(two), "a click starts to record")
        second.close()
        check(isRegistered(two), "closing brings the shortcuts back")
        check(!window.isVisible, "nothing was shown")
        shortcuts.pause()
    }
}
