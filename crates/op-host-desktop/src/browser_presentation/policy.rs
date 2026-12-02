//! The desktop has no page origin. Protect its known loopback service ports
//! and any explicitly configured web daemon, not a list of permitted sites.

use std::collections::BTreeSet;
use url::{Host, Url};

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum NavigationDenial {
    #[error("Enter a website address or a local preview URL.")]
    InvalidAddress,
    #[error("Addresses containing credentials are not allowed.")]
    Credentials,
    #[error("OpenPencil service addresses cannot open in this Browser.")]
    EditorService,
    #[error("New windows are not allowed in this Browser.")]
    Popup,
    #[error("This Browser cannot open downloads.")]
    Download,
    #[error("Open the local HTML page from the address field first.")]
    LocalPreviewScope,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NavigationPolicy {
    local_ports: BTreeSet<u16>,
    daemon: Option<Url>,
}

impl NavigationPolicy {
    pub(super) fn new(local_ports: impl IntoIterator<Item = u16>, daemon: Option<Url>) -> Self {
        Self {
            local_ports: local_ports.into_iter().filter(|port| *port != 0).collect(),
            daemon,
        }
    }

    pub(super) fn address(&self, raw: &str) -> Result<Url, NavigationDenial> {
        let raw = raw.trim_matches(' ');
        if raw.chars().any(char::is_control) || raw.contains('\\') {
            return Err(NavigationDenial::InvalidAddress);
        }
        let (scheme, rest) = raw
            .split_once("://")
            .ok_or(NavigationDenial::InvalidAddress)?;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.is_empty()
            || !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        {
            return Err(NavigationDenial::InvalidAddress);
        }
        // Url can normalize an empty userinfo away. Reject the raw authority
        // too so it receives the same treatment as any other credential.
        let parsed = Url::parse(raw).map_err(|_| NavigationDenial::InvalidAddress)?;
        if authority.contains('@') || !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(NavigationDenial::Credentials);
        }
        let host = parsed.host().ok_or(NavigationDenial::InvalidAddress)?;
        let local_service = loopback(host)
            && parsed
                .port_or_known_default()
                .is_some_and(|port| self.local_ports.contains(&port));
        let configured_daemon = self
            .daemon
            .as_ref()
            .is_some_and(|daemon| daemon.origin() == parsed.origin());
        if local_service || configured_daemon {
            return Err(NavigationDenial::EditorService);
        }
        Ok(parsed)
    }

    /// Expand shortcuts only at the user-facing address field. Requests from
    /// the document, network redirects and page subframes remain strict.
    pub(super) fn submitted_address(&self, raw: &str) -> Result<Url, NavigationDenial> {
        let raw = raw.trim_matches(' ');
        let authority = raw.split(['/', '?', '#']).next().unwrap_or_default();
        if raw.is_empty()
            || raw.chars().any(char::is_control)
            || raw.contains('\\')
            || authority.is_empty()
        {
            return Err(NavigationDenial::InvalidAddress);
        }
        if raw
            .find("://")
            .is_some_and(|at| !raw[..at].contains(['/', '?', '#']))
        {
            return self.address(raw);
        }
        if let Some((port, path)) = raw.split_once('/') {
            if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) {
                let port = port
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port != 0)
                    .ok_or(NavigationDenial::InvalidAddress)?;
                return self.address(&format!("http://127.0.0.1:{port}/{path}"));
            }
        }
        if authority.contains('@') {
            return Err(NavigationDenial::Credentials);
        }
        if authority.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(NavigationDenial::InvalidAddress);
        }
        let secure = format!("https://{raw}");
        let probe = Url::parse(&secure).map_err(|_| NavigationDenial::InvalidAddress)?;
        let host = probe.host().ok_or(NavigationDenial::InvalidAddress)?;
        let single_label =
            matches!(&host, Host::Domain(name) if !name.trim_end_matches('.').contains('.'));
        if loopback(host) {
            return if authority.ends_with(":443") {
                self.address(&secure)
            } else {
                self.address(&format!("http://{raw}"))
            };
        }
        if single_label {
            return Err(NavigationDenial::InvalidAddress);
        }
        self.address(&secure)
    }

    pub(super) fn frame(&self, raw: &str, main: bool) -> Result<(), NavigationDenial> {
        // The ordinary empty and srcdoc iframes have no external target.
        if !main && matches!(raw, "about:blank" | "about:srcdoc") {
            return Ok(());
        }
        self.address(raw).map(drop)
    }

    /// WebKit also checks requests for content rules, including loads the
    /// navigation delegate cannot see (subresources and network redirects).
    /// Rules are defense in depth. URL policy below does not depend on the
    /// content blocker's URL normalization, nor replace service admission.
    pub(super) fn content_rules(&self) -> String {
        const LOCAL_HOSTS: &[&str] = &[
            r"127\.[0-9]+\.[0-9]+\.[0-9]+",
            r"0\.0\.0\.0",
            r"localhost\.?",
            r"[a-z0-9.-]+\.localhost\.?",
            r"\[::1\]",
            r"\[::\]",
            r"\[::ffff:7f[0-9a-f][0-9a-f]:[0-9a-f]+\]",
        ];
        // The navigation delegate authorizes file documents only after an
        // explicit user submission. A remote page still cannot issue file
        // subresource requests, while an approved file can use its assets.
        let mut rules = vec![serde_json::json!({
            "trigger": { "url-filter": "^file:", "unless-top-url": ["^file:"] },
            "action": { "type": "block" },
        })];
        let mut block = |pattern| {
            rules.push(serde_json::json!({
                "trigger": { "url-filter": pattern },
                "action": { "type": "block" },
            }));
        };
        // This covers WebKit's canonical URL spelling. Address and delegate
        // checks independently deny off-policy schemes and URL credentials.
        block(r"^https?://[^/?#]*@".to_owned());
        for port in &self.local_ports {
            for host in LOCAL_HOSTS {
                block(format!("^https?://{host}:{port}/"));
                if *port == 80 {
                    block(format!("^http://{host}/"));
                }
                if *port == 443 {
                    block(format!("^https://{host}/"));
                }
            }
        }
        if let Some(daemon) = &self.daemon {
            let origin = daemon.origin().ascii_serialization();
            let escaped: String = origin
                .chars()
                .flat_map(|ch| [matches!(ch, '.' | '[' | ']').then_some('\\'), Some(ch)])
                .flatten()
                .collect();
            block(format!("^{escaped}/"));
        }
        serde_json::Value::Array(rules).to_string()
    }
}

fn loopback(host: Host<&str>) -> bool {
    match host {
        Host::Domain(name) => {
            let name = name.trim_end_matches('.');
            name == "localhost" || name.ends_with(".localhost")
        }
        Host::Ipv4(ip) => ip.is_loopback() || ip.is_unspecified(),
        Host::Ipv6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip
                    .to_ipv4_mapped()
                    .is_some_and(|mapped| mapped.is_loopback() || mapped.is_unspecified())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> NavigationPolicy {
        NavigationPolicy::new(
            [3100, 47823, 18831, 18832, 0],
            Some(Url::parse("http://editor.test:18833/").unwrap()),
        )
    }

    #[test]
    fn session_addresses_can_leave_the_authored_origin_and_use_queries_and_fragments() {
        for ok in [
            "HTTP://127.0.0.1:8741/index.html",
            "https://example.org/receipt?label=demo#done",
            "https://another.test/@someone",
            "http://localhost:8741/",
            "http://editor.test:18834/",
        ] {
            assert!(policy().address(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn submitted_addresses_expand_domains_and_local_preview_shortcuts() {
        for (input, expected) in [
            ("www.example.org", "https://www.example.org/"),
            (
                "example.org/a?q=https://other.test#top",
                "https://example.org/a?q=https://other.test#top",
            ),
            (
                " localhost:8741/ui?q=a#main ",
                "http://localhost:8741/ui?q=a#main",
            ),
            ("127.0.0.1:8741/", "http://127.0.0.1:8741/"),
            ("[::1]:8741/ui", "http://[::1]:8741/ui"),
            ("localhost:443/ui", "https://localhost/ui"),
            (
                "8741/teacher.html?mode=demo#top",
                "http://127.0.0.1:8741/teacher.html?mode=demo#top",
            ),
        ] {
            assert_eq!(
                policy().submitted_address(input).unwrap().as_str(),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn submitted_shortcuts_still_reject_protected_and_ambiguous_targets() {
        for input in [
            "3100/index.html",
            "localhost:3100/",
            "[::1]:47823",
            "127.1:3100/mcp",
        ] {
            assert_eq!(
                policy().submitted_address(input),
                Err(NavigationDenial::EditorService)
            );
        }
        for input in [
            "",
            "example",
            "//example.org",
            "file:///tmp/test.html",
            "javascript:alert(1)",
            "0/foo",
            "65536/foo",
            "docs/index.html",
            "https:example.org/",
            "www.example.org\t/foo",
        ] {
            assert_eq!(
                policy().submitted_address(input),
                Err(NavigationDenial::InvalidAddress),
                "{input}"
            );
        }
        assert_eq!(
            policy().submitted_address("user@example.org"),
            Err(NavigationDenial::Credentials)
        );
        assert!(policy().address("example.org").is_err());
        assert!(policy().frame("8741/teacher.html", true).is_err());
    }

    #[test]
    fn rejects_nonweb_relative_ambiguous_and_credentialed_addresses() {
        for invalid in [
            "file:///tmp/test.html",
            "javascript:alert(1)",
            "data:text/html,hello",
            "blob:https://example.org/123",
            "mailto:user@example.org",
            "openpencil://editor",
            "https://",
            "//example.org/",
            "https:example.org/",
            "https:///example.org/",
            "https://example.org/\tpath",
            "https://example.org\\@other.test/",
        ] {
            assert_eq!(
                policy().address(invalid),
                Err(NavigationDenial::InvalidAddress)
            );
        }
        for invalid in [
            "https://user:pass@example.org/",
            "https://user@example.org/",
            "https://@example.org/",
            "https://:@example.org/",
        ] {
            assert_eq!(
                policy().address(invalid),
                Err(NavigationDenial::Credentials)
            );
        }
        assert!(policy().frame("about:blank", false).is_ok());
        assert!(policy().frame("about:srcdoc", false).is_ok());
        assert!(policy().frame("about:blank", true).is_err());
        assert!(policy().frame("file:///tmp/test.html", false).is_err());
    }

    #[test]
    fn rejects_known_services_across_loopback_spellings_and_exact_daemon_origin() {
        for protected in [
            "http://localhost.:3100/anything",
            "http://a.localhost:3100/",
            "http://127.1:3100/mcp",
            "http://0x7f000001:3100/",
            "http://127.255.255.254:3100/",
            "https://[::1]:47823/",
            "http://[::ffff:127.0.0.1]:18831/mcp",
            "http://0.0.0.0:18832/",
            "http://EDITOR.test:18833/any/path?x=1",
        ] {
            assert_eq!(
                policy().address(protected),
                Err(NavigationDenial::EditorService)
            );
            assert_eq!(
                policy().frame(protected, false),
                Err(NavigationDenial::EditorService)
            );
        }
        assert!(policy().address("https://public.test:3100/").is_ok());
        assert!(policy().address("http://editor.test.other:18833/").is_ok());
    }
}
