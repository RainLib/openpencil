//! VS Code bridge document snapshot with separate sync and disk representations.
//!
//! Live sync hashes the typed `PenDocument` bytes plus editor metadata as
//! separate fields. The extension's on-disk snapshot embeds the same metadata
//! into `editorMeta`. Keeping those representations separate prevents the
//! bridge from poisoning the periodic-sync baseline with differently shaped
//! JSON and triggering a redundant whole-document push.

use std::rc::Rc;

use op_editor_core::compact_pen_json;
use op_editor_core::web_sync::{ScenarioUpdate, WebSyncClient};
use op_editor_core::EditorState;
use op_pen_loader::EditorMeta;

#[derive(Clone)]
pub(super) struct BridgeDocumentSnapshot {
    pair: (u64, u64),
    document_json: Rc<str>,
    editor_meta: EditorMeta,
}

impl BridgeDocumentSnapshot {
    pub(super) fn capture(state: &EditorState) -> Option<Self> {
        Some(Self {
            pair: (state.document_generation(), state.document_revision()),
            // Explicit save/backup/open stays uncapped, even when the
            // periodic background push would skip the same document.
            document_json: compact_pen_json::document(&state.doc, None).ok()?.into(),
            editor_meta: EditorMeta::from_state(state),
        })
    }

    pub(super) fn pair(&self) -> (u64, u64) {
        self.pair
    }

    pub(super) fn push_body(&self, base_version: u64) -> String {
        WebSyncClient::wrap_push_body_with_scenario(
            self.document_json.as_ref(),
            base_version,
            self.editor_meta.active_page_index,
            self.editor_meta.preserve_authored_geometry,
            false,
            ScenarioUpdate::Set(self.editor_meta.scenario),
        )
    }

    pub(super) fn mark_pushed(&self, client: &mut WebSyncClient, version: u64) {
        client.mark_pushed_with_editor_meta(
            self.document_json.as_ref(),
            self.editor_meta.active_page_index,
            self.editor_meta.preserve_authored_geometry,
            version,
        );
        client.note_synced_scenario(self.editor_meta.scenario);
    }

    pub(super) fn externalized_json(&self) -> String {
        crate::document_json::externalize_for_disk(
            self.document_json.as_ref(),
            self.editor_meta.clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_baseline_uses_typed_bytes_while_disk_snapshot_embeds_metadata() {
        use op_editor_core::scene_template_catalog::TemplateScene::Slides;
        let doc = op_pen_loader::load_canonical(
            r#"{"version":"1.0.0","children":[],"pages":[
              {"id":"p1","name":"One","children":[]},
              {"id":"p2","name":"Two","children":[]},
              {"id":"p3","name":"Three","children":[]}
            ]}"#,
        )
        .expect("document")
        .value;
        let mut state = EditorState::from_document(doc);
        assert!(state.set_active_page(2));
        state.editor_ui.preserve_authored_geometry = true;
        state.editor_ui.scenario = Some(Slides);
        let snapshot = BridgeDocumentSnapshot::capture(&state).expect("snapshot");
        let mut client = WebSyncClient::new();

        snapshot.mark_pushed(&mut client, 7);

        assert_eq!(client.last_version(), 7);
        assert!(!client.should_push_scene_snapshot(
            snapshot.document_json.as_ref(),
            2,
            true,
            Some(Slides)
        ));
        let pushed: serde_json::Value = serde_json::from_str(&snapshot.push_body(7)).unwrap();
        assert_eq!(pushed["scenario"], "slides");
        assert_eq!(
            op_pen_loader::extract_editor_meta(&snapshot.externalized_json()),
            Some(EditorMeta {
                active_page_index: 2,
                preserve_authored_geometry: true,
                scenario: Some(Slides),
                work_family: None,
                pinned_style_guide: None,
                share_recipe: None,
                imported_from: None,
            })
        );
    }
}
