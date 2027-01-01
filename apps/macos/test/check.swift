// Puts the built app over a page of mixed script and checks it on the real screen.
//
//     swiftc -O apps/macos/test/check.swift -o target/check
//     target/check read [seconds of stillness]    measures how soon a reader sees hangul
//     target/check scroll                         measures how well the hangul keeps to a page that scrolls
//     target/check hold [seconds of waiting]      uses the lens and the settings with the real pointer and keyboard
//
// Needs screen recording permission for the terminal, and for `hold` the accessibility permission too. `hold` waits until
// nobody has touched the Mac for a while, 30 seconds unless given. No other copy of the app may run, since only one can
// have the shortcuts. Look at the pictures they leave in target/check-*.png.
import AppKit
import Carbon.HIToolbox
import ScreenCaptureKit
import WebKit

let program = "target/Gukhanmun Lens.app/Contents/MacOS/Gukhanmun Lens"
let arguments = CommandLine.arguments.dropFirst()
let seconds = arguments.dropFirst().first.flatMap(Double.init)
let stillness = seconds ?? 60

let paragraphs = [
    "吾等은 玆에 我 朝鮮의 獨立國임과 朝鮮人의 自主民임을 宣言하노라. 此로써 世界萬邦에 告하야 人類平等의 大義를 克明하며,",
    "第一條 <b>大韓民國은 民主共和國</b>이다. 大韓民國의 <a href='#'>主權은 國民</a>에게 있고 모든 <code>權力</code>은 國民으로부터 나온다.",
    "이종근(李琮根)은 二〇二六年 一二月 二三日에 漢字(한자)와 한글을 섞어 썼다. 東京の文化は日本語である。",
    "舊時代의 遺物인 侵略主義 强權主義의 犧牲을 作하야 有史以來 累千年에 처음으로 異民族 箝制의 痛苦를 嘗한 지 今에 十年을 過한지라.",
    "모든 國民은 法律 앞에 平等이며 性別, 信仰 또는 社會的 身分에 依하여 政治的, 經濟的, 社會的 生活의 모든 領域에 있어서 差別을 받지 아니한다.",
]
let html = """
    <meta charset=utf-8><style>
    body { font: 16px/1.7 -apple-system; margin: 20px; } code { background: #e4e8f0; padding: 2px 5px; border-radius: 4px }
    section.dark { background: #16181d; color: #e8e8e8; margin: 0 -20px; padding: 1px 20px }
    .old { font-family: AppleMyungjo }
    </style><p id=line>文化와 歷史</p>
    """ + (0..<6).map { part in
        "<section class='\(["", "dark", "old"][part % 3])'><h3>第\(["一", "二", "三", "四", "五", "六"][part])章 總綱</h3>"
            + paragraphs.map { "<p>\($0)</p>" }.joined() + "</section>"
    }.joined()

/// A ruler outside the lens and one inside, whose every row tells how far down the page it is in Gray code, and a column of
/// red hanja. They tell how far apart the screen, the lens, and its hangul are while the page scrolls.
let rulers = """
    document.body.style.margin = '20px 250px 20px 60px'
    for (const left of [2, 690]) {
        const ruler = document.body.appendChild(document.createElement('canvas'))
        ruler.width = 11, ruler.height = 2048
        ruler.style = `position: absolute; top: 0; left: ${left}px; width: 33px; height: 2048px; image-rendering: pixelated`
        const context = ruler.getContext('2d')
        for (let y = 0; y < 2048; y++) for (let bit = 0; bit < 11; bit++) {
            context.fillStyle = (y ^ y >> 1) >> bit & 1 ? '#000' : '#fff'
            context.fillRect(bit, y, 1, 1)
        }
    }
    for (let y = 10; y < 2000; y += 40) {
        const word = document.body.appendChild(document.createElement('div'))
        word.textContent = ['國民', '憲法', '歷史', '文化', '學校'][y / 10 % 5]
        word.style = `position: absolute; top: ${y}px; left: 580px; font: 20px/30px -apple-system; color: #e00000`
    }
    """

/// What one picture of the page shows, in points.
struct Sight {
    let time: Double
    let outside, inside: Int
    /// Rows with red in them. More than on a still page when hangul and hanja stand apart.
    let red: Int

    init?(_ pixels: CVPixelBuffer, _ time: Double) {
        CVPixelBufferLockBaseAddress(pixels, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixels, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(pixels)?.assumingMemoryBound(to: UInt8.self) else { return nil }
        let stride = CVPixelBufferGetBytesPerRow(pixels)
        let pixel = { (x: Int, y: Int) in base + y * 2 * stride + x * 8 }
        func row(_ left: Int, _ y: Int) -> Int {
            let gray = (0..<11).reduce(0) { $0 | (pixel(left + $1 * 3 + 1, y)[1] < 128 ? 1 << $1 : 0) }
            return [1, 2, 4, 8].reduce(gray) { $0 ^ $0 >> $1 }
        }
        self.time = time
        outside = row(2, 300)
        inside = row(690, 300)
        red = (100..<500).count { y in
            (580..<625).contains { x in
                let pixel = pixel(x, y)
                return Int(pixel[2]) - Int(pixel[1]) > 100
            }
        }
    }
}

final class Watcher: NSObject, SCStreamOutput, @unchecked Sendable {
    private(set) var sights: [Sight] = []
    let queue = DispatchQueue(label: "sights")

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard let pixels = sample.imageBuffer, let sight = Sight(pixels, sample.presentationTimeStamp.seconds) else { return }
        sights.append(sight)
    }
}

func run(_ path: String, _ arguments: [String]) -> String {
    let (process, pipe) = (Process(), Pipe())
    process.executableURL = URL(fileURLWithPath: path)
    process.arguments = arguments
    process.standardOutput = pipe
    try! process.run()
    return String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
}

/// The windows of the app, as the window server has them, the widest first. Of a lens that is its holder.
let settingsLevel = NSWindow.Level(rawValue: NSWindow.Level.statusBar.rawValue + 1)
func windows(of app: Process, at level: NSWindow.Level = .statusBar) -> [(number: Int, frame: CGRect)] {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    return all.filter { $0[kCGWindowOwnerPID as String] as? Int32 == app.processIdentifier }
        .filter { $0[kCGWindowLayer as String] as? Int == level.rawValue }
        .compactMap { window in
            guard var frame = CGRect(dictionaryRepresentation: window[kCGWindowBounds as String] as! CFDictionary),
                  frame.height > 30  // not the icon in the menu bar
            else { return nil }
            frame.origin.y = NSScreen.screens[0].frame.maxY - frame.maxY
            return (window[kCGWindowNumber as String] as! Int, frame)
        }
        .sorted { $0.frame.width > $1.frame.width }
}

var failures = 0
func expect(_ is: Bool, _ what: String) {
    print(`is` ? "ok  " : "FAIL", what)
    if !`is` { failures += 1 }
}

/// The real pointer. It stops the check when somebody else moves it.
@MainActor enum Pointer {
    static var at = NSEvent.mouseLocation

    static func post(_ type: CGEventType, _ point: CGPoint) async throws {
        let now = NSEvent.mouseLocation
        if hypot(now.x - at.x, now.y - at.y) > 3 {
            print("somebody is using the pointer")
            throw CancellationError()
        }
        let position = CGPoint(x: point.x, y: NSScreen.screens[0].frame.maxY - point.y)
        CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: position, mouseButton: .left)!.post(tap: .cghidEventTap)
        try await Task.sleep(for: .milliseconds(25))
        at = point
    }

    static func drag(from start: CGPoint, by x: CGFloat, _ y: CGFloat) async throws {
        try await post(.mouseMoved, start)
        try await post(.leftMouseDown, start)
        for step in 1...8 {
            try await post(.leftMouseDragged, CGPoint(x: start.x + x * CGFloat(step) / 8, y: start.y + y * CGFloat(step) / 8))
        }
        try await post(.leftMouseUp, CGPoint(x: start.x + x, y: start.y + y))
        try await Task.sleep(for: .milliseconds(100))
    }

    static func click(_ point: CGPoint) async throws { try await drag(from: point, by: 0, 0) }
}

@MainActor func press(_ key: Int, _ flags: CGEventFlags = []) async throws {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(key), keyDown: down)!
        event.flags = flags
        event.post(tap: .cghidEventTap)
        try await Task.sleep(for: .milliseconds(30))
    }
    try await Task.sleep(for: .milliseconds(400))
}

@MainActor func main() async throws {
    let mode = arguments.first ?? "read"
    func idle() -> Double { CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: CGEventType(rawValue: ~0)!) }
    if mode == "hold", !NSRunningApplication.runningApplications(withBundleIdentifier: "dev.chann.gukhanmun-lens").isEmpty {
        print("quit Gukhanmun Lens first")
        throw CancellationError()
    }
    while mode == "hold" && idle() < seconds ?? 30 { try await Task.sleep(for: .milliseconds(200)) }
    let app = Process()
    let screen = NSScreen.main!
    let frame = CGRect(x: screen.visibleFrame.maxX - 800, y: screen.visibleFrame.minY + 20, width: 780, height: 560)
    let area = frame.insetBy(dx: mode == "scroll" ? 50 : 10, dy: 10)
    let page = WKWebView(frame: CGRect(origin: .zero, size: frame.size))
    let window = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    window.level = .floating
    window.appearance = NSAppearance(named: .aqua)
    window.contentView = page
    window.orderFrontRegardless()
    page.loadHTMLString(html, baseURL: nil)
    try await Task.sleep(for: .seconds(1))
    if mode == "scroll" { _ = try await page.evaluateJavaScript(rulers + "; 0") }
    try await Task.sleep(for: .seconds(0.5))

    let content = try await SCShareableContent.current
    let filter = SCContentFilter(
        display: content.displays.first { $0.displayID == CGMainDisplayID() }!, excludingWindows: [])
    let configuration = SCStreamConfiguration()
    configuration.sourceRect = CGRect(
        x: area.minX, y: screen.frame.maxY - area.maxY, width: area.width, height: area.height)
    (configuration.width, configuration.height) = (Int(area.width) * 2, Int(area.height) * 2)
    configuration.showsCursor = false
    func look() async throws -> CGImage {
        try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: configuration)
    }
    func save(_ name: String) async throws {
        let whole = SCStreamConfiguration()
        let around = (windows(of: app).first?.frame ?? area).insetBy(dx: -10, dy: -10)
        whole.sourceRect = CGRect(
            x: around.minX, y: screen.frame.maxY - around.maxY, width: around.width, height: around.height)
        (whole.width, whole.height) = (Int(around.width) * 2, Int(around.height) * 2)
        whole.showsCursor = false
        let picture = NSBitmapImageRep(
            cgImage: try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: whole))
        try picture.representation(using: .png, properties: [:])!
            .write(to: URL(fileURLWithPath: "target/check-\(name).png"))
    }
    /// Seconds until the first and the last change on the screen, once it has been still for a second.
    func settle(_ name: String) async throws {
        let start = ContinuousClock.now
        var (before, first, last) = (try await look().dataProvider!.data! as Data, Duration?.none, Duration.zero)
        while ContinuousClock.now - start - last < .seconds(1) || (first == nil && ContinuousClock.now - start < .seconds(5)) {
            let now = try await look().dataProvider!.data! as Data
            if now != before {
                last = ContinuousClock.now - start
                first = first ?? last
            }
            before = now
        }
        print("\(name): first change \(first.map { "\($0 / .milliseconds(1))" } ?? "none") ms, last \(last / .milliseconds(1)) ms")
        try await save(name)
    }
    func script(_ source: String) async throws { _ = try? await page.evaluateJavaScript(source + "; 0") }

    func hold() async throws {
        let (band, header) = (CGFloat(5), CGFloat(28))
        func lens() -> CGRect { windows(of: app).first?.frame ?? .zero }
        func hit(_ point: CGPoint) -> Int { NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0) }
        func moves(_ what: String, _ start: (CGRect) -> CGPoint, by x: CGFloat, _ y: CGFloat, to end: (CGRect) -> CGRect) async throws {
            let before = lens()
            try await Pointer.drag(from: start(before), by: x, y)
            expect(lens() == end(before), "\(what): \(before) -> \(lens())")
        }

        let start = lens()
        expect(start == CGRect(x: area.minX - band, y: area.minY - band, width: area.width + 2 * band, height: area.height + band + header), "the lens is around its area: \(start)")
        let own = windows(of: app).first?.number
        let edges = [
            CGPoint(x: start.minX + 2, y: start.midY), CGPoint(x: start.maxX - 2, y: start.midY),
            CGPoint(x: start.midX, y: start.minY + 2), CGPoint(x: start.midX, y: start.maxY - 2),
            CGPoint(x: start.midX, y: start.maxY - 14),
        ]
        expect(edges.allSatisfy { hit($0) == own }, "the header and the band take clicks")
        // The first line of the page is hangul of the lens there.
        let inside = [CGPoint(x: area.midX, y: area.midY), CGPoint(x: area.minX + 30, y: area.maxY - 24)]
        expect(inside.allSatisfy { hit($0) == window.windowNumber }, "the inside leaves clicks to the page")

        let home = NSEvent.mouseLocation
        Pointer.at = home
        let front = NSWorkspace.shared.frontmostApplication

        try await script("window.clicks = 0; addEventListener('mousedown', () => clicks++)")
        for point in inside { try await Pointer.click(point) }
        expect(try await page.evaluateJavaScript("clicks") as? Int == 2, "the page got both clicks")

        // A mouse stops between two points too.
        try await moves("header", { CGPoint(x: $0.midX, y: $0.maxY - 14) }, by: -120.4, 90.3) { $0.offsetBy(dx: -120, dy: 90) }
        try await Pointer.post(.mouseMoved, CGPoint(x: lens().maxX - 2, y: lens().midY))
        try await Task.sleep(for: .milliseconds(200))
        try await save("band")
        try await moves("right side", { CGPoint(x: $0.maxX - 2, y: $0.midY) }, by: -200, 30) {
            CGRect(x: $0.minX, y: $0.minY, width: $0.width - 200, height: $0.height)
        }
        try await moves("bottom left corner", { CGPoint(x: $0.minX + 2, y: $0.minY + 2) }, by: 40, 130) {
            CGRect(x: $0.minX + 40, y: $0.minY + 130, width: $0.width - 40, height: $0.height - 130)
        }
        try await settle("moved")
        try await moves("top side", { CGPoint(x: $0.midX, y: $0.maxY - 2) }, by: 0, -50) {
            CGRect(x: $0.minX, y: $0.minY, width: $0.width, height: $0.height - 50)
        }
        try await moves("as small as it gets", { CGPoint(x: $0.maxX - 2, y: $0.minY + 2) }, by: -900, 900) {
            CGRect(x: $0.minX, y: $0.maxY - 40 - band - header, width: 160 + 2 * band, height: 40 + band + header)
        }
        try await moves("past the top of the screen", { CGPoint(x: $0.midX, y: $0.maxY - 14) }, by: 0, 3000) {
            CGRect(x: $0.minX, y: screen.visibleFrame.maxY - $0.height, width: $0.width, height: $0.height)
        }
        expect(NSWorkspace.shared.frontmostApplication == front, "the app in front stays in front")

        let last = lens()
        try await Pointer.click(CGPoint(x: last.minX + 17, y: last.maxY - 14))
        expect(windows(of: app).isEmpty && app.isRunning, "the X closes the lens and the app stays")
        _ = run("/usr/bin/open", ["target/Gukhanmun Lens.app"])
        try await Task.sleep(for: .seconds(1))
        expect(lens() == last, "opening the app again brings the lens back: \(lens())")

        let keys: CGEventFlags = [.maskControl, .maskAlternate]
        try await press(kVK_ANSI_H, keys)
        expect(windows(of: app).isEmpty, "⌃⌥H turns the lens off")
        try await press(kVK_ANSI_H, keys)
        expect(lens() == last, "and on again at its place")

        func selection() -> CGRect? { windows(of: app, at: .screenSaver).first?.frame }
        try await press(kVK_ANSI_A, keys)
        expect(selection() == screen.frame, "⌃⌥A asks for an area")
        try await press(kVK_Escape)
        expect(selection() == nil && lens() == last, "Esc gives up")
        try await press(kVK_ANSI_A, keys)
        try await Pointer.drag(from: CGPoint(x: area.minX + 20, y: area.maxY - 20), by: 400, -300)
        try await Task.sleep(for: .milliseconds(300))
        let chosen = CGRect(x: area.minX + 20, y: area.maxY - 320, width: 400, height: 300)
        expect(lens().insetBy(dx: band, dy: band).origin == chosen.origin && lens().width == 400 + 2 * band, "the lens is where it was drawn: \(lens())")
        try await settle("chosen")

        try await Pointer.click(CGPoint(x: lens().maxX - 17, y: lens().maxY - 14))
        try await Task.sleep(for: .milliseconds(500))
        guard let settings = windows(of: app, at: settingsLevel).first?.frame else { return expect(false, "the gear opens the settings") }
        expect(true, "the gear opens the settings: \(settings)")
        _ = run("/usr/sbin/screencapture", ["-x", "-l\(windows(of: app, at: settingsLevel)[0].number)", "target/check-settings.png"])
        // The keyboard is on the first field already.
        try await press(kVK_Space)
        try await press(kVK_ANSI_L, [.maskControl, .maskAlternate, .maskShift])
        try await press(kVK_ANSI_H, keys)
        expect(!windows(of: app).isEmpty, "the old shortcut does nothing")
        try await press(kVK_ANSI_L, [.maskControl, .maskAlternate, .maskShift])
        expect(windows(of: app).isEmpty, "the new shortcut turns the lens off")
        try await press(kVK_ANSI_W, .maskCommand)
        expect(windows(of: app, at: settingsLevel).isEmpty && app.isRunning, "⌘W closes the settings")
        expect(NSWorkspace.shared.frontmostApplication == front, "the app in front before has the keyboard again")
        try await press(kVK_ANSI_L, [.maskControl, .maskAlternate, .maskShift])
        expect(!windows(of: app).isEmpty, "and the lens can come back")
        try await Pointer.post(.mouseMoved, home)
    }

    func scroll() async throws {
        let around = SCStreamConfiguration()
        around.sourceRect = CGRect(x: frame.minX, y: screen.frame.maxY - frame.maxY, width: frame.width, height: frame.height)
        (around.width, around.height) = (Int(frame.width) * 2, Int(frame.height) * 2)
        around.pixelFormat = kCVPixelFormatType_32BGRA
        around.minimumFrameInterval = .zero
        around.queueDepth = 8
        let watcher = Watcher()
        let stream = SCStream(filter: filter, configuration: around, delegate: nil)
        try stream.addStreamOutput(watcher, type: .screen, sampleHandlerQueue: watcher.queue)
        try await stream.startCapture()
        func spent() -> String { run("/bin/ps", ["-o", "time=", "-p", "\(app.processIdentifier)"]).trimmingCharacters(in: .whitespacesAndNewlines) }
        try await Task.sleep(for: .seconds(0.5))
        let still = watcher.queue.sync { watcher.sights.last!.red }
        for step in [2, 8, 20] {
            let (from, before) = (watcher.queue.sync { watcher.sights.count }, spent())
            try await script("""
                { let y = 0; const next = () => { scrollTo(0, y += \(step)); if (y < \(min(step * 120, 1400))) requestAnimationFrame(next) }; next() }
                """)
            try await Task.sleep(for: .seconds(0.5))
            try await save("scroll-\(step)")
            try await Task.sleep(for: .seconds(2.5))
            let sights = watcher.queue.sync { Array(watcher.sights[from...]) }
            let moves = zip(sights, sights.dropFirst()).filter { $0.outside != $1.outside }.map(\.1)
            func median(_ values: [Double]) -> Double { values.isEmpty ? .nan : values.sorted()[values.count / 2] }
            func rate(_ place: KeyPath<Sight, Int>) -> Double {
                let times = zip(sights, sights.dropFirst()).filter { $0[keyPath: place] != $1[keyPath: place] }.map(\.1.time)
                return times.count < 2 ? 0 : Double(times.count - 1) / (times.last! - times.first!)
            }
            let late = moves.map { Double($0.outside - $0.inside) }
            let apart = moves.map { Double($0.red) / Double(still) }
            print(String(
                format: "%d points a frame: screen %.0f and lens %.0f frames/s, lens %.0f points late (worst %.0f), "
                    + "red rows %.2f (worst %.2f), CPU \(before) to \(spent())",
                step, rate(\.outside), rate(\.inside), median(late), late.max() ?? .nan, median(apart), apart.max() ?? .nan))
            try await script("scrollTo(0, 0)")
            try await Task.sleep(for: .seconds(1))
        }
        try await stream.stopCapture()
    }

    // The app opens the lens where it was last, and the user's own place comes back afterwards.
    let defaults = UserDefaults(suiteName: "dev.chann.gukhanmun-lens")!
    let keys = ["lens", "shortcut.toggle", "shortcut.choose"]
    let stored = keys.map { defaults.object(forKey: $0) }
    defer { zip(keys, stored).forEach { defaults.set($1, forKey: $0) } }
    keys.forEach(defaults.removeObject)
    defaults.set(NSStringFromRect(area), forKey: "lens")
    defaults.synchronize()
    app.executableURL = URL(fileURLWithPath: program)
    try app.run()
    defer {
        app.terminate()
        app.waitUntilExit()
    }
    try await settle("start")
    if mode == "hold" { return try await hold() }
    if mode == "scroll" { return try await scroll() }

    for text in ["國家와 民族의 將來", "金氏의 學校 第三學年"] {
        try await script("document.getElementById('line').textContent = '\(text)'")
        try await settle("one-line")
    }

    // A smooth scroll that stops between two points, as a trackpad does.
    try await script("""
        let y = 0; const timer = setInterval(() => { scrollTo(0, y += 4.5); if (y > 400) clearInterval(timer) }, 16)
        """)
    try await Task.sleep(for: .seconds(0.7))
    try await save("scrolling")
    try await settle("scrolled")
    try await script("scrollTo(0, 0)")
    try await settle("back")

    let converter = run("/usr/bin/pgrep", ["-P", "\(app.processIdentifier)"]).trimmingCharacters(in: .whitespacesAndNewlines)
    print("killing gukhanmun \(converter)", run("/bin/kill", ["-KILL", converter]))
    try await script("document.getElementById('line').textContent = '變換機가 죽은 다음'")
    try await settle("after-kill")
    print("app is running: \(app.isRunning)")

    let children = run("/usr/bin/pgrep", ["-P", "\(app.processIdentifier)"]).split(separator: "\n").map(String.init)
    let all = ([String(app.processIdentifier)] + children).joined(separator: ",")
    print("resident KiB and CPU time:\n" + run("/bin/ps", ["-o", "pid,rss,time,comm", "-p", all]))
    try await Task.sleep(for: .seconds(stillness))
    print("after \(stillness) s of stillness:\n" + run("/bin/ps", ["-o", "pid,rss,time,comm", "-p", all]))
    for id in all.split(separator: ",") {
        print(run("/usr/bin/footprint", ["-p", String(id)]).split(separator: "\n").filter { $0.contains("ootprint") }.joined(separator: " "))
    }
}

let application = NSApplication.shared
application.setActivationPolicy(.accessory)
Task { @MainActor in
    do { try await main() } catch {
        print("stopped: \(error)")
        failures += 1
    }
    exit(failures == 0 ? 0 : 1)
}
application.run()
