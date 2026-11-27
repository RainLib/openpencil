import Foundation
import WebKit

enum FixturePolicy {
    static let origin = "http://127.0.0.1:8741"
    static let source = origin + "/index.html"
    static let stamp = "X-OpenPencil-R13-Fixture"
    static let stampValue = "web-01-local"

    static func canNavigate(_ url: URL?) -> Bool {
        guard let url, let address = URLComponents(url: url, resolvingAgainstBaseURL: false),
              address.scheme == "http", address.host == "127.0.0.1", address.port == 8741,
              address.user == nil, address.password == nil, address.fragment == nil else {
            return false
        }
        if address.percentEncodedPath == "/index.html" { return address.query == nil }
        guard address.percentEncodedPath == "/receipt.html", let items = address.queryItems,
              items.map(\.name) == ["label", "taps"],
              let label = items[0].value, (1...32).contains(label.utf8.count),
              label.utf8.allSatisfy({ (48...57).contains($0) || (65...90).contains($0)
                  || (97...122).contains($0) || $0 == 45 || $0 == 95 }),
              let clicks = items[1].value, !clicks.isEmpty, clicks.utf8.allSatisfy({ (48...57).contains($0) }),
              let count = Int(clicks), count <= 1000 else { return false }
        return true
    }

    static func canShow(_ response: HTTPURLResponse) -> Bool {
        let csp = response.value(forHTTPHeaderField: "Content-Security-Policy") ?? ""
        // A top-level WebView does not enforce iframe-only policies for us.
        // This lab does not reinterpret or bypass declared embed restrictions.
        return canNavigate(response.url) && response.statusCode == 200 && response.mimeType == "text/html"
            && response.value(forHTTPHeaderField: stamp) == stampValue
            && response.value(forHTTPHeaderField: "Content-Disposition") == nil
            && response.value(forHTTPHeaderField: "X-Frame-Options") == nil
            && !csp.lowercased().contains("frame-ancestors")
    }

    // A pinned local fixture, not a policy for browsing arbitrary sites.
    // AppKit delegates independently check document requests and responses.
    static let rules = #"""
    [
      {"trigger":{"url-filter":".*"},"action":{"type":"block"}},
      {"trigger":{"url-filter":"^http://127\\.0\\.0\\.1:8741/index\\.html$","url-filter-is-case-sensitive":true},
       "action":{"type":"ignore-previous-rules"}},
      {"trigger":{"url-filter":"^http://127\\.0\\.0\\.1:8741/style\\.css$","url-filter-is-case-sensitive":true},
       "action":{"type":"ignore-previous-rules"}},
      {"trigger":{"url-filter":"^http://127\\.0\\.0\\.1:8741/receipt\\.html\\?label=[a-zA-Z0-9_-]+&taps=[0-9]+$","url-filter-is-case-sensitive":true},
       "action":{"type":"ignore-previous-rules"}},
      {"trigger":{"url-filter":".*"},"action":{"type":"block-cookies"}}
    ]
    """#

    @MainActor
    static func configuration(with ruleList: WKContentRuleList) -> WKWebViewConfiguration {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        configuration.preferences.javaScriptCanOpenWindowsAutomatically = false
        configuration.userContentController.add(ruleList)
        return configuration
    }

    static func temporaryStore() throws -> (WKContentRuleListStore, URL) {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("openpencil-r13-" + UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
        guard let store = WKContentRuleListStore(url: directory) else {
            try? FileManager.default.removeItem(at: directory)
            throw CocoaError(.fileWriteUnknown)
        }
        return (store, directory)
    }
}
