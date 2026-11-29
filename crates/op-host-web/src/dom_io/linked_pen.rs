//! The chooser lists entries supplied by the already authorized daemon.
//! Browser File.name is never interpreted as an OS path or a file grant.

use std::rc::Rc;

use op_editor_core::editor_ui_state::left_assets::LinkedLibraryPickRequest as Pick;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

use crate::file_actions::{self, SavePayloadTarget};
use crate::live_sync::post_json_with_status;
use crate::live_sync_glue::{acknowledge_pen_stage, daemon_pen_picker_version};
use crate::repaint_ctx::RepaintContext;
use crate::widget_host::WebPenSnapshot;

use super::InnerRc;

const OPTIONS: &str = "/api/file/pen-libraries/options";
const STAGE: &str = "/api/file/pen-libraries/stage";

#[wasm_bindgen(module = "/src/dom_io/linked_pen_picker.js")]
extern "C" {
    #[wasm_bindgen(js_name = pickPenLibrary)]
    fn pick_pen_library(title: &str, files: &str, action: &str) -> js_sys::Promise;
}

#[derive(Deserialize)]
struct Choices {
    ticket: String,
    files: Vec<String>,
}

struct StageReply {
    version: u64,
    pen_file: WebPenSnapshot,
}

impl StageReply {
    fn decode(body: &str) -> Option<Self> {
        let mut reply: serde_json::Value = serde_json::from_str(body).ok()?;
        let version = reply.get("version")?.as_u64()?;
        let pen_file = WebPenSnapshot::decode(reply.get_mut("penFile")?.take())?;
        Some(Self { version, pen_file })
    }
}

pub(crate) fn drain_pending_web_pen_pick<C: RepaintContext + 'static>(inner: &InnerRc<C>) {
    let Some(pick) = inner.borrow_mut().host_mut().begin_web_pen_pick() else {
        return;
    };
    let scope = pick.scope();
    let identity = (scope.document_epoch, scope.generation);
    let Some(version) = daemon_pen_picker_version(identity) else {
        finish(
            inner,
            &pick,
            Some("The file is syncing. Open the Pen library picker again in a moment."),
        );
        return;
    };
    let alias = match &pick {
        Pick::Add(_) => None,
        Pick::Locate(library) => Some(library.alias.as_str()),
    };
    let body = serde_json::json!({ "baseVersion": version, "missingAlias": alias }).to_string();
    let url = format!("{}{OPTIONS}", crate::daemon_base::daemon_base());
    let reply_inner = inner.clone();
    let reply_pick = pick.clone();
    let received = Rc::new(move |status, body: String| {
        let choices = (status == 200)
            .then(|| serde_json::from_str::<Choices>(&body).ok())
            .flatten();
        match choices {
            Some(choices)
                if !choices.files.is_empty()
                    && reply_inner
                        .borrow()
                        .host()
                        .web_pen_pick_is_current(&reply_pick) =>
            {
                show_picker(reply_inner.clone(), reply_pick.clone(), version, choices);
            }
            Some(choices) if choices.files.is_empty() => finish(
                &reply_inner,
                &reply_pick,
                Some("No selectable .lib.pen files were found in the consumer folder."),
            ),
            _ => finish(
                &reply_inner,
                &reply_pick,
                Some(&response_message(
                    &body,
                    "The Pen library picker is unavailable.",
                )),
            ),
        }
    });
    if !post_json_with_status(&url, &body, received) {
        finish(inner, &pick, Some("The Pen library picker is unavailable."));
    }
}

fn show_picker<C: RepaintContext + 'static>(
    inner: InnerRc<C>,
    pick: Pick,
    version: u64,
    choices: Choices,
) {
    let files = serde_json::to_string(&choices.files).expect("string list");
    let (title, action) = match &pick {
        Pick::Add(_) => ("Add linked Pen library".to_owned(), "Add library"),
        Pick::Locate(library) => (
            format!(
                "Locate {}",
                op_editor_ui::widgets::left_assets_panel::linked_library_file_name(
                    &library.relative_uri
                )
            ),
            "Use this library",
        ),
    };
    wasm_bindgen_futures::spawn_local(async move {
        match wasm_bindgen_futures::JsFuture::from(pick_pen_library(&title, &files, action)).await {
            Ok(selected) if selected.is_null() => finish(&inner, &pick, None),
            Ok(selected) => {
                let Some(index) = selected
                    .as_f64()
                    .map(|index| index as usize)
                    .filter(|index| *index < choices.files.len())
                else {
                    finish(&inner, &pick, None);
                    return;
                };
                stage(&inner, pick, version, &choices.ticket, index);
            }
            Err(_) => finish(
                &inner,
                &pick,
                Some("Could not open the Pen library picker."),
            ),
        }
    });
}

fn stage<C: RepaintContext + 'static>(
    inner: &InnerRc<C>,
    pick: Pick,
    version: u64,
    ticket: &str,
    index: usize,
) {
    let scope = pick.scope();
    let identity = (scope.document_epoch, scope.generation);
    let body = {
        let b = inner.borrow();
        if !b.host().web_pen_pick_is_current(&pick)
            || daemon_pen_picker_version(identity) != Some(version)
        {
            drop(b);
            finish(
                inner,
                &pick,
                Some("The file changed. Open the Pen library picker again."),
            );
            return;
        }
        file_actions::serialize_save_payload(
            b.host().editor_state(),
            SavePayloadTarget::Daemon {
                base_version: version,
            },
        )
    };
    let Ok(mut body) = body else {
        finish(
            inner,
            &pick,
            Some("Could not read the current Pen editor draft."),
        );
        return;
    };
    let ticket = serde_json::to_string(ticket).expect("string ticket");
    body.pop();
    body.push_str(&format!(r#","ticket":{ticket},"index":{index}}}"#));
    let response_inner = inner.clone();
    let response_pick = pick.clone();
    let received = Rc::new(move |status, body: String| {
        let reply = (status == 200).then(|| StageReply::decode(&body)).flatten();
        if let Some(reply) = reply {
            let mut b = response_inner.borrow_mut();
            // The server already accepted the stage. Preserve newer local
            // canvas edits, but never mount it on a replacement document.
            if b.host().web_pen_binding_id() == Some(reply.pen_file.binding_id.as_str())
                && acknowledge_pen_stage(identity, version, reply.version)
            {
                b.host_mut().mount_web_pen(Some(reply.pen_file));
                let _ = b.repaint();
                return;
            }
        }
        finish(
            &response_inner,
            &response_pick,
            Some(&response_message(
                &body,
                "The file changed. Open the Pen library picker again.",
            )),
        );
    });
    let url = format!("{}{STAGE}", crate::daemon_base::daemon_base());
    if !post_json_with_status(&url, &body, received) {
        finish(
            inner,
            &pick,
            Some("Could not link the selected Pen library."),
        );
    }
}

fn response_message(body: &str, fallback: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            value["error"]
                .as_str()
                .filter(|s| *s != "version-conflict")
                .map(str::to_owned)
        })
        .unwrap_or_else(|| fallback.to_owned())
}

fn finish<C: RepaintContext>(inner: &InnerRc<C>, pick: &Pick, message: Option<&str>) {
    let mut b = inner.borrow_mut();
    let current = b.host().web_pen_pick_is_current(pick);
    b.host_mut().finish_web_pen_pick(pick);
    if let Some(message) = message.filter(|_| current) {
        b.host_mut().note_web_pen(message);
        let _ = b.repaint();
    }
}
