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

private let repo = URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true)
private let host = "crates/op-host-desktop/src/browser_presentation"

private func source(_ relative: String) throws -> String {
    try String(contentsOf: repo.appendingPathComponent(relative), encoding: .utf8)
}

// Run the exact production adapter and the same Swift-facing WebKit API as
// capture.rs. This keeps the no-build check useful if either Rust template changes.
private func script(picked: Bool, allowRefetch: Bool, sweep: Bool = true) throws -> String {
    let adapter = try source("\(host)/capture_source.rs")
    let fontRust = try source("\(host)/macos/font_capture.rs")
    let fontJS = try source("\(host)/macos/capture_page_sweep.js")
        + source("\(host)/macos/sweep_mount_observer.js")
        + source("\(host)/macos/font_capture.js") + source("\(host)/macos/svg_source_read.js")
        + source("\(host)/macos/svg_sprite_capture.js") + source("\(host)/macos/svg_asset_capture.js")
        + source("\(host)/macos/capture_media_resolve.js")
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
    let renderedGeometry = try source("\(host)/capture_rendered_geometry.js")
    let mounts = try source("\(host)/capture_mounts.js")
    let reveals = try source("\(host)/capture_reveals.js")
    let media = try source("\(host)/capture_media.js")
    let marker = "  var target = requestedRoot || document.body;"
    try check(body.contains(marker), "Production SVG capture marker changed")
    let joined = body.replacingOccurrences(of: marker, with: """
    \(renderedGeometry)
    \(reveals)
    \(svg)
    \(media)
    \(backdrop)
    \(compact)
    \(mounts)
    if (!await prepareBrowserSnapshot(requestedRoot, recordBrowserMount, observeBrowserReveals)) return null;
    prepareBrowserBackdrops(requestedRoot || document.body);
    \(marker)
    """)
    let capture = unescape(snapshot).replacingOccurrences(of: "{target}", with: rootStatement)
        .replacingOccurrences(of: "{body}", with: joined)
    // Substitute placeholders before adding raw JS, which also contains braces.
    try check(wrapper.hasPrefix("{}"), "Production font wrapper changed")
    return fontJS + unescape(String(wrapper.dropFirst(2)))
        .replacingOccurrences(of: "{max_snapshot_bytes}", with: "50331648")
        .replacingOccurrences(of: "{snapshot_script}", with: capture)
        .replacingOccurrences(of: "{allow_refetch}", with: allowRefetch ? "true" : "false")
        .replacingOccurrences(of: "{whole_document}", with: sweep && !picked ? "true" : "false")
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
        let height = Double(ProcessInfo.processInfo.environment["OP_BROWSER_WITNESS_HEIGHT"] ?? "") ?? 848
        let width = Double(ProcessInfo.processInfo.environment["OP_BROWSER_WITNESS_WIDTH"] ?? "") ?? 480
        let bounds = NSRect(x: 0, y: 0, width: width, height: height)
        view = WKWebView(frame: bounds, configuration: config)
        view.pageZoom = Double(ProcessInfo.processInfo.environment["OP_BROWSER_WITNESS_ZOOM"] ?? "") ?? 1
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

    func readSnapshot(picked: Bool, sweep: Bool) async throws -> [String:Any] {
        let value = try await call(script(picked: picked, allowRefetch: allowRefetch, sweep: sweep))
        guard let wire = value as? String, let payload = wire.split(separator: "\n", maxSplits: 1).dropFirst().first,
              let snapshot = try JSONSerialization.jsonObject(with: Data(payload.utf8)) as? [String:Any] else {
            throw CheckFailure(text: "Missing browser snapshot")
        }
        return snapshot
    }

    func verifySweep(_ output: URL, endless: Bool) async throws {
        let stateScript = """
            return JSON.stringify({x:scrollX,y:scrollY,
                html:document.documentElement.getAttribute("style"),body:document.body.getAttribute("style")});
            """
        _ = try await call("""
            window.scrollTo({left:0,top:142,behavior:"instant"});
            await new Promise(resolve => setTimeout(resolve, 100));
            return null;
            """)
        let original = try await call(stateScript) as! String
        let bounds = try JSONSerialization.jsonObject(with: Data(original.utf8)) as! [String:Any]
        try check((bounds["y"] as? Double ?? 0) > 0, "The witness must begin at a nonzero scroll")
        func nodes(_ object: [String:Any]) -> [[String:Any]] {
            [object] + (object["children"] as? [[String:Any]] ?? []).flatMap(nodes)
        }
        func tree(_ snapshot: [String:Any]) -> [[String:Any]] {
            nodes(snapshot["root"] as? [String:Any] ?? [:])
        }
        func strings(_ snapshot: [String:Any]) -> [String] {
            tree(snapshot).compactMap { $0["text"] as? String }
        }
        func height(_ snapshot: [String:Any]) -> Double {
            let root = snapshot["root"] as? [String:Any] ?? [:]
            let rect = root["rect"] as? [String:Double] ?? [:]
            return rect["h"] ?? -1
        }

        let before = try await readSnapshot(picked: false, sweep: false)
        let sourceHeight = height(before)
        try check(sourceHeight > 1000, "Expected a multi-viewport page")
        if !endless {
            _ = try await call("""
                globalThis.__openPencilPick = {element: document.getElementById("picked")};
                return null;
                """)
            let selected = try await readSnapshot(picked: true, sweep: true)
            try check(height(selected) < 230 && strings(selected).contains("Selected summary only"),
                      "Element import must not become a page sweep")
            let stillUnvisited = try await readSnapshot(picked: false, sweep: false)
            try check(!strings(stillUnvisited).contains(where: { $0.hasPrefix("Loaded offscreen") }),
                      "Off-screen sections must not exist before a whole-page sweep")
        }

        // Run through the same snapshot, crop, and combined native wire path
        // as the real-page replay, not a fixture-specific extraction.
        try await capture(picked: false, to: output.appendingPathComponent("initial.wire"))
        let after = try JSONSerialization.jsonObject(
            with: Data(contentsOf: output.appendingPathComponent("initial.snapshot.json"))
        ) as! [String:Any]
        let restored = try await call(stateScript) as! String
        try check(restored == original, "The guest must retain its original scroll and styles")
        var report: [String:Any] = [
            "sourceHeight":sourceHeight, "importHeight":height(after),
            "scrollAndInlineStylesRestored":true, "endlessFeed":endless
        ]
        if endless {
            let liveHeight = try await call("return document.scrollingElement.scrollHeight;") as! Double
            try check(liveHeight > sourceHeight * 2, "The witness must actually grow beyond the sweep")
            try check(after["truncated"] as? Bool == true && height(after) == sourceHeight,
                      "An endless feed must be clipped and reported as partial")
            try check(strings(after).contains("Original authored end") &&
                      !strings(after).contains(where: { $0.hasPrefix("Unbounded feed batch") }),
                      "The retained document must not include appended content below its bound")
            let again = try await readSnapshot(picked: false, sweep: true)
            try check(height(again) == sourceHeight, "Repeated import must keep the same baseline")
            let restoredAgain = try await call(stateScript) as! String
            try check(restoredAgain == original, "Repeat capture must also restore the guest")
            report["actualGrowingPageHeight"] = liveHeight
            report["repeatedImportHeight"] = height(again)
        } else {
            let restoredText = strings(after)
            let expected = ["Alpha", "Bravo", "Charlie"].map { "Loaded offscreen " + $0 }
            try check(expected.allSatisfy(restoredText.contains) && restoredText.contains("Full page footer retained"),
                      "All delayed sections and the footer must be editable")
            let vectors = tree(after).filter { $0["svgCapture"] as? String == "vector" }
            try check(vectors.count == 3, "All three lazy SVG images must become editable vectors")
            try check(after["truncated"] == nil, "The finite witness must be complete")
            report["offscreenSections"] = expected.count
            report["offscreenVectors"] = vectors.count
            report["selectedScopeIndependent"] = true
        }
        let data = try JSONSerialization.data(withJSONObject:report, options:[.prettyPrinted,.sortedKeys])
        try data.write(to: output.appendingPathComponent("sweep-receipt.json"))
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
        let backed = try await captureBackdrop(node, into: path.deletingLastPathComponent())
        payload["root"] = try await captureCrops(backed, into: path.deletingLastPathComponent())
        let json = try JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys])
        try json.write(to: path.deletingPathExtension().appendingPathExtension("snapshot.json"))
        if path.lastPathComponent == "initial.wire" {
            let manifest = wire.split(separator: "\n", maxSplits: 1)[0]
            let hostWire = manifest + "\n" + String(decoding: json, as: UTF8.self)
            try hostWire.write(to: path.deletingLastPathComponent().appendingPathComponent("host.wire"),
                               atomically:true, encoding:.utf8)
        }
    }

    func captureBackdrop(_ source: [String:Any], into output: URL) async throws -> [String:Any] {
        var node = source
        if let slot = node.removeValue(forKey: "backdropCapture") as? Int {
            let png = try await captureBackdropTiles(slot, output: output)
            try png.write(to: output.appendingPathComponent("active-backdrop.png"))
            let styles = (node["styles"] as? [String:Any] ?? [:]).filter { ["position", "z-index", "display"].contains($0.key) }
            return ["kind":"image", "tag":"Web backdrop (snapshot)", "rect":node["rect"]!,
                    "styles":styles, "src":"data:image/png;base64,"+png.base64EncodedString()]
        }
        if let children = node["children"] as? [[String:Any]] {
            var result = [[String:Any]]()
            for child in children { result.append(try await captureBackdrop(child, into: output)) }
            node["children"] = result
        }
        return node
    }

    func captureBackdropTiles(_ slot: Int, output: URL) async throws -> Data {
        let getState = "return JSON.stringify([scrollX,scrollY,document.documentElement.getAttribute('style'),document.body.getAttribute('style')]);"
        let original = try await call(getState) as? String
        let armed = try await call("return globalThis.__openPencilBackdrop.prepare(\(slot));") as? String
        guard let armed, let grid = try JSONSerialization.jsonObject(with: Data(armed.utf8)) as? [Int],
              grid.count == 4, grid.allSatisfy({ $0 > 0 }) else {
            throw CheckFailure(text: "Invalid live backdrop lease")
        }
        let (width, height, stepX, stepY) = (grid[0], grid[1], grid[2], grid[3])
        let columns = (width + stepX - 1) / stepX
        let count = columns * ((height + stepY - 1) / stepY)
        try armed.write(to: output.appendingPathComponent("backdrop-\(slot).plan.json"), atomically: true, encoding:.utf8)
        let release = "return globalThis.__openPencilBackdrop.release(\(slot));"
        var tiles = [(NSImage, CGRect)]()
        do {
            for index in 0..<count {
                let wire = try await call("return await globalThis.__openPencilBackdrop.tile(\(slot),\(index));") as? String
                guard let wire, let box = try JSONSerialization.jsonObject(with: Data(wire.utf8)) as? [Double],
                      box.count == 4 else { throw CheckFailure(text: "No visible tile \(index)") }
                let zoom = view.pageZoom
                let config = WKSnapshotConfiguration()
                config.rect = CGRect(x: max(box[0] * zoom, 0).rounded(.down), y: max(box[1] * zoom, 0).rounded(.down),
                                     width: (box[2] * zoom).rounded(.up), height: (box[3] * zoom).rounded(.up))
                config.snapshotWidth = NSNumber(value: config.rect.width)
                let image: NSImage = try await withCheckedThrowingContinuation { done in
                    view.takeSnapshot(with: config) { result, error in
                        if let result, error == nil { done.resume(returning: result) }
                        else { done.resume(throwing: error ?? CheckFailure(text:"No composited backdrop")) }
                    }
                }
                let x = (index % columns) * stepX, y = (index / columns) * stepY
                let w = min(stepX, width - x), h = min(stepY, height - y)
                try check(Double(w) == box[2] && Double(h) == box[3], "Tile geometry changed during capture")
                let png = try imagePng(image)
                try png.write(to: output.appendingPathComponent("backdrop-\(slot)-\(index).png"))
                tiles.append((image, CGRect(x:x, y:height-y-h, width:w, height:h)))
            }
        } catch {
            _ = try? await call(release)
            throw error
        }
        let restored = try await call(release) as? String
        let after = try await call(getState) as? String
        try check(restored == "restored" && after == original, "Backdrop capture must restore scroll and inline styles")
        if count == 1 { return try imagePng(tiles[0].0) }
        guard let bitmap = NSBitmapImageRep(bitmapDataPlanes:nil, pixelsWide:width, pixelsHigh:height,
                                           bitsPerSample:8, samplesPerPixel:4, hasAlpha:true, isPlanar:false,
                                           colorSpaceName:.deviceRGB, bytesPerRow:0, bitsPerPixel:0),
              let graphics = NSGraphicsContext(bitmapImageRep:bitmap) else {
            throw CheckFailure(text: "No tile composition surface")
        }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = graphics
        for (image, rect) in tiles { image.draw(in:rect, from:.zero, operation:.copy, fraction:1) }
        NSGraphicsContext.restoreGraphicsState()
        guard let result = bitmap.representation(using:.png, properties:[:]) else {
            throw CheckFailure(text: "No composed backdrop image")
        }
        return result
    }

    func imagePng(_ image: NSImage) throws -> Data {
        guard let tiff = image.tiffRepresentation, let bitmap = NSBitmapImageRep(data:tiff),
              let png = bitmap.representation(using:.png, properties:[:]) else {
            throw CheckFailure(text: "No composited backdrop pixels")
        }
        return png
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

    func metrics(_ output: URL, name: String) async throws {
        let value = try await call("""
            const rect = node => { const b=node.getBoundingClientRect(); return {x:b.x,y:b.y+scrollY,w:b.width,h:b.height}; };
            const style = node => {const s=getComputedStyle(node); return {opacity:s.opacity,display:s.display,visibility:s.visibility,background:s.backgroundImage,blend:s.mixBlendMode,transform:s.transform, contentVisibility:s.contentVisibility, position:s.position, lineHeight:s.lineHeight};};
            const nodeFacts = n => ({tag:n.tagName, id:n.id, classes:String(n.className).slice(0,120), box:rect(n), style:style(n)});
            const ancestry = n => {const items=[]; for(let e=n;e&&items.length<8;e=e.parentElement) items.push(nodeFacts(e)); return items;};
            const logos = [...document.images].filter(n=>n.currentSrc).slice(0,40).map(n=>({src:new URL(n.currentSrc,document.baseURI).origin+new URL(n.currentSrc,document.baseURI).pathname, ...nodeFacts(n)}));
            const caps = [...document.querySelectorAll('h1,h2,h3,footer')].slice(0,28).map(n=>({text:n.textContent.slice(0,75), ancestry:ancestry(n)}));
            const canvases = [...document.querySelectorAll('canvas, video')].map(n=>({ancestry:ancestry(n), emptyPixels:n.tagName==='CANVAS' ? (function(){try{return n.toDataURL().length;}catch(_){return null}})() : null}));
            const lead = [...document.querySelectorAll('p')].find(n=>n.textContent.includes('聚焦分布式系统'));
            const lines = lead ? Array.from((() => {const r=document.createRange(); r.selectNodeContents(lead);return r.getClientRects();})(), r => r.toJSON()) : [];
            const effects = [...document.querySelectorAll('button, [role=button]')].flatMap(el => {
                const s=getComputedStyle(el), filter=s.backdropFilter || s.getPropertyValue('-webkit-backdrop-filter');
                return filter && filter!=='none' ? [{label:el.getAttribute('aria-label'), box:rect(el), filter}] : [];
            });
            return JSON.stringify({title:document.title, width:innerWidth,height:innerHeight, body:rect(document.body), scrollHeight:document.scrollingElement.scrollHeight, scrollY, caps, canvases, logos, effects, lead:lead?nodeFacts(lead):null, lines});
            """) as! String
        try value.write(to: output.appendingPathComponent(name+".metrics.json"), atomically: true, encoding: .utf8)
    }

    func verify(_ output: URL) async throws {
        _ = try await call("await new Promise(resolve => setTimeout(resolve, 1300)); return true;")
        if let value = ProcessInfo.processInfo.environment["OP_BROWSER_WITNESS_SCROLL"], let top = Int(value), top >= 0 {
            _ = try await call("window.scrollTo({top:\(top),behavior:'instant'});await new Promise(r=>setTimeout(r,160));return true;")
        }
        let transient = CommandLine.arguments.contains("--transient")
        let mountState = """
            return JSON.stringify({ x: scrollX, y: scrollY,
              htmlStyle: document.documentElement.getAttribute('style'),
              bodyStyle: document.body.getAttribute('style'),
              slots: [...document.querySelectorAll('#mount,#unstable')].map(e=>e.childElementCount),
              stats: JSON.parse(document.body.dataset.witness || '{}'), hidden: document.hidden });
            """
        let beforeMount = transient ? try await call(mountState) as? String : nil
        try await metrics(output, name: "initial")
        try await capture(picked:false, to:output.appendingPathComponent("initial.wire"))
        if CommandLine.arguments.contains("--tree") {
            _ = try await call("""
                globalThis.__openPencilPick = { element: document.getElementById("fixture-pick") };
                return true;
                """)
            try await capture(picked:true, to:output.appendingPathComponent("picked.wire"))
        }
        if transient, let beforeMount, let afterMount = try await call(mountState) as? String {
            let receipt = "[\(beforeMount),\(afterMount)]"
            try receipt.write(to: output.appendingPathComponent("mount-state.json"), atomically: true, encoding: .utf8)
        }
        let config = WKSnapshotConfiguration()
        config.snapshotWidth = NSNumber(value: Double(view.bounds.width))
        let shot: NSImage = try await withCheckedThrowingContinuation { done in
            view.takeSnapshot(with: config) { resultImage, error in
                if let resultImage { done.resume(returning: resultImage) }
                else { done.resume(throwing: error ?? CheckFailure(text:"Missing WebKit image")) }
            }
        }
        if let tiff=shot.tiffRepresentation, let bitmap=NSBitmapImageRep(data:tiff),
           let png=bitmap.representation(using:.png,properties:[:]) {
            try png.write(to: output.appendingPathComponent("browser.png"))
        }
        if CommandLine.arguments.contains("--single") { return }
        _ = try await call("""
            const height=document.scrollingElement.scrollHeight;
            for (let y=0;y<height;y+=Math.floor(innerHeight*0.78)) {
                window.scrollTo({top:y, behavior:'instant'});
                await new Promise(resolve=>setTimeout(resolve,210));
            }
            window.scrollTo({top:0,behavior:'instant'});
            await new Promise(resolve=>setTimeout(resolve,500));
            return true;
            """)
        try await metrics(output, name:"after-scroll")
        try await capture(picked:false, to:output.appendingPathComponent("after-scroll.wire"))
    }

}

let address = URL(string: CommandLine.arguments[1])!
let output = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
Task { @MainActor in
    do {
        let harness = Harness()
        try await harness.load(address)
        if CommandLine.arguments.contains("--sweep") {
            try await harness.verifySweep(output, endless: CommandLine.arguments.contains("--feed"))
        } else {
            try await harness.verify(output)
        }
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("\(error)\n".utf8))
        exit(1)
    }
}
RunLoop.main.run()
