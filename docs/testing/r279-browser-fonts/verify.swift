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
private let repo = docs.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
private let host = "crates/op-host-desktop/src/browser_presentation"

private func source(_ relative: String) throws -> String {
    try String(contentsOf: repo.appendingPathComponent(relative), encoding: .utf8)
}

// Run the exact production adapter and the same Swift-facing WebKit API as
// capture.rs. This keeps the no-build check useful if either Rust template changes.
private func script(picked: Bool, allowRefetch: Bool) throws -> String {
    let adapter = try source("\(host)/capture_source.rs")
    let fontRust = try source("\(host)/macos/font_capture.rs")
    let fontJS = try source("\(host)/macos/font_capture.js")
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
    let capture = unescape(snapshot).replacingOccurrences(of: "{target}", with: rootStatement)
        .replacingOccurrences(of: "{body}", with: body)
    // Substitute placeholders before adding raw JS, which also contains braces.
    try check(wrapper.hasPrefix("{}"), "Production font wrapper changed")
    return fontJS + unescape(String(wrapper.dropFirst(2)))
        .replacingOccurrences(of: "{max_snapshot_bytes}", with: "50331648")
        .replacingOccurrences(of: "{snapshot_script}", with: capture)
        .replacingOccurrences(of: "{allow_refetch}", with: allowRefetch ? "true" : "false")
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
        let bounds = NSRect(x: 0, y: 0, width: 660, height: 620)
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
    }

    func verify(_ output: URL, address: URL) async throws {
        let metrics = try await view.evaluateJavaScript("""
            (() => {
                const rule = element => getComputedStyle(element);
                const width = selector => {
                    const range = document.createRange();
                    range.selectNodeContents(document.querySelector(selector));
                    return range.getBoundingClientRect().width;
                };
                return JSON.stringify({
                    regularWidth: width("#regular"),
                    boldWidth: width("#rich strong"),
                    opaque: [...document.fonts].some(f => f.family.includes("R279 Opaque") && f.status === "loaded"),
                    woff2: [...document.fonts].some(f => f.family.includes("R279 WOFF2") && f.status === "loaded"),
                    resourceTypes: performance.getEntriesByType("resource").map(e => [new URL(e.name).pathname, e.initiatorType]),
                });
            })()
            """, in: nil, contentWorld: world) as! String
        try metrics.write(to: output.appendingPathComponent("webkit.json"), atomically: true, encoding: .utf8)
        _ = try await view.evaluateJavaScript("globalThis.__openPencilPick = {element: document.querySelector('#picked')}",
                                             in: nil, contentWorld: world)
        try await capture(picked: true, to: output.appendingPathComponent("picked.wire"))
        try await capture(picked: false, to: output.appendingPathComponent("full.wire"))
        _ = try await view.evaluateJavaScript("globalThis.__openPencilPick.element.remove()",
                                             in: nil, contentWorld: world)
        let missing = try await call(script(picked: true, allowRefetch: allowRefetch))
        try check(missing == nil || missing is NSNull, "Disconnected pick fell back to the full page")
        try await load(URL(string: address.absoluteString + "?csp")!)
        try await capture(picked: false, to: output.appendingPathComponent("csp.wire"))
    }
}

let address = URL(string: CommandLine.arguments[1])!
let output = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
Task { @MainActor in
    do {
        let harness = Harness()
        try await harness.load(address)
        try await harness.verify(output, address: address)
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("\(error)\n".utf8))
        exit(1)
    }
}
RunLoop.main.run()
