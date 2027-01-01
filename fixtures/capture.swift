// Captures fixtures/screens/*.png the way the lens does: ScreenCaptureKit, one window, 1 pixel per point.
//
//     swift fixtures/capture.swift [NN ...]          # no argument: every job
//
// Only windows this script opens are captured. The text found in each region is printed as a draft
// for the .txt file (digital jobs only); the .txt files are checked by eye and never overwritten.
// Needs screen-recording permission, a 2x display, Google Chrome and the network.
import AppKit
import CryptoKit
import PDFKit
import ScreenCaptureKit
import WebKit

enum Source {
    // A web page: `count` visual lines under `root`, starting at the line that contains `first`.
    case webkit(url: String, root: String, first: String, count: Int, width: Int, css: String, dark: Bool)
    case chrome(url: String, root: String, first: String, count: Int, width: Int, css: String, dark: Bool)
    // Wikisource wikitext (pinned revision) from `from` through `to`, set in an AppKit text view.
    case text(revision: Int, from: String, to: String, font: String, size: CGFloat, width: CGFloat, dark: Bool)
    // A rectangle of a scanned PDF page, in page points from the top left, drawn by PDFKit at `zoom`.
    case scan(file: String, sha256: String, page: Int, rect: CGRect, zoom: CGFloat)
}

let wikisource = "https://ko.wikisource.org/w/index.php?oldid="

// Gazette scans on Wikimedia Commons, pinned by hash.
let gazette1963 = ("관보(호외)(1963년5월11일).pdf", "1b50f28907effb04030dc7962f328edb291090ea57475f2d0c3b7b09d84b98b3")
let gazette1965April = ("관보(호외)(1965년4월1일).pdf", "7e3fd55f681bad97d9e1d4460769c929e8ccc401ed6d07d8dc341c5854911fcd")
let gazette1965October = ("관보제4181호(1965년10월28일).pdf", "580a24a958ba2f618fd05513ce680450df869589c131e7de4d05563d0dbb6f9d")

func gazette(_ file: (String, String), _ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat,
             zoom: CGFloat) -> Source {
    .scan(file: file.0, sha256: file.1, page: 1, rect: CGRect(x: x, y: y, width: width, height: height), zoom: zoom)
}

let article = "#mw-content-text"
let noEdit = ".mw-editsection { display: none }"
let noIcons = "a.rp-link::after { content: none !important }"  // the arrow after external links
let design = "https://gukhanmun.org/ko-Kore/internals/design"

let jobs: [(String, Source)] = [
    ("01-wikisource-constitution-1948", .webkit(
        url: wikisource + "418801", root: article, first: "悠久한", count: 22, width: 820,
        css: noEdit + "figure, .thumb { display: none !important } #mw-content-text ul { list-style: none }", dark: false)),
    ("02-gukhanmun-design", .chrome(
        url: design, root: "body", first: "Gukhanmun은", count: 18, width: 900, css: noIcons, dark: false)),
    ("03-textview-february-8-declaration", .text(
        revision: 430651, from: "全朝鮮靑年獨立團은", to: "約束하엿도다",
        font: "AppleSDGothicNeo-Regular", size: 15, width: 640, dark: false)),
    ("04-wikisource-march-1-declaration-myungjo", .webkit(
        url: wikisource + "459928", root: article, first: "吾等은", count: 16, width: 840,
        css: "#mw-content-text, #mw-content-text * { font-family: AppleMyungjo !important }", dark: false)),
    ("05-textview-reconstruction-essay-myungjo", .text(
        revision: 469410, from: "나는 많은 希望과", to: "맺아지이다.",
        font: "NanumMyeongjo", size: 16, width: 600, dark: false)),
    ("06-gukhanmun-design-dark", .chrome(
        url: design, root: "body", first: "엔진은 形式 中立的이다", count: 16, width: 900, css: noIcons, dark: true)),
    ("07-wikisource-constitution-1960-dark", .webkit(
        url: wikisource + "407860", root: article, first: "第八條", count: 20, width: 760, css: noEdit, dark: true)),
    ("08-law-civil-act-small", .webkit(
        url: "https://www.law.go.kr/LSW/lsInfoP.do?lsiSeq=284415&chrClsCd=010201", root: "body",
        first: "第103條", count: 21, width: 1000,
        css: ".lawico01, .lawcon input, .lawcon .checkbox, .lawcon .checkbox + * img { display: none !important }"
            + ".pgroup, .lawcon p { margin: 0 !important; padding-top: 2px !important; padding-bottom: 2px !important }"
            + ".lawcon, .lawcon * { font-size: 13px !important; line-height: 1.6 !important }", dark: false)),
    ("09-wikisource-reconstruction-essay-small", .chrome(
        url: wikisource + "469410", root: article, first: "近來에 全世界를 通하여", count: 22, width: 900,
        css: noEdit + "#mw-content-text, #mw-content-text * { font-size: 11px !important }", dark: false)),
    ("10-gwanbo-1965-education-officials-scan", gazette(gazette1965October, 78, 463, 223, 236, zoom: 2.4)),
    ("11-gwanbo-1963-lodging-rule-scan", gazette(gazette1963, 111, 409, 220.5, 296, zoom: 2.4)),
    ("12-gwanbo-1965-tuition-rule-scan", gazette(gazette1965April, 13.7, 564, 275, 123, zoom: 2.6)),
    ("13-gwanbo-1963-gangwon-ordinance-scan", gazette(gazette1963, 338.7, 206, 222.3, 179.5, zoom: 2.4)),
]

struct Failure: Error, CustomStringConvertible {
    let description: String
    init(_ d: String) { description = d }
}

func pause(_ seconds: Double) async { try? await Task.sleep(nanoseconds: UInt64(seconds * 1e9)) }

func fetch(_ url: String) async throws -> Data {
    var request = URLRequest(url: URL(string: url)!)
    request.setValue("fixture-capture/1.0", forHTTPHeaderField: "User-Agent")
    let (data, response) = try await URLSession.shared.data(for: request)
    let status = (response as! HTTPURLResponse).statusCode
    guard status == 200 else { throw Failure("HTTP \(status) for \(url)") }
    return data
}

// MARK: capture

func shoot(pid: pid_t, window: CGWindowID? = nil) async throws -> CGImage {
    let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
    let mine = content.windows.filter { $0.owningApplication?.processID == pid && $0.windowLayer == 0 }
    let found = window.map { id in mine.first { $0.windowID == id } }
        ?? mine.max { $0.frame.width * $0.frame.height < $1.frame.width * $1.frame.height }
    guard let w = found else { throw Failure("no window of process \(pid) on screen") }
    let config = SCStreamConfiguration()
    config.width = Int(w.frame.width)
    config.height = Int(w.frame.height)
    config.showsCursor = false
    config.ignoreShadowsSingleWindow = true
    config.colorSpaceName = CGColorSpace.sRGB
    return try await SCScreenshotManager.captureImage(
        contentFilter: SCContentFilter(desktopIndependentWindow: w), configuration: config)
}

// Crops without resampling and writes an RGB PNG without alpha.
func save(_ image: CGImage, crop: CGRect, to url: URL) throws {
    guard let part = image.cropping(to: crop), part.width == Int(crop.width), part.height == Int(crop.height)
    else { throw Failure("crop \(crop) is outside the \(image.width)x\(image.height) capture") }
    let context = CGContext(
        data: nil, width: part.width, height: part.height, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    context.interpolationQuality = .none
    context.draw(part, in: CGRect(x: 0, y: 0, width: part.width, height: part.height))
    let out = CGImageDestinationCreateWithURL(url as CFURL, "public.png" as CFString, 1, nil)!
    CGImageDestinationAddImage(out, context.makeImage()!, nil)
    guard CGImageDestinationFinalize(out) else { throw Failure("cannot write \(url.path)") }
}

@MainActor func show(_ view: NSView, dark: Bool) async -> NSWindow {
    let window = NSWindow(
        contentRect: CGRect(origin: CGPoint(x: 60, y: 60), size: view.frame.size),
        styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.hasShadow = false
    window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
    window.contentView = view
    window.orderFrontRegardless()  // visible, but never takes the keyboard focus
    await pause(0.5)
    return window
}

// MARK: web pages

// Returns {lines, x, y, width, height} in viewport points, or throws with the lines it did see.
func pageScript(root: String, first: String, count: Int, css: String, dark: Bool) -> String {
    let args = String(data: try! JSONSerialization.data(
        withJSONObject: [root, first, count, css, dark]), encoding: .utf8)!
    return """
    (async ([rootSelector, first, count, css, dark]) => {
      const wait = ms => new Promise(r => setTimeout(r, ms));
      const style = document.createElement('style'); style.textContent = css; document.head.append(style);
      if (dark) {
        const c = document.documentElement.classList;
        c.remove('skin-theme-clientpref-day'); c.add('skin-theme-clientpref-night');
      }
      let root;
      for (let i = 0; i < 40 && !(root = document.querySelector(rootSelector))?.textContent.includes(first); i++)
        await wait(250);
      if (!root) throw new Error('no element ' + rootSelector);
      await document.fonts.ready;
      const lines = () => {
        const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT), out = [];
        for (let node; (node = walker.nextNode());) {
          const el = node.parentElement, s = getComputedStyle(el);
          if (s.visibility !== 'visible' || el.closest('script,style')) continue;
          let faded = false;
          for (let e = el; e && !faded; e = e.parentElement) faded = getComputedStyle(e).opacity === '0';
          if (faded) continue;
          let i = 0;
          for (const ch of node.data) {
            const range = document.createRange();
            range.setStart(node, i); range.setEnd(node, i += ch.length);
            const b = range.getClientRects()[0];
            if (!b || !b.width || !b.height) continue;
            const mid = (b.top + b.bottom) / 2;
            let line = out[out.length - 1];
            if (!line || mid < line.top || mid > line.bottom)
              out.push(line = {text: '', top: b.top, bottom: b.bottom, left: 1e9, right: -1e9, chars: []});
            line.text += ch;
            if (ch.trim()) {
              line.left = Math.min(line.left, b.left); line.right = Math.max(line.right, b.right);
              line.chars.push([el, b]);
            }
          }
        }
        return out.filter(l => l.text.trim());
      };
      let all = lines(), at = all.findIndex(l => l.text.includes(first));
      if (at < 0) throw new Error('no line with ' + first + ' in:\\n' + all.map(l => l.text).join('\\n'));
      // Twice: some pages reflow or collapse a header on the first scroll.
      for (let pass = 0; pass < 2; pass++) {
        let scroller = all[at].chars[0][0];
        while (scroller && !(scroller.scrollHeight > scroller.clientHeight &&
                             /auto|scroll/.test(getComputedStyle(scroller).overflowY))) scroller = scroller.parentElement;
        (scroller || document.scrollingElement).scrollTop += all[at].top - 160;
        await wait(1500);
        all = lines(); at = all.findIndex(l => l.text.includes(first));
      }
      const part = all.slice(at, at + count);
      for (const line of part) for (const [el, b] of line.chars) {
        const top = document.elementFromPoint((b.left + b.right) / 2, (b.top + b.bottom) / 2);
        if (!top || !(el.contains(top) || top.contains(el))) throw new Error('covered or off screen: ' + line.text);
      }
      // Pad by at most half the gap to the neighbouring line, so that none of it shows.
      const pad = gap => Math.max(0, Math.min(10, Math.floor(gap / 2)));
      const top = part[0].top, bottom = part[part.length - 1].bottom;
      const y = Math.floor(top) - pad(at > 0 ? top - all[at - 1].bottom : 20);
      const end = Math.ceil(bottom) + pad(all[at + count] ? all[at + count].top - bottom : 20);
      const x = Math.floor(Math.min(...part.map(l => l.left))) - 12;
      const right = Math.ceil(Math.max(...part.map(l => l.right))) + 12;
      // Anything visible that is not in the DOM text would be missing from the draft.
      for (const el of root.querySelectorAll('*')) {
        const b = el.getBoundingClientRect(), s = getComputedStyle(el);
        if (!b.width || !b.height || s.visibility !== 'visible' || b.bottom <= y || b.top >= end ||
            b.right <= x || b.left >= right) continue;
        const generated = ['::before', '::after'].map(p => getComputedStyle(el, p).content)
          .filter(c => !['none', 'normal', '""'].includes(c));
        if (el.matches('img,svg,video,canvas,input,button,select') || generated.length ||
            (s.display === 'list-item' && s.listStyleType !== 'none'))
          throw new Error('not text inside the region: ' + el.outerHTML.slice(0, 200) + ' ' + generated);
      }
      return {lines: part.map(l => l.text.replace(/\\s+/g, ' ').trim()), x, y, width: right - x, height: end - y,
              font: getComputedStyle(part[0].chars[0][0]).fontFamily + ' / ' +
                    getComputedStyle(part[0].chars[0][0]).fontSize,
              inner: innerHeight};
    })(\(args))
    """
}

struct Region {
    let lines: [String], crop: CGRect, font: String, inner: CGFloat
    init(_ value: Any?) throws {
        guard let d = value as? [String: Any] else { throw Failure("no region: \(String(describing: value))") }
        func n(_ k: String) -> CGFloat { CGFloat((d[k] as! NSNumber).doubleValue) }
        lines = d["lines"] as! [String]
        crop = CGRect(x: n("x"), y: n("y"), width: n("width"), height: n("height"))
        font = d["font"] as! String
        inner = n("inner")
    }
}

final class Loaded: NSObject, WKNavigationDelegate {
    var done: CheckedContinuation<Void, Error>?
    func webView(_ w: WKWebView, didFinish n: WKNavigation!) { done?.resume(); done = nil }
    func webView(_ w: WKWebView, didFail n: WKNavigation!, withError e: Error) { done?.resume(throwing: e); done = nil }
    func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) {
        done?.resume(throwing: e); done = nil
    }
}

@MainActor func webkit(url: String, script: String, width: Int, dark: Bool) async throws -> (CGImage, Region) {
    let configuration = WKWebViewConfiguration()
    configuration.websiteDataStore = .nonPersistent()
    let view = WKWebView(frame: CGRect(x: 0, y: 0, width: width, height: 1200), configuration: configuration)
    let window = await show(view, dark: dark)
    defer { window.close() }
    let loaded = Loaded()
    view.navigationDelegate = loaded
    try await withCheckedThrowingContinuation { c in
        loaded.done = c
        view.load(URLRequest(url: URL(string: url)!))
    }
    await pause(3)
    let value: Any?
    do {
        value = try await view.callAsyncJavaScript("return await \(script)", contentWorld: .page)
    } catch let error as NSError {
        throw Failure(error.userInfo["WKJavaScriptExceptionMessage"] as? String ?? "\(error)")
    }
    let region = try Region(value)
    await pause(1)
    return (try await shoot(pid: getpid(), window: CGWindowID(window.windowNumber)), region)
}

// A separate Chrome with a throwaway profile, driven over the DevTools protocol.
@MainActor func chrome(url: String, script: String, width: Int, dark: Bool) async throws -> (CGImage, Region) {
    let profile = FileManager.default.temporaryDirectory.appendingPathComponent("capture-chrome-\(UUID())")
    let port = Int.random(in: 20000..<60000)
    let open = Process()
    open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    open.arguments = [
        "-g", "-n", "-a", "Google Chrome", "--args", "--user-data-dir=\(profile.path)",
        "--remote-debugging-port=\(port)", "--no-first-run", "--no-default-browser-check",
        "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding",
        "--window-size=\(width),1200", "--window-position=60,40", "--accept-lang=ko-Kore", "--app=\(url)",
    ]
    try open.run()
    open.waitUntilExit()
    var pid: pid_t = 0
    defer {
        if pid > 0 {
            kill(pid, SIGTERM)
            for _ in 0..<50 where kill(pid, 0) == 0 { usleep(100_000) }
        }
        try? FileManager.default.removeItem(at: profile)
    }
    var socket: URLSessionWebSocketTask?
    for _ in 0..<60 {
        await pause(0.5)
        if pid == 0 {
            let ps = Process(), pipe = Pipe()
            ps.executableURL = URL(fileURLWithPath: "/bin/ps")
            ps.arguments = ["-axww", "-o", "pid=,command="]
            ps.standardOutput = pipe
            try ps.run()
            let text = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
            let main = text.split(separator: "\n").first { $0.contains(profile.path) && !$0.contains("--type=") }
            pid = main.flatMap { pid_t($0.split(separator: " ")[0]) } ?? 0
        }
        guard let data = try? await fetch("http://127.0.0.1:\(port)/json/list"),
              let pages = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]],
              let page = pages.first(where: { $0["type"] as? String == "page" && ($0["url"] as? String)?.hasPrefix("http") == true }),
              let address = page["webSocketDebuggerUrl"] as? String else { continue }
        socket = URLSession.shared.webSocketTask(with: URL(string: address)!)
        break
    }
    guard let socket, pid > 0 else { throw Failure("Chrome did not start") }
    socket.maximumMessageSize = 1 << 24
    socket.resume()
    var id = 0
    func send(_ method: String, _ params: [String: Any]) async throws -> [String: Any] {
        id += 1
        let message: [String: Any] = ["id": id, "method": method, "params": params]
        try await socket.send(.string(String(decoding: try JSONSerialization.data(withJSONObject: message), as: UTF8.self)))
        while true {
            guard case .string(let reply) = try await socket.receive() else { continue }
            let object = try JSONSerialization.jsonObject(with: Data(reply.utf8)) as! [String: Any]
            if object["id"] as? Int == id { return object["result"] as? [String: Any] ?? object }
        }
    }
    _ = try await send("Emulation.setEmulatedMedia",
                       ["features": [["name": "prefers-color-scheme", "value": dark ? "dark" : "light"]]])
    _ = try await send("Page.reload", [:])
    await pause(5)
    let reply = try await send("Runtime.evaluate",
                               ["expression": script, "awaitPromise": true, "returnByValue": true])
    if let details = reply["exceptionDetails"] { throw Failure("\(details)") }
    let region = try Region((reply["result"] as? [String: Any])?["value"])
    await pause(1)
    let image = try await shoot(pid: pid)
    // The title bar sits above the page.
    let shifted = region.crop.offsetBy(dx: 0, dy: CGFloat(image.height) - region.inner)
    return (image, try Region(["lines": region.lines, "x": shifted.minX, "y": shifted.minY, "width": shifted.width,
                               "height": shifted.height, "font": region.font, "inner": region.inner]))
}

// MARK: native text view

func plain(wikitext: String) -> String {
    var s = wikitext
    for (pattern, with) in [
        ("(?s)<!--.*?-->|<ref[^>]*/>|(?s)<ref.*?</ref>", ""), ("\\{\\{[^{}]*\\}\\}", ""),
        ("\\[\\[(?:[^\\]|]*\\|)?([^\\]]*)\\]\\]", "$1"), ("<[^>]+>|'''?", ""), ("(?m)^[:*#; 　]+", ""),
        ("\n{2,}", "\n"),
    ] {
        s = s.replacingOccurrences(of: pattern, with: with, options: .regularExpression)
    }
    return s.precomposedStringWithCanonicalMapping
}

@MainActor func textView(revision: Int, from: String, to: String, font name: String, size: CGFloat,
                         width: CGFloat, dark: Bool) async throws -> (CGImage, [String]) {
    let raw = String(decoding: try await fetch(wikisource + "\(revision)&action=raw"), as: UTF8.self)
    let all = plain(wikitext: raw)
    guard let start = all.range(of: from), let end = all.range(of: to, range: start.lowerBound..<all.endIndex)
    else { throw Failure("text not found in revision \(revision):\n\(all.prefix(3000))") }
    guard let font = NSFont(name: name, size: size) else { throw Failure("no font \(name)") }
    let view = NSTextView(usingTextLayoutManager: false)
    view.frame = CGRect(x: 0, y: 0, width: width, height: 100)
    view.isEditable = false
    view.isSelectable = false
    view.textContainerInset = NSSize(width: 10, height: 10)
    view.backgroundColor = dark ? NSColor(white: 0.12, alpha: 1) : .white
    let style = NSMutableParagraphStyle()
    style.lineSpacing = (size * 0.45).rounded()
    view.textStorage!.setAttributedString(NSAttributedString(
        string: String(all[start.lowerBound..<end.upperBound]),
        attributes: [.font: font, .paragraphStyle: style,
                     .foregroundColor: dark ? NSColor(white: 0.86, alpha: 1) : NSColor(white: 0.08, alpha: 1)]))
    let layout = view.layoutManager!
    layout.ensureLayout(for: view.textContainer!)
    var lines: [String] = []
    let text = view.string as NSString
    layout.enumerateLineFragments(forGlyphRange: NSRange(location: 0, length: layout.numberOfGlyphs)) { _, _, _, glyphs, _ in
        let characters = layout.characterRange(forGlyphRange: glyphs, actualGlyphRange: nil)
        lines.append(text.substring(with: characters).trimmingCharacters(in: .whitespacesAndNewlines))
    }
    view.isVerticallyResizable = false
    view.frame.size.height = ceil(layout.usedRect(for: view.textContainer!).height) + 20
    let window = await show(view, dark: dark)
    defer { window.close() }
    await pause(1)
    return (try await shoot(pid: getpid(), window: CGWindowID(window.windowNumber)), lines)
}

// MARK: scans

final class ScanView: NSView {
    var document: PDFDocument!  // a PDFPage does not retain its document
    var page: PDFPage!
    var rect = CGRect.zero
    var zoom: CGFloat = 1
    override func draw(_ dirty: NSRect) {
        let context = NSGraphicsContext.current!.cgContext
        NSColor.white.setFill()
        bounds.fill()
        context.scaleBy(x: zoom, y: zoom)
        context.translateBy(x: -rect.minX, y: -(page.bounds(for: .mediaBox).height - rect.maxY))
        page.draw(with: .mediaBox, to: context)
    }
}

@MainActor func scan(file: String, sha256: String, page: Int, rect: CGRect, zoom: CGFloat) async throws -> CGImage {
    let path = "https://commons.wikimedia.org/wiki/Special:FilePath/"
        + file.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed)!
    let data = try await fetch(path)
    let digest = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    guard digest == sha256 else { throw Failure("\(file): sha256 \(digest), expected \(sha256)") }
    guard let document = PDFDocument(data: data), let pdfPage = document.page(at: page - 1) else { throw Failure("\(file): no page \(page)") }
    let view = ScanView(frame: CGRect(x: 0, y: 0, width: (rect.width * zoom).rounded(),
                                      height: (rect.height * zoom).rounded()))
    (view.document, view.page, view.rect, view.zoom) = (document, pdfPage, rect, zoom)
    let window = await show(view, dark: false)
    defer { window.close() }
    await pause(2)
    return try await shoot(pid: getpid(), window: CGWindowID(window.windowNumber))
}

// MARK: main

@MainActor func run(_ name: String, _ source: Source, into folder: URL) async throws {
    let out = folder.appendingPathComponent(name + ".png")
    let image: CGImage
    var crop: CGRect?
    var lines: [String] = []
    var note = ""
    switch source {
    case let .webkit(url, root, first, count, width, css, dark), let .chrome(url, root, first, count, width, css, dark):
        let script = pageScript(root: root, first: first, count: count, css: css, dark: dark)
        let region: Region
        if case .webkit = source {
            (image, region) = try await webkit(url: url, script: script, width: width, dark: dark)
        } else {
            (image, region) = try await chrome(url: url, script: script, width: width, dark: dark)
        }
        (crop, lines, note) = (region.crop, region.lines, region.font)
    case let .text(revision, from, to, font, size, width, dark):
        (image, lines) = try await textView(revision: revision, from: from, to: to, font: font, size: size,
                                            width: width, dark: dark)
    case let .scan(file, sha256, page, rect, zoom):
        image = try await scan(file: file, sha256: sha256, page: page, rect: rect, zoom: zoom)
    }
    let area = crop ?? CGRect(x: 0, y: 0, width: image.width, height: image.height)
    try save(image, crop: area, to: out)
    print("== \(name) \(Int(area.width))x\(Int(area.height)) \(note)")
    lines.forEach { print($0.precomposedStringWithCanonicalMapping) }  // no compatibility hanja
}

let wanted = Array(CommandLine.arguments.dropFirst())
let folder = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("screens")
guard CGPreflightScreenCaptureAccess() else { fatalError("no screen-recording permission") }
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
Task { @MainActor in
    var failed = false
    try! FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    for (name, source) in jobs where wanted.isEmpty || wanted.contains(String(name.prefix(2))) {
        do { try await run(name, source, into: folder) } catch {
            failed = true
            print("!! \(name): \(error)")
        }
    }
    exit(failed ? 1 : 0)
}
app.run()
