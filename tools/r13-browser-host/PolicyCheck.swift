import Foundation
import WebKit

// This probe does not create a WKWebView, NSWindow, or network request.
@main
@MainActor
struct PolicyCheck {
    static func main() throws {
        let source = FixturePolicy.source
        let origin = FixturePolicy.origin
        let cases: [(String, Bool)] = [
            (source, true),
            (origin + "/receipt.html?label=WEB01-42&taps=1", true),
            (origin + "/receipt.html?label=WEB01-42&taps=0", true),
            (origin + "/blocked.html", false),
            (origin + "/index.html?label=WEB01-42", false),
            (origin + "/receipt.html?label=WEB01-42&taps=1&taps=2", false),
            (origin + "/receipt.html?label=WEB01-42&taps=1001", false),
            (origin + "/receipt.html?label=WEB01%2042&taps=1", false),
            (origin + "/receipt.html?label=&taps=1", false),
            (origin + "/receipt.html?label=WEB01-42&taps=1#session", false),
            (origin + "/%69ndex.html", false),
            ("http://127.0.0.1:8742/index.html", false),
            ("http://localhost:8741/index.html", false),
            ("http://test@127.0.0.1:8741/index.html", false),
            ("https://example.invalid/index.html", false),
            ("file:///index.html", false),
            ("data:text/html,none", false),
        ]
        for (url, allowed) in cases {
            precondition(FixturePolicy.canNavigate(URL(string: url)) == allowed, url)
        }
        let url = URL(string: source)!
        func response(status: Int = 200, mime: String = "text/html", stamp: String? = FixturePolicy.stampValue,
                      disposition: String? = nil, xfo: String? = nil, csp: String? = nil) -> HTTPURLResponse {
            var headers = ["Content-Type": mime]
            headers[FixturePolicy.stamp] = stamp
            headers["Content-Disposition"] = disposition
            headers["X-Frame-Options"] = xfo
            headers["Content-Security-Policy"] = csp
            return HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: headers)!
        }
        precondition(FixturePolicy.canShow(response()))
        precondition(!FixturePolicy.canShow(response(stamp: nil)))
        precondition(!FixturePolicy.canShow(response(status: 302)))
        precondition(!FixturePolicy.canShow(response(mime: "application/octet-stream")))
        precondition(!FixturePolicy.canShow(response(disposition: "attachment")))
        precondition(!FixturePolicy.canShow(response(xfo: "DENY")))
        precondition(!FixturePolicy.canShow(response(csp: "default-src 'none'; frame-ancestors 'none'")))
        print("Passed \(cases.count) navigation and 7 response policy checks")

        let (store, directory) = try FixturePolicy.temporaryStore()
        defer { try? FileManager.default.removeItem(at: directory) }
        var completed = false
        var compiled: WKContentRuleList?
        var failure: Error?
        store.compileContentRuleList(forIdentifier: "r13-self-check", encodedContentRuleList: FixturePolicy.rules) {
            ruleList, error in
            compiled = ruleList
            failure = error
            completed = true
        }
        let deadline = Date().addingTimeInterval(8)
        while !completed && Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.01))
        }
        guard completed, let compiled else { throw failure ?? CocoaError(.fileReadUnknown) }
        let config = FixturePolicy.configuration(with: compiled)
        precondition(!config.websiteDataStore.isPersistent)
        precondition(!config.preferences.javaScriptCanOpenWindowsAutomatically)
        print("Actual WebKit content rules and nonpersistent configuration checked, no web view or window created")
    }
}
