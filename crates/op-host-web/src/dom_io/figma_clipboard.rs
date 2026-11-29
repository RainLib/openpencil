//! Ordered async Figma paste. The original DOM event owns the payload and
//! priority decision. Delayed codec results can only update that canvas.

use crate::repaint_ctx::RepaintContext;
use crate::widget_host::WidgetHost;

use super::{console_warn, InnerRc};

#[derive(Debug, PartialEq, Eq)]
struct PasteScope {
    document_epoch: u64,
    document_generation: u64,
    import_generation: u64,
    page_index: usize,
    page_id: Option<String>,
}

impl PasteScope {
    fn capture(host: &WidgetHost) -> Self {
        let state = host.editor_state();
        let page_index = state.ui.active_page_index;
        Self {
            document_epoch: host.document_epoch(),
            document_generation: state.document_generation(),
            import_generation: host.document_import_generation,
            page_index,
            page_id: state
                .doc
                .pages
                .as_ref()
                .and_then(|pages| pages.get(page_index))
                .map(|page| page.id.clone()),
        }
    }

    fn is_current(&self, host: &WidgetHost) -> bool {
        *self == Self::capture(host)
            && !host.is_preview_active()
            && !host.non_chat_input_owns_keyboard()
    }
}

// Same two markers as op-figma's native detector. Their recognition must
// remain synchronous for preventDefault without linking the converter.
pub(super) fn recognizes(html: &str) -> bool {
    html.contains("figmeta") || html.contains("data-buffer")
}

pub(super) fn queue<C: RepaintContext + 'static>(inner: &InnerRc<C>, html: &str) {
    let scope = std::rc::Rc::new(PasteScope::capture(inner.borrow().host()));
    let check_inner = inner.clone();
    let check_scope = scope.clone();
    let inner = inner.clone();
    crate::figma_temp_bridge::queue_paste(
        html,
        move || check_scope.is_current(check_inner.borrow().host()),
        move |source| {
            if !scope.is_current(inner.borrow().host()) {
                return;
            }
            // Restore the codec's image/thumbnail tables with the existing
            // canonical loader. Do not replace the actual editor document.
            let nodes = match op_pen_loader::load_canonical(&source) {
                Ok(loaded) => loaded.value.children,
                Err(error) => {
                    console_warn(&format!("[paste-figma] {error}"));
                    return;
                }
            };
            let mut shell = inner.borrow_mut();
            let (w, h) = shell.viewport_size();
            if shell.host_mut().paste_figma_nodes(nodes, w, h) {
                let _ = shell.repaint();
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_figma_marks_claim_paste_even_when_malformed() {
        assert!(recognizes("<!--(figmeta)-->"));
        assert!(recognizes("<span data-buffer=>"));
        assert!(!recognizes("<p>normal rich paste</p>"));
    }

    #[test]
    fn paste_scope_invalidates_on_import_or_replacement_not_another_paste() {
        let mut host = WidgetHost::new();
        let first = PasteScope::capture(&host);
        let second = PasteScope::capture(&host);
        assert_eq!(first, second, "two pastes do not replace one another");
        host.document_import_generation += 1;
        assert_ne!(first, PasteScope::capture(&host));
        let next = PasteScope::capture(&host);
        host.replace_editor_state(op_editor_core::EditorState::new());
        assert_ne!(next, PasteScope::capture(&host));
    }

    #[test]
    fn changing_the_active_page_invalidates_pending_canvas_paste() {
        let doc = op_pen_loader::load_canonical(
            r#"{"version":"1","pages":[{"id":"a","name":"A","children":[]},{"id":"b","name":"B","children":[]}]}"#,
        )
        .unwrap()
        .value;
        let mut host = WidgetHost::new();
        host.replace_editor_state(op_editor_core::EditorState::from_document(doc));
        let old = PasteScope::capture(&host);
        assert!(host.editor_state_mut().set_active_page(1));
        assert!(!old.is_current(&host));
    }
}
