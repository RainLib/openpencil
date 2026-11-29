//! Document-facing routes that are neither export nor connect: recent-file
//! open (`POST /api/file/open-recent`) and renderer selection push (`POST
//! /api/mcp/selection`), plus the preference-preservation helpers they share.
//! Split out of `web_canvas_server.rs` to keep the spine under the 800-line
//! cap.

use super::*;
use op_editor_core::SelectionState;

/// Read only a relative shader within the current local document's grant.
/// This is never a generic filesystem or URL proxy.
pub(super) fn read_shader_source(body: &str, state: &WebCanvasState) -> WebReply {
    let glsl = (|| {
        let path = state.current_path.as_deref()?;
        let request: serde_json::Value = serde_json::from_str(body).ok()?;
        crate::doc_io::read_project_shader_source(path, request.get("source")?.as_str()?)
    })();
    match glsl {
        Some(glsl) => WebReply {
            status: "200 OK",
            body: serde_json::json!({"glsl":glsl}).to_string(),
        },
        None => WebReply {
            status: "404 Not Found",
            body: crate::mcp_serve::rest_error_body("Shader file not found in the document folder"),
        },
    }
}

#[cfg(test)]
mod shader_source_tests {
    use super::*;

    #[test]
    fn local_shader_route_reads_only_adjacent_files_without_editing() {
        let root = std::env::temp_dir().join(format!("op-shader-route-{}", std::process::id()));
        let project = root.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let file = project.join("test.op");
        let source = "void main() { gl_FragColor = vec4(1.0); }";
        std::fs::write(&file, "{}").unwrap();
        std::fs::write(project.join("near.glsl"), source).unwrap();
        std::fs::write(root.join("outside.glsl"), source).unwrap();
        let mut state = WebCanvasState::new(EditorState::new(), 3100);
        state.current_path = Some(file);
        let before = state.editor.doc.clone();
        let version = state.version;
        let mut request = |source| {
            handle_web_canvas_request(
                "POST",
                "/api/file/shader-source",
                &serde_json::json!({"source":source}).to_string(),
                &mut state,
            )
        };
        let reply = request("./near.glsl");
        assert_eq!(reply.status, "200 OK");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&reply.body).unwrap()["glsl"],
            source
        );
        assert_eq!(request("../outside.glsl").status, "404 Not Found");
        assert_eq!(
            request("https://example.invalid/remote.glsl").status,
            "404 Not Found"
        );
        assert_eq!(state.editor.doc, before);
        assert_eq!(state.version, version);
        std::fs::remove_dir_all(root).unwrap();
    }
}

impl WebCanvasState {
    /// Capture the current MCP mirror under the document lock. Do not infer
    /// selection from the incoming file or ask the browser to reassert it
    /// after the write: a separate client may already have cleared it.
    pub(super) fn file_update_selection(
        &self,
        file_bound_edit: bool,
    ) -> Option<FileUpdateSelection> {
        (file_bound_edit
            && self.mode.allows_local_file_routes()
            && self.current_path.is_some()
            && !self.collab_session_is_active()
            && !self.editor.selection.is_empty())
        .then(|| FileUpdateSelection {
            page: active_page_id(&self.editor).map(str::to_owned),
            selection: self.editor.selection.clone(),
        })
    }

    pub(super) fn refresh_project_images(&mut self) -> std::io::Result<()> {
        self.project_images = Default::default();
        if let Some(path) = self.current_path.as_deref() {
            let loaded = crate::doc_io::project_images::load_project_images(
                &self.editor.doc,
                path,
                self.asset_root.as_deref(),
            )?;
            self.project_images = loaded.images;
        }
        Ok(())
    }
}

pub(super) struct FileUpdateSelection {
    page: Option<String>,
    selection: SelectionState,
}

impl FileUpdateSelection {
    pub(super) fn restore(self, editor: &mut EditorState) {
        // A revision can reorder pages, so compare stable page ids rather
        // than indices. Only ids that actually resolve in that page survive.
        if self.page.as_deref() != active_page_id(editor) {
            return;
        }
        let mut selection = self.selection;
        let mut surviving = std::collections::HashSet::new();
        op_editor_core::walkers::collect_ids(editor.active_children(), &mut surviving);
        selection.set.retain(|id| surviving.contains(id));
        if !selection.set.contains(&selection.anchor) {
            selection.anchor = selection.set.last().cloned().unwrap_or_default();
        }
        editor.selection = selection;
    }
}

fn active_page_id(editor: &EditorState) -> Option<&str> {
    let pages = editor.doc.pages.as_deref()?;
    pages
        .get(
            editor
                .ui
                .active_page_index
                .min(pages.len().saturating_sub(1)),
        )
        .map(|page| page.id.as_str())
}

/// The editor gets bindings with the exact version of the document they
/// belong to. The ordinary (potentially cross-origin) MCP read stays lean.
pub(super) fn document_reply(state: &WebCanvasState, include_project: bool) -> WebReply {
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Snapshot<'a> {
        document: &'a jian_ops_schema::PenDocument,
        version: u64,
        active_page_index: usize,
        preserve_authored_geometry: bool,
        scenario: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        project_images:
            Option<&'a std::collections::BTreeMap<String, jian_ops_schema::node::ImageSrc>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        project_file_name: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pen_file: Option<linked_pen_routes::PenSnapshot<'a>>,
    }

    let project_file_name = include_project
        .then_some(state.current_path.as_deref())
        .flatten()
        .and_then(std::path::Path::file_name)
        .and_then(std::ffi::OsStr::to_str);
    let snapshot = Snapshot {
        document: &state.editor.doc,
        version: state.version,
        active_page_index: state.editor.ui.active_page_index,
        preserve_authored_geometry: state.editor.editor_ui.preserve_authored_geometry,
        scenario: state.editor.editor_ui.scenario.map(|scene| scene.as_str()),
        project_images: if include_project {
            state.project_images.as_map()
        } else {
            None
        },
        project_file_name,
        pen_file: include_project
            .then(|| linked_pen_routes::snapshot(state))
            .flatten(),
    };
    match serde_json::to_string(&snapshot) {
        Ok(body) => WebReply {
            status: "200 OK",
            body,
        },
        Err(error) => WebReply {
            status: "500 Internal Server Error",
            body: crate::mcp_serve::rest_error_body(&error.to_string()),
        },
    }
}

pub(super) fn open_recent_file(body: &str, state: &mut WebCanvasState) -> WebReply {
    // Swapping the open document out from under a live session would leave the
    // peers editing a document this daemon no longer has. Refused for every
    // source once a session exists; a no-op when there is none.
    if let Err(refusal) = state.gate_daemon_mutation(
        op_editor_core::CollabGateAction::ReplaceDocument,
        op_editor_core::CollabEditSource::ExternalSync,
    ) {
        return WebReply {
            status: refusal.http_status(),
            body: serde_json::json!({
                "ok": false,
                "error": refusal.code(),
                "message": refusal.to_string(),
            })
            .to_string(),
        };
    }
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let Some(path_s) = parsed
        .as_ref()
        .and_then(|v| v.get("path"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
    else {
        return WebReply {
            status: "400 Bad Request",
            body: crate::mcp_serve::rest_error_body("Missing path string"),
        };
    };
    if !state
        .editor
        .editor_ui
        .recent_files
        .iter()
        .any(|recent| recent.path == path_s)
    {
        return WebReply {
            status: "404 Not Found",
            body: crate::mcp_serve::rest_error_body("Path is not in recent files"),
        };
    }
    let path = PathBuf::from(&path_s);
    match linked_pen_routes::load_bound_file(&path, state.mode) {
        Ok((mut next, binding)) => {
            preserve_web_canvas_preferences(&state.editor, &mut next);
            set_file_name_display(&mut next, &path);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            next.editor_ui.touch_recent_file(path_s, now);
            state.editor = next;
            if state.current_path.as_ref() != Some(&path) {
                state.asset_root = None;
            }
            state.current_path = Some(path);
            state.pen_binding = binding;
            if let Err(error) = state.refresh_project_images() {
                eprintln!("[open] project images unavailable: {error}");
            }
            state.version += 1;
            WebReply {
                status: "200 OK",
                body: crate::mcp_serve::document_sync_ok(state.version),
            }
        }
        Err(e) => {
            let pruned = state.editor.editor_ui.remove_recent_file(&path_s);
            WebReply {
                status: "400 Bad Request",
                body: serde_json::json!({
                    "ok": false,
                    "pruned": pruned,
                    "error": e.to_string(),
                })
                .to_string(),
            }
        }
    }
}

/// `POST /api/file/unbind`: the browser replaced its document with one the
/// bound file does not hold (Studio Home's fresh page, File > New, a file
/// picked in the browser), so Save must stop writing to that path. After
/// this `POST /api/file/save` answers "no file path is bound" and the
/// browser falls back to a download, and `fileBound` reads `false`.
///
/// Touches neither the document nor the filesystem, so it needs no
/// collaboration gate and is idempotent: an unbound daemon (or an online
/// tenant, which never has a path) answers the same way.
pub(super) fn unbind_current_file(state: &mut WebCanvasState) -> WebReply {
    let unbound = state.current_path.take().is_some();
    state.pen_binding = None;
    state.asset_root = None;
    state.project_images = Default::default();
    if unbound {
        state.editor.editor_ui.file_name_display = None;
    }
    WebReply {
        status: "200 OK",
        body: serde_json::json!({ "ok": true, "unbound": unbound }).to_string(),
    }
}

pub(super) fn preserve_web_canvas_preferences(previous: &EditorState, next: &mut EditorState) {
    let previous_selected_model = previous.chat.selected_model_entry().cloned();
    next.editor_ui.theme_mode = previous.editor_ui.theme_mode;
    next.editor_ui.locale = previous.editor_ui.locale;
    next.editor_ui.recent_files = previous.editor_ui.recent_files.clone();
    // Authentication is a daemon/runtime capability, not document state.
    // Managed sync-reset and recent-file loads rebuild EditorState from the
    // document; preserve both the release gate and the display-only profile so
    // they cannot hide the top-bar login/avatar entry after auth initialized.
    next.editor_ui.account_ui_available = previous.editor_ui.account_ui_available;
    next.editor_ui.account = previous.editor_ui.account.clone();
    next.ui_kits = previous.ui_kits.clone();
    next.theme_presets = previous.theme_presets.clone();
    next.theme_presets_dirty = previous.theme_presets_dirty;
    next.editor_ui.agent_settings = previous.editor_ui.agent_settings.clone();
    next.editor_ui.chat_selected_agent = previous.editor_ui.chat_selected_agent;
    next.chat.discovered_models = previous.chat.discovered_models.clone();
    let _ = next.replace_hosted_model_catalog(previous.editor_ui.hosted_model_routes().to_vec());
    next.rebuild_chat_models();
    if let Some(prev) = previous_selected_model {
        if let Some(idx) = next.chat.available_models.iter().position(|m| {
            m.provider == prev.provider
                && m.value == prev.value
                && m.builtin_provider_id == prev.builtin_provider_id
                && m.hosted_route_id() == prev.hosted_route_id()
        }) {
            next.select_chat_model(idx);
        }
    }
}

#[cfg(test)]
#[path = "doc_routes_hosted_tests.rs"]
mod hosted_tests;

#[cfg(test)]
#[path = "file_update_selection_tests.rs"]
mod file_update_selection_tests;

pub(super) fn set_file_name_display(state: &mut EditorState, path: &std::path::Path) {
    state.editor_ui.file_name_display = path.file_name().map(|n| n.to_string_lossy().into_owned());
}

/// Apply a renderer selection push (`POST /api/mcp/selection`) to the live
/// editor state, mirroring TS `selection.post.ts` + `setSyncSelection`:
/// `selectedIds` must be an array (else 400 with the TS error text); the ids
/// are stored verbatim (TS does no validation — the browser's document is the
/// same synced document, so its ids are normally live here too); a present,
/// non-null `activePageId` switches the active page WHEN the id resolves
/// (documented divergence: TS stores the raw string, Rust keeps a page index
/// so an unknown id is ignored rather than stored). Selection is not part of
/// the document, so no version bump / SSE broadcast happens (TS parity).
pub(super) fn apply_selection_sync(body: &str, state: &mut WebCanvasState) -> WebReply {
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let Some(ids) = parsed
        .as_ref()
        .and_then(|v| v.get("selectedIds"))
        .and_then(|v| v.as_array())
    else {
        return WebReply {
            status: "400 Bad Request",
            body: crate::mcp_serve::rest_error_body("Missing selectedIds array"),
        };
    };
    let node_ids: Vec<op_editor_core::NodeId> = ids
        .iter()
        .filter_map(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(op_editor_core::NodeId::new)
        .collect();
    let editor = &mut state.editor;
    if let Some(page_id) = parsed
        .as_ref()
        .and_then(|v| v.get("activePageId"))
        .and_then(|v| v.as_str())
    {
        let index = editor
            .doc
            .pages
            .as_ref()
            .and_then(|pages| pages.iter().position(|p| p.id == page_id));
        if let Some(index) = index {
            let _ = editor.set_active_page(index);
        }
    }
    // Switching the page clears selection. A coalesced renderer update
    // carries the new page's selection and must apply it after that reset.
    editor.selection.anchor = node_ids
        .last()
        .cloned()
        .unwrap_or(op_editor_core::NodeId::NONE);
    editor.selection.set = node_ids;
    WebReply {
        status: "200 OK",
        body: r#"{"ok":true}"#.to_string(),
    }
}
