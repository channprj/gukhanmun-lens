// Runs the extension in the WebKit that Safari uses. Safari itself lets nobody load an extension without a click.
// Reads a command in JSON from each line of the input and answers each with a line.
import AppKit
import WebKit

struct Failure: LocalizedError {
    let errorDescription: String?
}

@MainActor
final class Tab: NSObject, WKWebExtensionTab, WKNavigationDelegate, WKScriptMessageHandler {
    let view: WKWebView
    weak var window: Window?
    private var frames: [String: WKFrameInfo] = [:]
    private var loading: CheckedContinuation<Void, any Error>?

    init(_ configuration: WKWebViewConfiguration, in window: Window) {
        // The only way to a frame is a message from it.
        let tell = WKUserScript(
            source: "webkit.messageHandlers.frame.postMessage(0)", injectionTime: .atDocumentStart, forMainFrameOnly: false,
            in: .defaultClient)
        configuration.userContentController = WKUserContentController()
        configuration.userContentController.addUserScript(tell)
        configuration.preferences.inactiveSchedulingPolicy = .none
        view = WKWebView(frame: window.window.contentLayoutRect, configuration: configuration)
        self.window = window
        super.init()
        configuration.userContentController.add(self, contentWorld: .defaultClient, name: "frame")
        view.navigationDelegate = self
        // Pages stop their animations while nobody can see them, and the window is beside the screen.
        view.setValue(false, forKey: "windowOcclusionDetectionEnabled")
    }

    func load(_ url: URL) async throws {
        try await withCheckedThrowingContinuation {
            loading = $0
            view.load(URLRequest(url: url))
        }
    }

    func run(_ expression: String, inFrameFrom host: String?) async throws -> Any? {
        let frame = host.flatMap { frames[$0] }
        if host != nil && frame == nil { throw Failure(errorDescription: "no such frame") }
        return try await view.callAsyncJavaScript("return await (\(expression))", in: frame, contentWorld: .page)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { finish(.success(())) }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) {
        finish(.failure(error))
    }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) {
        finish(.failure(error))
    }
    private func finish(_ result: Result<Void, any Error>) {
        loading?.resume(with: result)
        loading = nil
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        frames[message.frameInfo.securityOrigin.host] = message.frameInfo
    }

    func window(for context: WKWebExtensionContext) -> (any WKWebExtensionWindow)? { window }
    func webView(for context: WKWebExtensionContext) -> WKWebView? { view }
}

/// A page reacts to the pointer only in the active window. This one says that it is, without taking the focus.
final class ActiveWindow: NSWindow {
    override var isKeyWindow: Bool { true }
}

@MainActor
final class Window: NSObject, WKWebExtensionWindow, WKWebExtensionControllerDelegate {
    let window = ActiveWindow(
        contentRect: NSRect(x: -3000, y: -3000, width: 1200, height: 800), styleMask: .borderless, backing: .buffered,
        defer: false)
    private let controller = WKWebExtensionController(configuration: .nonPersistent())
    private var context: WKWebExtensionContext!
    private var tabs: [Int: Tab] = [:]
    private var opened = 0
    private var active: Tab?

    func load(_ folder: URL) async throws -> String {
        WKWebExtension.MatchPattern.registerCustomURLScheme("safari-web-extension")
        let webExtension = try await WKWebExtension(resourceBaseURL: folder)
        context = WKWebExtensionContext(for: webExtension)
        context.baseURL = URL(string: "safari-web-extension://\(UUID().uuidString)")!
        // What "Always Allow on Every Website" does in the settings of Safari.
        for permission in webExtension.requestedPermissions {
            context.setPermissionStatus(.grantedExplicitly, for: permission)
        }
        for pattern in webExtension.allRequestedMatchPatterns {
            context.setPermissionStatus(.grantedExplicitly, for: pattern)
        }
        controller.delegate = self
        window.orderBack(nil)
        try controller.load(context)
        try await context.loadBackgroundContent()
        let problems = webExtension.errors + context.errors
        guard problems.isEmpty else { throw Failure(errorDescription: "\(problems)") }
        return context.optionsPageURL!.absoluteString
    }

    func answer(_ command: [String: Any]) async throws -> Any? {
        let id = command["tab"] as? Int ?? 0
        let url = (command["url"] as? String).flatMap(URL.init)
        switch command["command"] as! String {
        case "load":
            return try await load(url!)
        case "open":
            let own = url!.scheme == context.baseURL.scheme
            let configuration = own ? context.webViewConfiguration! : WKWebViewConfiguration()
            configuration.webExtensionController = controller
            let tab = Tab(configuration, in: self)
            opened += 1
            let id = opened
            tabs[id] = tab
            controller.didOpenTab(tab)
            show(tab)
            try await tab.load(url!)
            return id
        case "go":
            try await tabs[id]!.load(url!)
        case "run":
            return try await tabs[id]!.run(command["expression"] as! String, inFrameFrom: command["frame"] as? String)
        case "front":
            show(tabs[id]!)
        case "press":
            context.performAction(for: tabs[id]!)
        case "badge":
            return context.action(for: tabs[id]!)!.badgeText
        case "move":
            let view = tabs[id]!.view
            let point = NSPoint(x: command["x"] as! Double, y: view.bounds.height - (command["y"] as! Double))
            let event = NSEvent.mouseEvent(
                with: .mouseMoved, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0)!
            view.perform(Selector(("_simulateMouseMove:")), with: event)
        case "close":
            let tab = tabs.removeValue(forKey: id)!
            if active === tab { show(tabs[tabs.keys.max()!]!) }
            controller.didCloseTab(tab)
        case let unknown:
            throw Failure(errorDescription: "unknown command \(unknown)")
        }
        return nil
    }

    private func show(_ tab: Tab) {
        let previous = active
        previous?.view.removeFromSuperview()
        active = tab
        window.contentView!.addSubview(tab.view)
        controller.didActivateTab(tab, previousActiveTab: previous)
    }

    func tabs(for context: WKWebExtensionContext) -> [any WKWebExtensionTab] { Array(tabs.values) }
    func activeTab(for context: WKWebExtensionContext) -> (any WKWebExtensionTab)? { active }

    func webExtensionController(
        _ controller: WKWebExtensionController, openWindowsFor context: WKWebExtensionContext
    ) -> [any WKWebExtensionWindow] { [self] }
    func webExtensionController(
        _ controller: WKWebExtensionController, focusedWindowFor context: WKWebExtensionContext
    ) -> (any WKWebExtensionWindow)? { self }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let window = Window()

Thread.detachNewThread {
    while let line = readLine() {
        Task { @MainActor in
            let command = try! JSONSerialization.jsonObject(with: Data(line.utf8)) as! [String: Any]
            var answer: [String: Any] = ["id": command["id"]!]
            do { answer["result"] = try await window.answer(command) ?? NSNull() } catch {
                let details = (error as NSError).userInfo["WKJavaScriptExceptionMessage"] as? String
                answer["error"] = details ?? error.localizedDescription
            }
            let data = try! JSONSerialization.data(withJSONObject: answer)
            FileHandle.standardOutput.write(data + Data("\n".utf8))
        }
    }
    exit(0)
}
app.run()
