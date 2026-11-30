//! Native Pen file binding for the managed, loopback Web editor. The browser
//! never supplies a filesystem path: the launcher binds the consumer and a
//! one-use grant selects a file actually found under its directory.

use std::path::Path;
#[cfg(unix)]
use std::time::Instant;

use op_pen_loader::payload::linked_pen::LinkedPenCanvasSnapshot;
use serde::Serialize;

use crate::doc_io::linked_pen::{self, LinkedPenSession, LinkedPenSessionError};
use crate::mcp_serve::HttpRequest;

use super::*;

pub(super) const OPTIONS: &str = "/api/file/pen-libraries/options";
pub(super) const STAGE: &str = "/api/file/pen-libraries/stage";

pub(super) struct BoundPenFile {
    consumer: PathBuf,
    binding_id: String,
    pub(super) session: Option<LinkedPenSession>,
    #[cfg(unix)]
    choices: Option<Choices>,
}

impl BoundPenFile {
    pub(super) fn is_path_current(&self, path: &Path) -> bool {
        path.canonicalize()
            .is_ok_and(|current| current == self.consumer)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PenSnapshot<'a> {
    binding_id: &'a str,
    picker: bool,
    pending_save: bool,
    native_save: bool,
    canvas: Option<LinkedPenCanvasSnapshot>,
}

#[cfg(unix)]
struct Choices {
    ticket: String,
    version: u64,
    expires: Instant,
    missing_alias: Option<String>,
    files: Vec<String>,
}

pub(super) fn load_bound_file(
    path: &Path,
    mode: ServeMode,
) -> Result<(EditorState, Option<BoundPenFile>)> {
    if matches!(mode, ServeMode::Managed) {
        let opened = linked_pen::open_managed_consumer(path, op_editor_core::Locale::EnUs)
            .map_err(|error| WebCanvasError::Document(error.to_string()))?;
        if let Some((consumer, linked)) = opened {
            let (editor, session) = match linked {
                Some((editor, session)) => (editor, Some(session)),
                None => (crate::mcp_serve::load_editor_state(path)?, None),
            };
            return Ok((
                editor,
                Some(BoundPenFile {
                    consumer,
                    binding_id: serve_options::random_token(),
                    session,
                    #[cfg(unix)]
                    choices: None,
                }),
            ));
        }
    }
    Ok((crate::mcp_serve::load_editor_state(path)?, None))
}

pub(super) fn snapshot(state: &WebCanvasState) -> Option<PenSnapshot<'_>> {
    if !matches!(state.mode, ServeMode::Managed) {
        return None;
    }
    let bound = state.pen_binding.as_ref()?;
    let session = bound.session.as_ref();
    Some(PenSnapshot {
        binding_id: &bound.binding_id,
        picker: cfg!(unix) && !state.collab_session_is_active(),
        pending_save: session.is_some_and(LinkedPenSession::has_pending_library_links),
        native_save: session.is_some(),
        canvas: session
            .filter(|s| s.has_external_libraries())
            .map(LinkedPenSession::canvas_snapshot),
    })
}

pub(super) fn is_picker_request(req: &HttpRequest) -> bool {
    matches!(req.path.as_str(), OPTIONS | STAGE)
}

pub(super) fn request_allowed(req: &HttpRequest, mode: ServeMode, origins: &[String]) -> bool {
    matches!(mode, ServeMode::Managed) && origin_guard::project_snapshot_allowed(req, true, origins)
}

pub(super) fn forbidden() -> WebReply {
    error_reply(
        "403 Forbidden",
        "Linked Pen files require an authorized, file-bound OpenPencil Web editor.",
    )
}

pub(super) fn handle_picker(req: &HttpRequest, state: &mut WebCanvasState) -> WebReply {
    if req.method != "POST" || !origin_guard::content_type_is_json(req.content_type.as_deref()) {
        return error_reply(
            "400 Bad Request",
            "Expected a JSON library selection request.",
        );
    }
    if state.pen_binding.is_none() {
        return forbidden();
    }
    if state.collab_session_is_active() {
        return error_reply(
            "409 Conflict",
            "Leave the live session before linking a Pen library.",
        );
    }
    #[cfg(unix)]
    {
        match req.path.as_str() {
            OPTIONS => picker_options(&req.body, state),
            STAGE => pick_and_stage(&req.body, state),
            _ => unreachable!("checked by the route dispatch"),
        }
    }
    #[cfg(not(unix))]
    error_reply(
        "400 Bad Request",
        "Bound library selection is unavailable on this daemon.",
    )
}

#[cfg(unix)]
fn picker_options(body: &str, state: &mut WebCanvasState) -> WebReply {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Options {
        base_version: u64,
        missing_alias: Option<String>,
    }
    let Ok(options) = serde_json::from_str::<Options>(body) else {
        return error_reply("400 Bad Request", "Invalid Pen library request.");
    };
    if options.base_version != state.version {
        return version_conflict_reply(state.version);
    }
    let bound = state.pen_binding.as_mut().expect("checked by the route");
    if let Some(alias) = options.missing_alias.as_ref() {
        if !bound.session.as_ref().is_some_and(|session| {
            session
                .library_catalogue()
                .iter()
                .any(|row| &row.alias == alias && !row.available)
        }) {
            return error_reply("409 Conflict", "That Pen library is no longer missing.");
        }
    }
    if !bound.is_path_current(&bound.consumer) {
        return error_reply(
            "409 Conflict",
            "Reopen the Pen consumer before linking a library.",
        );
    }
    let Ok(mut files) = linked_pen::selectable_libraries(&bound.consumer) else {
        return error_reply(
            "400 Bad Request",
            "Could not list Pen libraries in the consumer folder.",
        );
    };
    let root = bound
        .consumer
        .parent()
        .expect("canonical consumer has a parent");
    if let Some(session) = &bound.session {
        let original_uri = session
            .library_catalogue()
            .into_iter()
            .find(|row| Some(&row.alias) == options.missing_alias.as_ref())
            .map(|row| row.relative_uri);
        // A missing file may have been restored at its declared URI.
        files.retain(|file| {
            original_uri
                .as_deref()
                .map(|uri| uri.trim_start_matches("./"))
                == Some(file.as_str())
                || !session.protects_library_target(&root.join(file))
        });
    }
    let ticket = serve_options::random_token();
    let reply = json_reply(serde_json::json!({ "ticket": ticket, "files": files }));
    bound.choices = Some(Choices {
        ticket,
        version: state.version,
        expires: Instant::now() + std::time::Duration::from_secs(120),
        missing_alias: options.missing_alias,
        files,
    });
    reply
}

#[cfg(unix)]
fn pick_and_stage(body: &str, state: &mut WebCanvasState) -> WebReply {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Pick {
        base_version: u64,
        ticket: String,
        index: usize,
        document: Box<serde_json::value::RawValue>,
        #[serde(rename = "activePageIndex")]
        _active_page_index: Option<usize>,
    }
    let Ok(pick) = serde_json::from_str::<Pick>(body) else {
        return error_reply("400 Bad Request", "Invalid Pen library selection.");
    };
    if pick.base_version != state.version {
        return version_conflict_reply(state.version);
    }
    let bound = state.pen_binding.as_mut().expect("checked by the route");
    let Some(choices) = bound.choices.as_ref().filter(|choices| {
        choices.ticket == pick.ticket
            && choices.version == state.version
            && choices.expires > Instant::now()
    }) else {
        return error_reply(
            "409 Conflict",
            "The Pen library picker expired. Open it again.",
        );
    };
    let Some(relative) = choices.files.get(pick.index) else {
        return error_reply(
            "400 Bad Request",
            "Select a library from the offered files.",
        );
    };
    let root = bound
        .consumer
        .parent()
        .expect("canonical consumer has a parent");
    let source = root.join(relative);
    if !bound.is_path_current(&bound.consumer)
        || source.canonicalize().as_deref().ok() != Some(source.as_path())
    {
        return error_reply(
            "409 Conflict",
            "A selected Pen file moved. Reopen the library picker.",
        );
    }
    let choices = bound
        .choices
        .take()
        .expect("the matching grant is still present");
    let Ok((doc, _)) = export_routes::load_save_document(Some(pick.document.get())) else {
        return error_reply(
            "400 Bad Request",
            "Could not read the current Pen editor draft.",
        );
    };
    let mut draft = EditorState::from_document(doc);
    draft
        .ui
        .variables
        .active_theme
        .clone_from(&state.editor.ui.variables.active_theme);
    let result = if let Some(alias) = choices.missing_alias {
        let Some(session) = &bound.session else {
            return error_reply(
                "409 Conflict",
                "That Pen library is no longer available to locate.",
            );
        };
        linked_pen::stage_library_relocation(&bound.consumer, &alias, &source, &draft, session)
    } else {
        linked_pen::stage_library_link(&bound.consumer, &source, &draft, bound.session.as_ref())
    };
    match result {
        Ok(session) => {
            bound.session = Some(session);
            state.version += 1;
            json_reply(serde_json::json!({ "version": state.version, "penFile": snapshot(state) }))
        }
        Err(error) => session_error_reply(error),
    }
}

pub(super) fn session_error_reply(error: LinkedPenSessionError) -> WebReply {
    use LinkedPenSessionError as E;
    // Native errors can include absolute paths. The Web binding exposes
    // only these actionable, path-free descriptions.
    match error {
        E::ExternalChange(_) => error_reply(
            "409 Conflict",
            "The Pen consumer changed on disk. Reopen it before saving or linking.",
        ),
        E::ConsumerEdited(_) => error_reply(
            "400 Bad Request",
            "Undo edits or reopen the original native Pen consumer before linking its first library.",
        ),
        E::LibraryAlreadyLinked(_) => error_reply("400 Bad Request", "This Pen library is already linked."),
        E::LibraryTarget(_) => error_reply("403 Forbidden", "A Pen source library cannot be overwritten here."),
        E::SessionRequired(_) => forbidden(),
        E::UnsupportedEdit
        | E::SaveAsUnsupported
        | E::NativeCopyTarget(_)
        | E::NativeCopyDependency { .. }
        | E::InsertionProjection { .. }
        | E::Edit(_) => {
            error_reply("400 Bad Request", &error.to_string())
        }
        _ => error_reply(
            "400 Bad Request",
            "Could not use the selected Pen file. Check that it is a valid local .lib.pen file and the pending edits are supported.",
        ),
    }
}

#[cfg(unix)]
fn json_reply(body: serde_json::Value) -> WebReply {
    WebReply {
        status: "200 OK",
        body: body.to_string(),
    }
}

fn error_reply(status: &'static str, message: &str) -> WebReply {
    WebReply {
        status,
        body: serde_json::json!({ "ok": false, "error": message, "linkedPen": true }).to_string(),
    }
}

#[cfg(test)]
#[path = "linked_pen_routes_tests.rs"]
mod tests;
