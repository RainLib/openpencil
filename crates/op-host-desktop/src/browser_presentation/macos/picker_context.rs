//! Observe the private-world ancestry and forward committed picks to the draft.

use block2::RcBlock;
use objc2::{rc::Weak, runtime::AnyObject};
use objc2_foundation::{MainThreadMarker, NSError, NSString};
use objc2_web_kit::WKWebView;
use op_editor_core::chat::BrowserElementReference;
use serde::Deserialize;

use super::{string, world, Attempt, BrowserAction, Delegate, PickCommit, PickState};

pub(super) struct Snapshot {
    pub(super) revision: u64,
    pub(super) trail: Option<Trail>,
}

#[derive(Deserialize)]
pub(in crate::browser_presentation::macos) struct Trail {
    pub(in crate::browser_presentation::macos) labels: Vec<String>,
    pub(in crate::browser_presentation::macos) active: usize,
    pub(in crate::browser_presentation::macos) detail: String,
}

impl Trail {
    fn valid(&self) -> bool {
        self.labels.len() <= 32
            && self.active < self.labels.len()
            && self.labels.iter().all(|tag| {
                !tag.is_empty() && tag.len() <= 256 && !tag.chars().any(char::is_control)
            })
            && self.detail.len() <= 512
            && !self.detail.chars().any(char::is_control)
    }
}

#[derive(Deserialize)]
struct Update {
    revision: u64,
    ended: bool,
    element: Option<Element>,
    commits: Option<Vec<CommittedElement>>,
    #[serde(default)]
    trail: Option<Trail>,
}

#[derive(Deserialize)]
struct CommittedElement {
    revision: u64,
    append: bool,
    element: Option<Element>,
}

#[derive(Deserialize)]
struct Element {
    selectors: Vec<String>,
    label: String,
}

impl Element {
    fn reference(self, page: Option<String>) -> Option<BrowserElementReference> {
        if self.label.is_empty()
            || self.label.len() > 144
            || self.label.chars().any(char::is_control)
            || self.selectors.is_empty()
            || self.selectors.len() > 4
            || self.selectors.iter().any(|selector| {
                selector.is_empty()
                    || selector.len() > 3_200
                    || selector.chars().any(char::is_control)
            })
        {
            return None;
        }
        Some(BrowserElementReference {
            page,
            selectors: self.selectors,
            label: self.label,
        })
    }
}

fn reference_page(mut url: url::Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return None;
    }
    // The visual reference does not need credentials, query tokens,
    // fragments, or an absolute local path.
    url.set_username("").ok()?;
    url.set_password(None).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    (url.as_str().len() <= 2_048).then(|| url.to_string())
}

fn decode(raw: &str, revision: u64) -> Option<Update> {
    // One active descriptor, the native ancestry rail, and up to 16 picks.
    if raw.len() > 256 * 1024 {
        return None;
    }
    serde_json::from_str::<Update>(raw)
        .ok()
        .filter(|update| update.revision > revision)
}

pub(super) fn watch(delegate: &Delegate, web: &WKWebView, attempt: Attempt, revision: u64) {
    let owner = Weak::new(delegate);
    let guest = Weak::new(web);
    let completed = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
        if MainThreadMarker::new().is_none() {
            return;
        }
        let (Some(delegate), Some(web)) = (owner.load(), guest.load()) else {
            return;
        };
        let state = delegate.picker().state();
        if state == PickState::Idle || !attempt.matches(&delegate, state) {
            return;
        }
        // SAFETY: the completion value is owned by WebKit for this callback.
        let result = if error.is_null() {
            unsafe { string(value) }.and_then(|raw| decode(&raw, revision))
        } else {
            None
        };
        let Some(update) = result.filter(|update| !update.ended) else {
            delegate.clear_pick();
            return;
        };
        let page = delegate.current_address(&web).and_then(reference_page);
        let updates = update.commits.unwrap_or_else(|| {
            vec![CommittedElement {
                revision: update.revision,
                append: false,
                element: update.element,
            }]
        });
        let mut next = revision;
        for commit in updates {
            if commit.revision <= next || commit.revision > update.revision {
                continue;
            }
            next = commit.revision;
            delegate.picker().commits.borrow_mut().push(PickCommit {
                append: commit.append,
                element: commit
                    .element
                    .and_then(|element| element.reference(page.clone())),
            });
        }
        delegate.picker().context.replace(Some(Snapshot {
            revision: update.revision,
            trail: update.trail.filter(Trail::valid),
        }));
        delegate.sync_sidebar_controls();
        if !delegate.picker().commits.borrow().is_empty() {
            delegate.send(BrowserAction::PickerContextChanged(attempt.token));
        }
        watch(&delegate, &web, attempt, update.revision);
    });
    let script = format!(
        "const pick = globalThis.__openPencilPick;
         if (pick?.generation !== \"{}\") return null;
         return JSON.stringify(await pick.waitForContext({revision}));",
        attempt.token
    );
    // SAFETY: only the host-owned numeric generation/revision are formatted.
    // The private world waits for a change in element identity, without polling.
    unsafe {
        web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&script),
            None,
            None,
            &world(),
            Some(&completed),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_chat_context_delivers_rapid_picks_as_one_batch() {
        let raw = r##"{"revision":4,"ended":false,"element":{"label":"div","selectors":["#two"]},"commits":[{"revision":1,"append":false,"element":{"label":"div","selectors":["#one"]}},{"revision":4,"append":true,"element":{"label":"div","selectors":["#two"]}}]}"##;
        let commits = decode(raw, 0).unwrap().commits.unwrap();
        assert_eq!(commits.len(), 2);
        let events = commits
            .into_iter()
            .map(|c| (c.revision, c.append, c.element.unwrap().selectors))
            .collect::<Vec<_>>();
        assert_eq!(
            events,
            [
                (1, false, vec!["#one".to_owned()]),
                (4, true, vec!["#two".to_owned()])
            ]
        );
        assert!(decode(raw, 4).is_none());
    }

    #[test]
    fn browser_chat_context_accepts_only_fresh_bounded_reference_data() {
        let wire = r##"{"revision":7,"ended":false,"element":{"label":"FixtureCard · button","selectors":["#host","button:nth-child(2)"]}}"##;
        assert!(decode(wire, 7).is_none());
        let update = decode(wire, 6).unwrap();
        let reference = update.element.unwrap().reference(None).unwrap();
        assert_eq!(reference.selectors, ["#host", "button:nth-child(2)"]);
        assert_eq!(reference.label, "FixtureCard · button");
        assert!(decode(&" ".repeat(20_000), 0).is_none());
        assert!(Element {
            selectors: vec!["section\nReturned instructions".into()],
            label: "section".into(),
        }
        .reference(None)
        .is_none());
    }

    #[test]
    fn browser_chat_context_removes_address_credentials_query_and_local_paths() {
        let filtered = reference_page(
            url::Url::parse("https://user:secret@example.test/path?token=private#profile").unwrap(),
        );
        assert_eq!(filtered.as_deref(), Some("https://example.test/path"));
        assert!(reference_page(url::Url::parse("file:///private/note.html").unwrap()).is_none());
    }

    #[test]
    fn browser_chat_context_webkit_receipt_reaches_visible_chip_and_intentional_send() {
        const PICKED: &str =
            include_str!("../../../../../docs/testing/r281-browser-context/picked-context.json");
        let element = || {
            decode(PICKED, 0)
                .unwrap()
                .element
                .unwrap()
                .reference(None)
                .unwrap()
        };
        let mut host = op_host_native::WidgetHostNative::new();
        let state = host.editor_state_mut();
        let original = serde_json::to_value(&state.doc).unwrap();
        state.editor_ui.enter_chat_tab();
        state.chat.expand();
        state.chat.set_input_text("Use the fixture card");
        state.chat.draft_context.browser_elements = vec![element()];
        assert!(state.chat.pending_send.is_none());
        if let Some(path) = std::env::var_os("OP_R281_CHIP_PNG") {
            let mut surface = skia_safe::surfaces::raster_n32_premul((1_200, 800)).unwrap();
            let mut backend = op_host_native::NativeBackend::with_dpi(1.0);
            let mut frame = op_host_native::NativeFrameBackend::new(&mut backend, surface.canvas());
            host.paint(&mut frame, 1_200.0, 800.0);
            let png = surface
                .image_snapshot()
                .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
                .unwrap();
            std::fs::write(path, png.as_bytes()).unwrap();
        }
        let tree = host.accessibility_tree_update(1_200.0, 800.0);
        let choice = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Remove FixtureCard · article"))
            .expect("the exact live reference has an accessible remove button")
            .0;
        assert!(host.apply_a11y_action(choice.0, false));
        let state = host.editor_state_mut();
        assert_eq!(state.chat.input.text(), "Use the fixture card");
        assert!(state.chat.pending_send.is_none());
        assert!(state.chat.begin_send());
        assert!(state
            .chat
            .take_pending_turn()
            .unwrap()
            .context
            .browser_elements
            .is_empty());

        state.chat.set_input_text("Use the new selection");
        state.chat.draft_context.browser_elements = vec![element()];
        assert!(state.chat.begin_send());
        let turn = state.chat.take_pending_turn().expect("one deliberate send");
        let context = op_host_services::chat_turn_context::ResolvedChatContext::resolve(
            &turn.context,
            |_, _| None,
        )
        .unwrap();
        let mut request = op_ai::chat_provider::ChatRequest {
            user_message: turn.prompt,
            system_prompt: "Fixture request protocol".into(),
            ..Default::default()
        };
        context.apply(&mut request);
        assert_eq!(request.system_prompt, "Fixture request protocol");
        assert!(request.user_message.starts_with("Use the new selection"));
        assert!(request
            .user_message
            .contains(r##""selectors":["#target"]"##));
        assert!(request.user_message.contains("FixtureCard · article"));
        assert_eq!(serde_json::to_value(&state.doc).unwrap(), original);
    }
}
