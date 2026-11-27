import AppKit
import WebKit

typealias Report = @convention(c) (UnsafeMutableRawPointer?, Int32) -> Void

@MainActor
private final class FixtureWebView: WKWebView {
    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { [] }
    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation { [] }
    override func prepareForDragOperation(_ sender: any NSDraggingInfo) -> Bool { false }
    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool { false }
    override func menu(for event: NSEvent) -> NSMenu? { nil }
}

// A lab-only child of the existing winit NSView. No NSWindow, app tab,
// user-content messages, script injection, or browser account is created.
@MainActor
final class BrowserDock: NSObject, WKNavigationDelegate, WKUIDelegate {
    private weak var stage: NSView?
    private weak var window: NSWindow?
    private weak var designResponder: NSResponder?
    private let source: URL
    private let report: Report
    private let context: UnsafeMutableRawPointer?
    private let side = CGFloat(480)
    private var panel: NSView?
    private var view: WKWebView?
    private var status: NSTextField?
    private var keyMonitor: Any?
    private var generation = 0

    init(stage: NSView, window: NSWindow, source: URL, report: Report, context: UnsafeMutableRawPointer?) {
        self.stage = stage
        self.window = window
        self.source = source
        self.report = report
        self.context = context
    }

    func show() -> Bool {
        guard panel == nil, let stage, let window, stage.bounds.width >= 1200 else { return false }
        designResponder = window.firstResponder
        let dock = NSView(frame: NSRect(x: stage.bounds.maxX - side, y: stage.bounds.minY,
                                        width: side, height: stage.bounds.height))
        dock.autoresizingMask = [.minXMargin, .height]
        dock.wantsLayer = true
        dock.layer?.masksToBounds = true
        dock.layer?.backgroundColor = NSColor.windowBackgroundColor.cgColor
        stage.addSubview(dock, positioned: .above, relativeTo: nil)
        panel = dock

        let close = NSButton(title: "Exit to design", target: self, action: #selector(exit))
        close.frame = NSRect(x: 10, y: dock.bounds.height - 38, width: 120, height: 28)
        close.autoresizingMask = [.minYMargin, .maxXMargin]
        dock.addSubview(close)
        let label = NSTextField(labelWithString: "WEB-01 · private native host")
        label.frame = NSRect(x: 140, y: dock.bounds.height - 34, width: 326, height: 20)
        label.autoresizingMask = [.minYMargin, .maxXMargin]
        dock.addSubview(label)
        let status = NSTextField(wrappingLabelWithString: "Preparing fixture policy…")
        status.frame = NSRect(x: 16, y: dock.bounds.height - 102, width: 448, height: 48)
        status.autoresizingMask = [.minYMargin, .maxXMargin]
        dock.addSubview(status)
        self.status = status

        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, event.window === self.window, self.panel != nil else { return event }
            let modifiers = event.modifierFlags.intersection([.command, .control, .option, .shift])
            if event.keyCode == 53 && modifiers.isEmpty {
                self.exit()
                return nil
            }
            if modifiers == .command && event.charactersIgnoringModifiers == "s" {
                self.report(self.context, 2)
                return nil
            }
            return event
        }
        report(context, 1)

        generation += 1
        let token = generation
        do {
            let (store, directory) = try FixturePolicy.temporaryStore()
            store.compileContentRuleList(forIdentifier: "r13-web01", encodedContentRuleList: FixturePolicy.rules) {
                [weak self, store] ruleList, error in
                _ = store
                // The compiled object owns its mapped data. Keep the temporary
                // store through installation and remove it with the session.
                DispatchQueue.main.async {
                    guard let self, self.generation == token, self.panel != nil else {
                        try? FileManager.default.removeItem(at: directory)
                        return
                    }
                    guard error == nil, let ruleList else {
                        try? FileManager.default.removeItem(at: directory)
                        self.failure("Fixture policy could not compile. Nothing was loaded.")
                        return
                    }
                    self.storeDirectory = directory
                    self.mount(ruleList: ruleList)
                }
            }
        } catch {
            failure("Fixture policy could not initialize. Nothing was loaded.")
        }
        return true
    }

    private var storeDirectory: URL?

    private func mount(ruleList: WKContentRuleList) {
        guard let panel else { return }
        let configuration = FixturePolicy.configuration(with: ruleList)
        let webView = FixtureWebView(frame: NSRect(x: 0, y: 0, width: panel.bounds.width,
                                           height: max(0, panel.bounds.height - 44)),
                               configuration: configuration)
        webView.autoresizingMask = [.width, .height]
        webView.navigationDelegate = self
        webView.uiDelegate = self
        webView.allowsBackForwardNavigationGestures = false
        webView.unregisterDraggedTypes()
        panel.addSubview(webView, positioned: .below, relativeTo: status)
        status?.isHidden = true
        view = webView
        webView.load(URLRequest(url: source, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 12))
        _ = window?.makeFirstResponder(webView)
    }

    @objc func exit() {
        guard panel != nil else { return }
        generation += 1
        if let monitor = keyMonitor { NSEvent.removeMonitor(monitor) }
        keyMonitor = nil
        view?.stopLoading()
        view?.navigationDelegate = nil
        view?.uiDelegate = nil
        view?.removeFromSuperview()
        view = nil
        panel?.removeFromSuperview()
        panel = nil
        status = nil
        if let directory = storeDirectory { try? FileManager.default.removeItem(at: directory) }
        storeDirectory = nil
        if let window, let stage, !window.makeFirstResponder(designResponder ?? stage) {
            _ = window.makeFirstResponder(stage)
        }
        designResponder = nil
        report(context, 0)
    }

    private func failure(_ message: String) {
        status?.stringValue = message
        status?.isHidden = false
        view?.isHidden = true
        if let stage { _ = window?.makeFirstResponder(stage) }
        NSLog("R13 browser: %@", message)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        let method = action.request.httpMethod ?? "GET"
        let allowed = method == "GET" && action.targetFrame?.isMainFrame == true
            && !action.shouldPerformDownload && FixturePolicy.canNavigate(action.request.url)
        decisionHandler(allowed ? .allow : .cancel)
    }

    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse,
                 decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void) {
        let allowed = response.isForMainFrame && response.canShowMIMEType
            && (response.response as? HTTPURLResponse).map(FixturePolicy.canShow) == true
        decisionHandler(allowed ? .allow : .cancel)
        if !allowed && response.isForMainFrame {
            failure("This response is not the authorized WEB-01 fixture. Exit to design to continue.")
        }
    }

    func webView(_ webView: WKWebView, didReceive challenge: URLAuthenticationChallenge,
                 completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        completionHandler(.cancelAuthenticationChallenge, nil)
    }

    func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) {
        download.cancel { _ in }
    }

    func webView(_ webView: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) {
        download.cancel { _ in }
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        // Local evidence only. In particular, do not log submitted form text.
        NSLog("R13 browser loaded path %@", webView.url?.path ?? "(unknown)")
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        if (error as NSError).code != NSURLErrorCancelled {
            failure("The local test page did not load. Start the fixture server or exit to design.")
        }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        if (error as NSError).code != NSURLErrorCancelled { failure("Navigation failed. Exit to design.") }
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        failure("The WebKit process ended. Exit to design before reopening.")
    }

    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
                 for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        nil
    }

    func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping ([URL]?) -> Void) {
        completionHandler(nil)
    }

    @available(macOS 12.0, *)
    func webView(_ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin,
                 initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType,
                 decisionHandler: @escaping (WKPermissionDecision) -> Void) {
        decisionHandler(.deny)
    }

    func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping () -> Void) {
        completionHandler()
    }

    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping (Bool) -> Void) {
        completionHandler(false)
    }

    func webView(_ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String,
                 defaultText: String?, initiatedByFrame frame: WKFrameInfo,
                 completionHandler: @escaping (String?) -> Void) {
        completionHandler(nil)
    }
}

@_cdecl("op_r13_new")
public func newDock(_ raw: UnsafeMutableRawPointer?, _ address: UnsafePointer<CChar>?,
                    _ callback: @convention(c) (UnsafeMutableRawPointer?, Int32) -> Void,
                    _ context: UnsafeMutableRawPointer?) -> UnsafeMutableRawPointer? {
    let bits: UInt = MainActor.assumeIsolated {
        guard let raw, let address, String(cString: address) == FixturePolicy.source,
              let url = URL(string: FixturePolicy.source) else { return 0 }
        let stage = Unmanaged<NSView>.fromOpaque(raw).takeUnretainedValue()
        guard let window = stage.window else { return 0 }
        let dock = BrowserDock(stage: stage, window: window, source: url, report: callback, context: context)
        return UInt(bitPattern: Unmanaged.passRetained(dock).toOpaque())
    }
    return UnsafeMutableRawPointer(bitPattern: bits)
}

@_cdecl("op_r13_show")
public func showDock(_ dock: UnsafeMutableRawPointer) -> Int32 {
    MainActor.assumeIsolated { Unmanaged<BrowserDock>.fromOpaque(dock).takeUnretainedValue().show() ? 1 : 0 }
}

@_cdecl("op_r13_close")
public func closeDock(_ dock: UnsafeMutableRawPointer) {
    MainActor.assumeIsolated { Unmanaged<BrowserDock>.fromOpaque(dock).takeUnretainedValue().exit() }
}

@_cdecl("op_r13_drop")
public func dropDock(_ dock: UnsafeMutableRawPointer) {
    MainActor.assumeIsolated {
        let value = Unmanaged<BrowserDock>.fromOpaque(dock).takeRetainedValue()
        value.exit()
    }
}
