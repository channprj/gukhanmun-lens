import AppKit
import Carbon.HIToolbox

/// What a shortcut does.
enum Action: String, CaseIterable {
    case toggle, choose

    var title: String {
        switch self {
        case .toggle: "렌즈 켜고 끄기"
        case .choose: "영역 새로 고르기"
        }
    }

    var standard: Shortcut {
        switch self {
        case .toggle: Shortcut(keyCode: kVK_ANSI_H, modifiers: [.control, .option])
        case .choose: Shortcut(keyCode: kVK_ANSI_A, modifiers: [.control, .option])
        }
    }
}

// VoiceOver reads some of the symbols by their shape, so it gets the names.
private let modifierKeys: [(flag: NSEvent.ModifierFlags, symbol: String, name: String, carbon: Int)] = [
    (.control, "⌃", "컨트롤", controlKey),
    (.option, "⌥", "옵션", optionKey),
    (.shift, "⇧", "시프트", shiftKey),
    (.command, "⌘", "커맨드", cmdKey),
]

private let functionKeys = [
    kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6, kVK_F7, kVK_F8, kVK_F9, kVK_F10,
    kVK_F11, kVK_F12, kVK_F13, kVK_F14, kVK_F15, kVK_F16, kVK_F17, kVK_F18, kVK_F19, kVK_F20,
]

/// The keys without a character to show: a label, and the character that stands for the key in a menu item.
private let namedKeys: [Int: (label: String, character: Int)] = [
    kVK_Return: ("↩", NSCarriageReturnCharacter),
    kVK_ANSI_KeypadEnter: ("⌤", NSEnterCharacter),
    kVK_Tab: ("⇥", NSTabCharacter),
    kVK_Space: ("스페이스", 0x20),
    kVK_Delete: ("⌫", NSBackspaceCharacter),
    kVK_ForwardDelete: ("⌦", NSDeleteFunctionKey),
    kVK_Escape: ("⎋", 0x1B),
    kVK_LeftArrow: ("←", NSLeftArrowFunctionKey),
    kVK_RightArrow: ("→", NSRightArrowFunctionKey),
    kVK_UpArrow: ("↑", NSUpArrowFunctionKey),
    kVK_DownArrow: ("↓", NSDownArrowFunctionKey),
    kVK_Home: ("↖", NSHomeFunctionKey),
    kVK_End: ("↘", NSEndFunctionKey),
    kVK_PageUp: ("⇞", NSPageUpFunctionKey),
    kVK_PageDown: ("⇟", NSPageDownFunctionKey),
    kVK_Help: ("도움말", NSHelpFunctionKey),
    kVK_ANSI_KeypadClear: ("⌧", NSClearLineFunctionKey),
].merging(functionKeys.enumerated().map { ($1, ("F\($0 + 1)", NSF1FunctionKey + $0)) }) { $1 }

private let keypad: Set = [
    kVK_ANSI_Keypad0, kVK_ANSI_Keypad1, kVK_ANSI_Keypad2, kVK_ANSI_Keypad3, kVK_ANSI_Keypad4, kVK_ANSI_Keypad5,
    kVK_ANSI_Keypad6, kVK_ANSI_Keypad7, kVK_ANSI_Keypad8, kVK_ANSI_Keypad9, kVK_ANSI_KeypadDecimal,
    kVK_ANSI_KeypadMultiply, kVK_ANSI_KeypadPlus, kVK_ANSI_KeypadDivide, kVK_ANSI_KeypadMinus, kVK_ANSI_KeypadEquals,
]

struct Shortcut: Equatable {
    let keyCode: Int
    let modifiers: NSEvent.ModifierFlags

    init(keyCode: Int, modifiers: NSEvent.ModifierFlags) {
        self.keyCode = keyCode
        self.modifiers = modifiers.intersection([.control, .option, .shift, .command])
    }

    init(_ event: NSEvent) {
        self.init(keyCode: Int(event.keyCode), modifiers: event.modifierFlags)
    }

    /// Any other key has to stay free for typing.
    var isAllowed: Bool {
        !modifiers.isDisjoint(with: [.control, .option, .command]) || functionKeys.contains(keyCode)
    }

    @MainActor var description: String {
        modifierKeys.filter { modifiers.contains($0.flag) }.map(\.symbol).joined() + label
    }

    @MainActor var spoken: String {
        (modifierKeys.filter { modifiers.contains($0.flag) }.map(\.name) + [label]).joined(separator: " ")
    }

    @MainActor var keyEquivalent: String {
        namedKeys[keyCode].flatMap { UnicodeScalar($0.character) }.map { String($0) } ?? character ?? ""
    }

    var keyEquivalentModifierMask: NSEvent.ModifierFlags { modifiers }

    fileprivate var carbonModifiers: Int {
        modifierKeys.filter { modifiers.contains($0.flag) }.reduce(0) { $0 | $1.carbon }
    }

    /// Whether one of the system's own shortcuts that are on has the same keys.
    fileprivate var belongsToSystem: Bool {
        var list: Unmanaged<CFArray>?
        guard CopySymbolicHotKeys(&list) == noErr, let keys = list?.takeRetainedValue() as? [[String: Any]] else {
            return false
        }
        // The keys with a function key character, such as arrows, always come with the fn bit.
        let fn = (namedKeys[keyCode]?.character ?? 0) >= NSUpArrowFunctionKey ? Int(kEventKeyModifierFnMask) : 0
        return keys.contains {
            $0[kHISymbolicHotKeyEnabled] as? Bool == true && $0[kHISymbolicHotKeyCode] as? Int == keyCode
                && ($0[kHISymbolicHotKeyModifiers] as? Int).map { $0 & ~fn } == carbonModifiers
        }
    }

    @MainActor private var label: String {
        if let named = namedKeys[keyCode] { return named.label }
        guard let character else { return "키 \(keyCode)" }
        return (keypad.contains(keyCode) ? "숫자패드 " : "") + character.uppercased()
    }

    /// What the key types in the ASCII layout: an event under a Korean input source says "ㅗ" for the H key.
    @MainActor private var character: String? {
        guard let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?.takeRetainedValue(),
              let property = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData),
              let layout = CFDataGetBytePtr(Unmanaged<CFData>.fromOpaque(property).takeUnretainedValue())
        else { return nil }
        var dead: UInt32 = 0
        var length = 0
        var characters = [UniChar](repeating: 0, count: 4)
        let status = layout.withMemoryRebound(to: UCKeyboardLayout.self, capacity: 1) {
            UCKeyTranslate(
                $0, UInt16(keyCode), UInt16(kUCKeyActionDisplay), 0, UInt32(LMGetKbdType()),
                OptionBits(kUCKeyTranslateNoDeadKeysMask), &dead, characters.count, &length, &characters)
        }
        let text = String(decoding: characters.prefix(length), as: UTF16.self)
        guard status == noErr, !text.isEmpty, text.rangeOfCharacter(from: .controlCharacters) == nil else { return nil }
        return text
    }
}

/// The shortcuts that work while any app is in front.
@MainActor final class Shortcuts {
    private let perform: (Action) -> Void
    private let defaults: UserDefaults
    private var held: [Action: Shortcut] = [:]
    private var registered: [Action: EventHotKeyRef] = [:]
    /// Why a shortcut the user has does not work, such as another app that took it first.
    private(set) var failures: [Action: String] = [:]

    init(defaults: UserDefaults = .standard, perform: @escaping (Action) -> Void) {
        self.perform = perform
        self.defaults = defaults
        for action in Action.allCases { held[action] = stored(action) }

        var pressed = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        // The handler stays for the life of the process, and so does what it points to.
        InstallEventHandler(
            GetEventDispatcherTarget(),
            { _, event, context in
                var id = EventHotKeyID()
                guard let context,
                      GetEventParameter(
                        event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID), nil,
                        MemoryLayout<EventHotKeyID>.size, nil, &id) == noErr
                else { return OSStatus(eventNotHandledErr) }
                let shortcuts = Unmanaged<Shortcuts>.fromOpaque(context).takeUnretainedValue()
                let action = Action.allCases[Int(id.id)]
                MainActor.assumeIsolated { shortcuts.perform(action) }
                return noErr
            }, 1, &pressed, Unmanaged.passRetained(self).toOpaque(), nil)
        resume()
    }

    subscript(action: Action) -> Shortcut? { held[action] }

    /// Nil when the shortcut works from now on. Otherwise says why not, and the old one stays.
    func set(_ shortcut: Shortcut?, for action: Action) -> String? {
        if let shortcut {
            guard shortcut.isAllowed else { return "⌘, ⌃, ⌥ 중 하나를 함께 눌러 주세요." }
            if let other = held.first(where: { $0.key != action && $0.value == shortcut })?.key {
                return "‘\(other.title)’에 쓰고 있는 단축키입니다."
            }
            if shortcut.belongsToSystem { return "macOS가 쓰는 단축키입니다." }
        }
        if shortcut != held[action] {
            let old = registered.removeValue(forKey: action)
            if let shortcut, let failure = register(shortcut, for: action) {
                registered[action] = old
                return failure
            }
            if let old { UnregisterEventHotKey(old) }
            held[action] = shortcut
            failures[action] = nil
        }
        defaults.set(shortcut.map { [$0.keyCode, Int($0.modifiers.rawValue)] } ?? [], forKey: key(action))
        return nil
    }

    /// Lets the keys through to the app in front.
    func pause() {
        registered.values.forEach { UnregisterEventHotKey($0) }
        registered = [:]
    }

    /// Registers every shortcut that is not.
    func resume() {
        for (action, shortcut) in held where registered[action] == nil {
            failures[action] = register(shortcut, for: action)
        }
    }

    private func register(_ shortcut: Shortcut, for action: Action) -> String? {
        let number = Action.allCases.firstIndex(of: action) ?? 0
        // Without kEventHotKeyExclusive, a shortcut that another app holds registers well and then never fires.
        let status = RegisterEventHotKey(
            UInt32(shortcut.keyCode), UInt32(shortcut.carbonModifiers),
            EventHotKeyID(signature: 0x676B_6C6E, id: UInt32(number)), GetEventDispatcherTarget(),
            OptionBits(kEventHotKeyExclusive), &registered[action])
        switch Int(status) {
        case Int(noErr): return nil
        case eventHotKeyExistsErr: return "다른 앱이 쓰고 있는 단축키입니다."
        default: return "macOS에서 쓸 수 없는 단축키입니다."
        }
    }

    private func key(_ action: Action) -> String { "shortcut.\(action.rawValue)" }

    /// An empty array is a shortcut that the user removed.
    private func stored(_ action: Action) -> Shortcut? {
        guard let numbers = defaults.array(forKey: key(action)) as? [Int] else { return action.standard }
        if numbers.isEmpty { return nil }
        guard numbers.count == 2, (0..<128).contains(numbers[0]), let flags = UInt(exactly: numbers[1]) else {
            return action.standard
        }
        let shortcut = Shortcut(keyCode: numbers[0], modifiers: NSEvent.ModifierFlags(rawValue: flags))
        return shortcut.isAllowed ? shortcut : action.standard
    }
}
