#!/usr/bin/env swift

import AppKit
import Foundation
import WebKit

private struct CheckFailure: LocalizedError {
    let text: String
    var errorDescription: String? { text }
}

private func check(_ condition: Bool, _ text: String) throws {
    if !condition { throw CheckFailure(text: text) }
}

private let docs = URL(fileURLWithPath: #filePath).standardizedFileURL.deletingLastPathComponent()
private let repo = URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true)
private let host = "crates/op-host-desktop/src/browser_presentation"

private func source(_ relative: String) throws -> String {
    try String(contentsOf: repo.appendingPathComponent(relative), encoding: .utf8)
}

// Run the exact production adapter and the same Swift-facing WebKit API as
// capture.rs. This keeps the no-build check useful if either Rust template changes.
private func script(picked: Bool, allowRefetch: Bool) throws -> String {
    let adapter = try source("\(host)/capture_source.rs")
    let fontRust = try source("\(host)/macos/font_capture.rs")
    let fontJS = try source("\(host)/macos/capture_page_sweep.js")
        + source("\(host)/macos/font_capture.js") + source("\(host)/macos/svg_source_read.js")
        + source("\(host)/macos/svg_sprite_capture.js") + source("\(host)/macos/svg_asset_capture.js")
    let extractor = try source("crates/op-html/assets/snapshot-extractor.js")
    guard let snapshot = adapter.components(separatedBy: "r#\"").dropFirst().first?
        .components(separatedBy: "\"#").first,
        let wrapper = fontRust.components(separatedBy: "r#\"").dropFirst().first?
        .components(separatedBy: "\"#").first,
        let root = adapter.components(separatedBy: "const PICKED_ROOT: &str = \"").dropFirst().first?
        .components(separatedBy: "\"").first,
        let body = extractor.components(separatedBy: "(function (options) {").dropFirst().first?
        .components(separatedBy: "  var output = JSON.stringify(snapshot").first else {
        throw CheckFailure(text: "Production capture wrapper changed")
    }
    let unescape = { (value: String) in
        value.replacingOccurrences(of: "{{", with: "{").replacingOccurrences(of: "}}", with: "}")
    }
    let rootStatement = picked ? "const root = \(root); if (!root?.isConnected) return null;" : "const root = null;"
    let svg = try source("\(host)/capture_svg_refs.js") + "\n" + source("\(host)/capture_svg.js")
    let backdrop = try source("\(host)/capture_backdrop.js")
    let compact = try source("\(host)/capture_compact.js")
    let marker = "  var target = requestedRoot || document.body;"
    try check(body.contains(marker), "Production SVG capture marker changed")
    let joined = body.replacingOccurrences(of: marker, with: "\n\(svg)\n\(backdrop)\n\(compact)\n\(marker)")
    let capture = unescape(snapshot).replacingOccurrences(of: "{target}", with: rootStatement)
        .replacingOccurrences(of: "{body}", with: joined)
    // Substitute placeholders before adding raw JS, which also contains braces.
    try check(wrapper.hasPrefix("{}"), "Production font wrapper changed")
    return fontJS + unescape(String(wrapper.dropFirst(2)))
        .replacingOccurrences(of: "{max_snapshot_bytes}", with: "50331648")
        .replacingOccurrences(of: "{snapshot_script}", with: capture)
        .replacingOccurrences(of: "{allow_refetch}", with: allowRefetch ? "true" : "false")
        .replacingOccurrences(of: "{whole_document}", with: picked ? "false" : "true")
}

@MainActor
private final class Harness: NSObject, WKNavigationDelegate {
    let world = WKContentWorld.world(name: "OpenPencil Browser Capture")
    let view: WKWebView
    let window: NSWindow
    var navigation: CheckedContinuation<Void, Error>?
    var allowRefetch = false

    override init() {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let bounds = NSRect(x: 0, y: 0, width: 660, height: 940)
        view = WKWebView(frame: bounds, configuration: config)
        window = NSWindow(contentRect: bounds, styleMask: .borderless, backing: .buffered, defer: false)
        super.init()
        window.contentView = view
        view.navigationDelegate = self
    }

    func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) {
        self.navigation?.resume()
        self.navigation = nil
    }

    func webView(_ view: WKWebView, decidePolicyFor response: WKNavigationResponse,
                 decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void) {
        if response.isForMainFrame, let http = response.response as? HTTPURLResponse {
            // Mirrors the one-bit guarded response hook. Production Rust
            // tests also assert which CSP directives deny capture re-reads.
            let csp = http.value(forHTTPHeaderField: "Content-Security-Policy") ?? ""
            allowRefetch = !csp.split(whereSeparator: { $0 == ";" || $0 == "," }).contains {
                let directive = $0.split(whereSeparator: \.isWhitespace).first?.lowercased()
                return directive == "connect-src" || directive == "default-src"
            }
        }
        decisionHandler(.allow)
    }

    func failed(_ error: Error) {
        navigation?.resume(throwing: error)
        navigation = nil
    }

    func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        failed(error)
    }

    func webView(_ view: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        failed(error)
    }

    func load(_ address: URL) async throws {
        allowRefetch = false
        try await withCheckedThrowingContinuation { continuation in
            navigation = continuation
            view.load(URLRequest(url: address))
        }
        _ = try await call("""
            void document.body.offsetWidth;
            await document.fonts.ready;
            return true;
            """)
    }

    func call(_ script: String) async throws -> Any? {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Any?, Error>) in
            view.callAsyncJavaScript(script, arguments: [:], in: nil, in: world) {
                done.resume(with: $0.map(Optional.some))
            }
        }
    }

    func capture(picked: Bool, to path: URL) async throws {
        let value = try await call(script(picked: picked, allowRefetch: allowRefetch))
        guard let wire = value as? String, wire.contains("\n") else {
            throw CheckFailure(text: "Capture did not return its two-part wire payload")
        }
        try wire.write(to: path, atomically: true, encoding: .utf8)
        let snapshot = wire.split(separator: "\n", maxSplits: 1)[1]
        guard var payload = try JSONSerialization.jsonObject(with: Data(snapshot.utf8)) as? [String:Any],
              let node = payload["root"] as? [String:Any] else {
            throw CheckFailure(text: "Capture has no root")
        }
        payload["root"] = try await captureCrops(node, into: path.deletingLastPathComponent())
        let json = try JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys])
        try json.write(to: path.deletingPathExtension().appendingPathExtension("snapshot.json"))
    }

    // Exercise the same same-document WKPDFConfiguration path as the
    // native Rust crop callback. No compositing from browser.png.
    func captureCrops(_ source: [String:Any], into output: URL) async throws -> [String:Any] {
        var node = source
        if node["svgCapture"] as? String == "raster" {
            guard let rect = node["rect"] as? [String:Double],
                  let x = rect["x"], let y = rect["y"], let w = rect["w"], let h = rect["h"] else {
                throw CheckFailure(text: "Invalid SVG crop rect")
            }
            let box = CGRect(x: floor(x), y: floor(y),
                             width: ceil(x+w)-floor(x), height: ceil(y+h)-floor(y))
            let config = WKPDFConfiguration()
            config.rect = box
            let bytes = try await view.pdf(configuration: config)
            let png = try pdfToPng(bytes, area: box)
            try png.write(to: output.appendingPathComponent("crop-\(Int(x))-\(Int(y)).png"))
            node["src"] = "data:image/png;base64," + png.base64EncodedString()
            node["svgCapture"] = "rasterized"
            node["rect"] = ["x": box.minX, "y": box.minY, "w": box.width, "h": box.height]
        }
        if let children = node["children"] as? [[String:Any]] {
            var result = [[String:Any]]()
            for child in children { result.append(try await captureCrops(child, into: output)) }
            node["children"] = result
        }
        return node
    }

    func pdfToPng(_ bytes: Data, area: CGRect) throws -> Data {
        guard let pdf = NSPDFImageRep(data: bytes), pdf.pageCount == 1,
              pdf.bounds.size == area.size,
              let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil,
                  pixelsWide: Int(area.width), pixelsHigh: Int(area.height),
                  bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                  colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let graphics = NSGraphicsContext(bitmapImageRep: bitmap) else {
            throw CheckFailure(text: "Invalid WebKit PDF crop: \(area)")
        }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = graphics
        let painted = pdf.draw(in: CGRect(origin: .zero, size: area.size))
        NSGraphicsContext.restoreGraphicsState()
        guard painted, let png = bitmap.representation(using: .png, properties: [:]) else {
            throw CheckFailure(text: "Unable to paint WebKit PDF")
        }
        return png
    }

    // Exercise the actual picker's hit normalization in a loaded page. The
    // app gates pointer listeners on trusted user events, so invoke only its
    // internal hit handler in this noninteractive WebKit harness.
    func capturePickedSvg(_ id: String, x: Int, y: Int, to output: URL) async throws {
        let picker = try source("\(host)/macos/element_picker.js")
        let end = "return await firstPick;"
        try check(picker.contains(end), "Production picker completion changed")
        let resolve = """
            const artwork = document.getElementById("\(id)");
            const rect = artwork.getBoundingClientRect();
            const x = rect.left + \(x), y = rect.top + \(y);
            const leaf = document.elementFromPoint(x, y);
            const chosen = hit(x, y);
            if (chosen !== artwork || leaf === artwork) return false;
            select(chosen);
            pick.hideForCapture(19);
            return true;
            """
        let success = try await call("const generation = 70, stylesheet = '';\n"
            + picker.replacingOccurrences(of: end, with: resolve))
        try check(success as? Bool == true, "A hit inside SVG must select its viewport: \(id)")
        try await capture(picked: true, to: output.appendingPathComponent("picked-\(id).wire"))
        _ = try await call("globalThis.__openPencilPick.cancel(); return true;")
    }

    func verify(_ output: URL) async throws {
        let metrics = try await view.evaluateJavaScript("""
            (() => {
                const shape = (id, pick) => {
                    const element = document.querySelector(id);
                    const b = element.getBoundingClientRect().toJSON();
                    const style = getComputedStyle(pick ? element.querySelector(pick) : element);
                    return { box:b, fill:style.fill, stroke:style.stroke, source:element.currentSrc || null };
                };
                return JSON.stringify({
                    flat:shape('#flatArt','rect'), stroke:shape('#strokeArt','path'),
                    gradient:shape('#gradientArt','rect[fill]'), symbol:shape('#symbolArt','use'),
                    mask:shape('#maskArt','g'), external:shape('#externalArt'),
                    animated:shape('#animatedArt','circle'), cssfill:shape('#cssArt','path'),
                    localref:shape('#localrefArt','use'), clip:shape('#clipArt','rect'),
                    alpha:shape('#alphaArt','rect'), styledref:shape('#styledrefArt','use'),
                    sprite:shape('#spriteArt','use'),
                    runningAnimation:!!document.querySelector('#animatedArt animate'),
                    liveText:document.querySelector('#state').textContent,
                });
            })()
            """, in: nil, contentWorld: world) as! String
        try metrics.write(to: output.appendingPathComponent("webkit.json"), atomically: true, encoding: .utf8)
        _ = try await view.evaluateJavaScript("globalThis.__openPencilPick = {element: document.querySelector('#stroke')}",
                                             in: nil, contentWorld: world)
        try await capture(picked: true, to: output.appendingPathComponent("picked.wire"))
        try await capture(picked: false, to: output.appendingPathComponent("full.wire"))
        _ = try await call("delete globalThis.__openPencilPick; return true;")
        try await capturePickedSvg("strokeArt", x: 39, y: 20, to: output)
        try await capturePickedSvg("maskArt", x: 18, y: 41, to: output)
        let config = WKSnapshotConfiguration()
        config.snapshotWidth = 660
        do {
            let shot: NSImage = try await withCheckedThrowingContinuation { done in
                view.takeSnapshot(with: config) { resultImage, error in
                    if let resultImage { done.resume(returning: resultImage) }
                    else { done.resume(throwing: error ?? CheckFailure(text:"Missing WebKit image")) }
                }
            }
            if let tiff = shot.tiffRepresentation, let bitmap = NSBitmapImageRep(data: tiff),
               let png = bitmap.representation(using: .png, properties: [:]) {
                try png.write(to: output.appendingPathComponent("browser.png"))
            }
        } catch { print("WebKit snapshot optional: \(error)") }

    }
}

let address = URL(string: CommandLine.arguments[1])!
let output = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
Task { @MainActor in
    do {
        let harness = Harness()
        try await harness.load(address)
        try await harness.verify(output)
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("\(error)\n".utf8))
        exit(1)
    }
}
RunLoop.main.run()
