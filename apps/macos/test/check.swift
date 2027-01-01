// Puts the built app over a page of mixed script and measures it the way a reader sees it: from the screen.
//
//     swiftc -O apps/macos/test/check.swift -o target/check && target/check [seconds of stillness]
//
// Needs screen recording permission for the terminal. Look at the pictures it leaves in target/check-*.png.
import AppKit
import ScreenCaptureKit
import WebKit

let program = "target/Gukhanmun Lens.app/Contents/MacOS/Gukhanmun Lens"
let stillness = CommandLine.arguments.dropFirst().first.flatMap(Double.init) ?? 60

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

func run(_ path: String, _ arguments: [String]) -> String {
    let (process, pipe) = (Process(), Pipe())
    process.executableURL = URL(fileURLWithPath: path)
    process.arguments = arguments
    process.standardOutput = pipe
    try! process.run()
    return String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
}

@MainActor func main() async throws {
    let app = Process()
    let screen = NSScreen.main!
    let frame = CGRect(x: screen.visibleFrame.maxX - 800, y: screen.visibleFrame.minY + 20, width: 780, height: 560)
    let area = frame.insetBy(dx: 10, dy: 10)
    let page = WKWebView(frame: CGRect(origin: .zero, size: frame.size))
    let window = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    window.level = .floating
    window.appearance = NSAppearance(named: .aqua)
    window.contentView = page
    window.orderFrontRegardless()
    page.loadHTMLString(html, baseURL: nil)
    try await Task.sleep(for: .seconds(1.5))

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
        let picture = NSBitmapImageRep(cgImage: try await look())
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

    app.executableURL = URL(fileURLWithPath: program)
    app.arguments = ["-lens", NSStringFromRect(area)]
    try app.run()
    defer { app.terminate() }
    try await settle("start")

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
    do { try await main() } catch { print(error) }
    exit(0)
}
application.run()
