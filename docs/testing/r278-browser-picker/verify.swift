#!/usr/bin/env swift

import AppKit
import WebKit

private struct CheckError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

private struct PickContext: Decodable {
    struct Element: Decodable, Equatable {
        let selectors: [String]
        let tag: String
        let label: String
    }
    let revision: Int
    let ended: Bool
    let element: Element?
}

private func check(_ condition: Bool, _ message: String) throws {
    if !condition { throw CheckError(message: message) }
}

private let marker = "[data-op-element-inspector]"
private let docs = URL(fileURLWithPath: #filePath).standardizedFileURL.deletingLastPathComponent()
private let repo = docs.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
private let hostSources = "crates/op-host-desktop/src/browser_presentation"

private func source(_ path: String, under root: URL = repo) throws -> String {
    try String(contentsOf: root.appendingPathComponent(path), encoding: .utf8)
}

// Exercise the unmodified editable capture wrapper rather than substituting a DOM serializer.
private func editableScript() throws -> String {
    let adapter = try source("\(hostSources)/capture_source.rs")
    let extractor = try source("crates/op-html/assets/snapshot-extractor.js")
    guard let template = adapter.components(separatedBy: "r#\"").dropFirst().first?
        .components(separatedBy: "\"#").first,
          let root = adapter.components(separatedBy: "const PICKED_ROOT: &str = \"").dropFirst().first?
        .components(separatedBy: "\"").first,
          let body = extractor.components(separatedBy: "(function (options) {").dropFirst().first?
        .components(separatedBy: "  var output = JSON.stringify(snapshot").first else {
        throw CheckError(message: "Production editable capture wrapper changed")
    }
    return template.replacingOccurrences(of: "{{", with: "{").replacingOccurrences(of: "}}", with: "}")
        .replacingOccurrences(of: "{target}", with: "const root = \(root); if (!root?.isConnected) return null;")
        .replacingOccurrences(of: "{body}", with: body)
}

@MainActor
private final class Harness: NSObject, WKNavigationDelegate {
    let view: WKWebView
    let window: NSWindow
    let world = WKContentWorld.world(name: "OpenPencil Browser Capture")
    let picker: String
    let stylesheet: String
    let fixture: String
    let evidence: URL?
    var navigation: CheckedContinuation<Void, Error>?
    var picks: [String: Result<Any, Error>] = [:]

    init(evidence: URL?) throws {
        picker = try source("\(hostSources)/macos/element_picker.js")
        stylesheet = try source("\(hostSources)/macos/element_inspector.css")
        fixture = try source("fixture.html", under: docs)
        self.evidence = evidence
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let frame = NSRect(x: 0, y: 0, width: 480, height: 618)
        view = WKWebView(frame: frame, configuration: config)
        window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
        super.init()
        window.contentView = view
        window.makeFirstResponder(view)
        view.navigationDelegate = self
        if let evidence {
            try FileManager.default.createDirectory(at: evidence, withIntermediateDirectories: true)
        }
    }

    func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) {
        self.navigation?.resume()
        self.navigation = nil
    }

    func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        self.navigation?.resume(throwing: error)
        self.navigation = nil
    }

    func load() async throws {
        try await withCheckedThrowingContinuation { continuation in
            navigation = continuation
            view.loadHTMLString(fixture, baseURL: nil)
        }
        // Save the closed root for test reads, from inside the production content world only.
        _ = try await eval("""
            (() => {
              const attach = Element.prototype.attachShadow;
              Element.prototype.attachShadow = function (init) {
                const root = attach.call(this, init);
                if (this.matches('\(marker)')) globalThis.fixtureRoot = root;
                return root;
              };
              // WebKit suspends RAF in a never-shown window. Run the same
              // production frame callbacks on timers without ordering it in.
              if (document.hidden) {
                window.requestAnimationFrame = callback => setTimeout(callback, 16);
                window.cancelAnimationFrame = id => clearTimeout(id);
              }
            })()
            """)
    }

    func eval(_ script: String, inPage: Bool = false) async throws -> Any? {
        do {
            return try await view.evaluateJavaScript(script, in: nil, contentWorld: inPage ? .page : world)
        } catch {
            let detail = (error as NSError).userInfo["WKJavaScriptExceptionMessage"] as? String ?? error.localizedDescription
            throw CheckError(message: "\(detail) while evaluating \(script.prefix(140))")
        }
    }

    func json<T: Decodable>(_ script: String, as type: T.Type) async throws -> T {
        guard let result = try await eval(script) as? String else { throw CheckError(message: "Expected JSON: \(script)") }
        return try JSONDecoder().decode(type, from: Data(result.utf8))
    }

    func until(_ script: String, _ message: String) async throws {
        for _ in 0..<120 {
            if try await eval(script) as? Bool == true { return }
            try await Task.sleep(nanoseconds: 25_000_000)
        }
        throw CheckError(message: message)
    }

    func start(_ generation: String) {
        view.callAsyncJavaScript(picker, arguments: ["generation": generation, "stylesheet": stylesheet],
                                 in: nil, in: world) { self.picks[generation] = $0 }
    }

    func outcome(_ generation: String) async throws -> String? {
        for _ in 0..<120 {
            if let result = picks[generation] { return try result.get() as? String }
            try await Task.sleep(nanoseconds: 25_000_000)
        }
        throw CheckError(message: "Picker generation \(generation) did not settle")
    }

    // Deliver only to the new, never-shown test window. The DOM gets trusted WebKit events.
    func mouse(_ type: NSEvent.EventType, _ point: CGPoint) {
        let location = NSPoint(x: point.x, y: view.frame.height - point.y)
        let event = NSEvent.mouseEvent(with: type, location: location, modifierFlags: [],
                                       timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                       context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        let target = view.hitTest(location) ?? view
        switch type {
        case .leftMouseDown: target.mouseDown(with: event)
        case .leftMouseDragged: target.mouseDragged(with: event)
        case .leftMouseUp: target.mouseUp(with: event)
        default: preconditionFailure("Unsupported fixture event")
        }
    }

    func click(_ point: CGPoint) {
        mouse(.leftMouseDown, point)
        mouse(.leftMouseUp, point)
    }

    func escape() {
        let key = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                                   timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                   context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}",
                                   isARepeat: false, keyCode: 53)!
        view.keyDown(with: key)
    }

    func crumb(_ label: String) async throws -> CGPoint {
        let center = try await json("""
            (() => {
              const button = [...fixtureRoot.querySelectorAll('.crumb')].find(node => node.textContent === '\(label)');
              const rect = button.getBoundingClientRect();
              return JSON.stringify([rect.x + rect.width / 2, rect.y + rect.height / 2]);
            })()
            """, as: [Double].self)
        return CGPoint(x: center[0], y: center[1])
    }

    func pdf(_ crop: CGRect) async throws -> NSBitmapImageRep {
        let config = WKPDFConfiguration()
        config.rect = crop
        let data = try await view.pdf(configuration: config)
        guard let pdf = NSPDFImageRep(data: data), let bitmap = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: Int(crop.width), pixelsHigh: Int(crop.height), bitsPerSample: 8,
            samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
            bytesPerRow: 0, bitsPerPixel: 0), let context = NSGraphicsContext(bitmapImageRep: bitmap) else {
            throw CheckError(message: "Could not render WebKit PDF")
        }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = context
        let drew = pdf.draw(in: CGRect(origin: .zero, size: crop.size))
        NSGraphicsContext.restoreGraphicsState()
        try check(drew, "WebKit PDF did not draw")
        return bitmap
    }

    func save(_ bitmap: NSBitmapImageRep, _ name: String) throws {
        if let evidence, let data = bitmap.representation(using: .png, properties: [:]) {
            try data.write(to: evidence.appendingPathComponent(name))
        }
    }

    func screenshot(_ name: String) async throws {
        guard evidence != nil else { return }
        let image = try await view.takeSnapshot(configuration: nil)
        if let tiff = image.tiffRepresentation, let bitmap = NSBitmapImageRep(data: tiff) {
            try save(bitmap, name)
        }
    }

    func run() async throws {
        try await load()
        _ = try await eval("window.scrollTo(0, 120)")
        let layoutBefore = try await json(layoutMetrics, as: [Double].self)
        let bounds = try await json("JSON.stringify(Object.values(document.querySelector('#target').getBoundingClientRect().toJSON()))", as: [Double].self)
        let viewportPoint = CGPoint(x: bounds[0] + 5, y: bounds[1] + 14)
        let crop = CGRect(x: bounds[0], y: bounds[1] + 120, width: bounds[2], height: bounds[3])
        try check(crop == CGRect(x: 74, y: 342, width: 264, height: 152), "Unexpected synthetic target geometry: \(crop)")
        let baseline = try await pdf(crop).tiffRepresentation
        _ = try await eval("globalThis.siteClicks = 0; document.querySelector('#target').addEventListener('click', () => siteClicks++)", inPage: true)

        start("one")
        try await until("!!document.querySelector('\(marker)')", "Inspector did not mount")
        let isolated = try await eval("typeof globalThis.__openPencilPick === 'undefined' && typeof globalThis.fixtureRoot === 'undefined' && !document.querySelector('\(marker)').shadowRoot", inPage: true) as? Bool
        try check(isolated == true, "Inspector leaked out of the private world or opened its shadow root")
        _ = try await eval("document.querySelector('#target').click()", inPage: true)
        let rejected = try await eval("__openPencilPick.element === null") as? Bool
        try check(rejected == true, "A page-script click selected an element")

        mouse(.leftMouseDown, viewportPoint)
        // A mouse-drag sample delivers a trusted pointermove without showing or focusing this window.
        mouse(.leftMouseDragged, CGPoint(x: viewportPoint.x + 1, y: viewportPoint.y))
        try await until("fixtureRoot.querySelector('.mode').textContent === 'Hover'", "Trusted WebKit hover did not render")
        let overlay = try await json("""
            JSON.stringify([
              fixtureRoot.querySelector('.badge .tag').textContent,
              fixtureRoot.querySelector('.dimensions').textContent,
              ...Array.from(fixtureRoot.querySelectorAll('.fact .value'), node => node.textContent)
            ])
            """, as: [String].self)
        try check(overlay == ["article#target.feature-card.raised", "264 × 152", "208px × 104px", "relative", "flex · column"], "Unexpected badge or computed styles: \(overlay)")
        let colors = try await json("JSON.stringify([...fixtureRoot.querySelectorAll('.band')].map(el => getComputedStyle(el).fill))", as: [String].self)
        try check(Set(colors).count == 4, "Four non-overlapping visual bands were not styled distinctly: \(colors)")
        let paths = try await json("JSON.stringify([...fixtureRoot.querySelectorAll('.band')].map(el => el.getAttribute('d')))", as: [String].self)
        try check(paths == [
            "M38 198H366V406H38ZM74 222H338V374H74Z", "M74 222H338V374H74ZM84 226H332V366H84Z",
            "M84 226H332V366H84ZM106 242H314V346H106Z", "M106 242H314V346H106Z",
        ], "Spacing bands do not follow the actual box-model edges: \(paths)")
        let labels = try await json("JSON.stringify([...fixtureRoot.querySelectorAll('.spacing')].filter(el => getComputedStyle(el).display !== 'none').map(el => el.querySelector('text').textContent))", as: [String].self)
        try check(labels == ["24px", "28px", "32px", "36px", "4px", "6px", "8px", "10px", "16px", "18px", "20px", "22px"], "Expected all 12 positive spacing labels: \(labels)")
        let layoutDuringHover = try await json(layoutMetrics, as: [Double].self)
        try check(layoutDuringHover == layoutBefore, "Inspector changed site layout or scroll extents")
        let hoverContext = try await json("JSON.stringify(__openPencilPick.context())", as: PickContext.self)
        try check(hoverContext.revision == 0 && hoverContext.element == nil, "Hover published a context reference")
        try await screenshot("hover-480.png")
        print("PASS trusted hover, exact geometry and colors, 12 labels, computed styles, unchanged layout, closed/private world")

        mouse(.leftMouseUp, viewportPoint)
        let picked = try await outcome("one")
        try check(picked == "picked", "Trusted click did not pick the live article")
        try await until("fixtureRoot.querySelector('.mode').textContent === 'Selected'", "Selection was not persistent")
        let siteClicks = try await eval("siteClicks", inPage: true) as? Int
        try check(siteClicks == 1, "Picker click escaped to the page")
        try await screenshot("selected-480.png")

        _ = try await eval("document.querySelector('#target').setAttribute('data-component','FixtureCard')")
        let article = try await json("JSON.stringify(__openPencilPick.context())", as: PickContext.self)
        try check(article.element == .init(selectors: ["#target"], tag: "article", label: "FixtureCard · article"),
                  "Committed context did not identify the selected DOM element")
        if let evidence, let wire = try await eval("JSON.stringify(__openPencilPick.context())") as? String {
            try Data((wire + "\n").utf8).write(to: evidence.appendingPathComponent("picked-context.json"), options: .atomic)
        }
        _ = try await eval("globalThis.retargetedContext = null; __openPencilPick.waitForContext(\(article.revision)).then(v => { retargetedContext = v }); true")
        let unchanged = try await eval("retargetedContext === null") as? Bool
        try check(unchanged == true, "No-op waiting produced another context event")
        click(try await crumb("section#frame"))
        try await until("__openPencilPick.element.id === 'frame'", "Ancestor click did not retarget the live selection")
        try await until("retargetedContext !== null", "Committed breadcrumb did not notify context")
        let ancestor = try await json("JSON.stringify(retargetedContext)", as: PickContext.self)
        try check(ancestor.revision == article.revision + 1 && ancestor.element?.selectors == ["#frame"]
                  && ancestor.element?.label == "section", "Context kept a stale article after switching its breadcrumb")
        click(try await crumb("article#target"))
        try await until("__openPencilPick.element === document.querySelector('#target')", "Breadcrumb could not return to descendant")

        click(try await crumb("html"))
        try await until("__openPencilPick.element === document.documentElement", "Ancestor trail could not select the document element")
        let pollutedRoot = try await eval(editableScript()) as? String
        _ = try await eval("__openPencilPick.hideForCapture('html')")
        let cleanRoot = try await eval(editableScript()) as? String
        try check(pollutedRoot != nil && cleanRoot != nil && pollutedRoot != cleanRoot, "Selected <html> import did not prove the need to detach the host")
        _ = try await eval("__openPencilPick.restoreAfterCapture('html')")
        try await until("fixtureRoot.querySelector('.crumb[aria-current=true]').textContent === 'html'", "Document-root capture lost its selection")
        click(try await crumb("article#target"))
        try await until("__openPencilPick.element.id === 'target'", "Restore lost the clickable descendant")

        _ = try await eval("window.scrollTo(0, 156)")
        try await until("fixtureRoot.querySelector('.outline').getAttribute('y') === '186'", "Overlay did not follow page scroll")
        let hidden = try await eval("__openPencilPick.hideForCapture('first')") as? String
        let second = try await eval("__openPencilPick.hideForCapture('second')") as? String
        try check(hidden == "hidden" && second == "hidden", "Could not acquire both capture holds")
        let detached = try await eval("!document.querySelector('\(marker)') && __openPencilPick.element.id === 'target'") as? Bool
        try check(detached == true, "Capture must keep the element but detach the inspector")
        let editable = try await eval(editableScript()) as? String ?? ""
        try check(editable.contains("Captured subtree sample") && !editable.contains("Sibling outside the card") && !editable.contains("Element inspector"), "Existing editable snapshot did not isolate the card")
        try check(editable.contains("\"x\":74,\"y\":342,\"w\":264,\"h\":152"), "Editable capture lost document coordinates after scroll")
        let clean = try await pdf(crop)
        try check(clean.tiffRepresentation == baseline, "Selected PDF pixels differ from before picker")
        try save(clean, "capture-264x152.png")
        _ = try await eval("__openPencilPick.restoreAfterCapture('first')")
        let stillDetached = try await eval("!document.querySelector('\(marker)')") as? Bool
        try check(stillDetached == true, "An overlapping capture lost its hold")
        _ = try await eval("__openPencilPick.restoreAfterCapture('second')")
        try await until("document.querySelectorAll('\(marker)').length === 1", "Capture did not restore the single host")
        try await until("fixtureRoot.querySelector('.outline').getAttribute('y') === '186'", "Restored selection geometry is stale")
        print("PASS trusted selection and breadcrumbs, live scroll, clean root and subtree exports, pixel-identical native PDF crop")

        _ = try await eval("document.querySelector('#target').classList.add('updated-by-site')")
        try await until("fixtureRoot.querySelector('.badge .tag').textContent.endsWith('.updated-by-site')", "Live DOM update did not reach the inspector")
        window.setContentSize(NSSize(width: 320, height: 618))
        try await until("fixtureRoot.querySelector('.dimensions').textContent === '226 × 152'", "Viewport resize did not remeasure selection")
        let narrow = try await eval("""
            (() => {
              const rect = fixtureRoot.querySelector('.panel').getBoundingClientRect();
              const trail = fixtureRoot.querySelector('.trail').getBoundingClientRect();
              const active = fixtureRoot.querySelector('.crumb[aria-current=true]').getBoundingClientRect();
              return rect.left >= 0 && rect.right <= innerWidth &&
                active.left >= trail.left && active.right <= trail.right + 1 &&
                fixtureRoot.querySelector('.edges').scrollWidth <= fixtureRoot.querySelector('.edges').clientWidth &&
                document.documentElement.scrollWidth === document.documentElement.clientWidth;
            })()
            """) as? Bool
        try check(narrow == true, "Narrow inspector or page overflows horizontally")
        try await screenshot("selected-320.png")
        let sameNode = try await eval("""
            (() => {
              const other = document.createElement('span');
              other.id = 'target';
              other.hidden = true;
              document.body.append(other);
              const selectors = __openPencilPick.context().element?.selectors;
              other.remove();
              return selectors?.length === 1 && selectors[0] !== '#target' &&
                document.querySelector(selectors[0]) === __openPencilPick.element;
            })()
            """) as? Bool
        try check(sameNode == true, "Ambiguous IDs did not fall back to exact ancestry")
        let beforeRemoval = try await json("JSON.stringify(__openPencilPick.context())", as: PickContext.self)
        _ = try await eval("globalThis.missingContext = null; __openPencilPick.waitForContext(\(beforeRemoval.revision)).then(v => { missingContext = v }); true")
        _ = try await eval("document.querySelector('#target').remove()")
        try await until("!fixtureRoot.querySelector('.missing').hidden", "Removed element did not clear canvas decoration")
        try await until("missingContext !== null", "Removal did not notify the pending context observer")
        let afterRemoval = try await json("JSON.stringify(missingContext)", as: PickContext.self)
        try check(afterRemoval.revision == beforeRemoval.revision + 1 && afterRemoval.element == nil,
                  "Disconnected element kept a context chip")
        let missing = try await eval(editableScript())
        try check(missing == nil || missing is NSNull, "Disconnected selection fell through to full-page import")
        _ = try await eval("globalThis.endedContext = null; __openPencilPick.waitForContext(\(afterRemoval.revision)).then(v => { endedContext = v }); true")
        escape()
        try await until("typeof __openPencilPick === 'undefined' && !document.querySelector('\(marker)')", "Escape failed to clear a selected element")
        try await until("endedContext?.ended && endedContext.element === null", "Escape did not release the context observer")

        start("two")
        try await until("__openPencilPick?.generation === 'two'", "Second picker did not start")
        start("three")
        let stale = try await outcome("two")
        try check(stale == "cancelled", "Superseded pick completed incorrectly")
        try await until("__openPencilPick?.generation === 'three' && document.querySelectorAll('\(marker)').length === 1", "Old generation left a host behind")
        escape()
        let cancelled = try await outcome("three")
        try check(cancelled == "cancelled", "Escape before selection did not cancel")
        try await load()
        let cleared = try await eval("typeof __openPencilPick === 'undefined' && !document.querySelector('\(marker)')") as? Bool
        try check(cleared == true, "Picker crossed document navigation")
        print("PASS live mutation and removal, 320-point layout, Escape, generation replacement, new document")
        print("PASS private Browser context: exact selectors, no hover, breadcrumb revision, disconnected clearance and end")
    }

    private let layoutMetrics = """
        JSON.stringify([document.documentElement.scrollWidth, document.documentElement.scrollHeight, scrollY,
            ...Object.values(document.querySelector('#target').getBoundingClientRect().toJSON()),
            document.body.matches(':last-child') ? 1 : 0])
        """
}

MainActor.assumeIsolated {
    let app = NSApplication.shared
    app.setActivationPolicy(.prohibited)
    let output = CommandLine.arguments.dropFirst().first.map { URL(fileURLWithPath: $0, isDirectory: true) }
    Task { @MainActor in
        do {
            try await Harness(evidence: output).run()
            exit(EXIT_SUCCESS)
        } catch {
            FileHandle.standardError.write(Data("FAIL \(error.localizedDescription)\n".utf8))
            exit(EXIT_FAILURE)
        }
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + 30) {
        FileHandle.standardError.write(Data("FAIL Native WebKit harness timed out\n".utf8))
        exit(EXIT_FAILURE)
    }
    app.run()
}
