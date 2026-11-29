//! IndexedDB sidecar for browser-local library review, never document storage.

use op_editor_core::{
    comments::CanvasComment, BundledCommentStatus, BundledLibraryId, EditorState,
    MAX_BUNDLED_COMMENT_FILE_BYTES,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const LIBRARY: BundledLibraryId = BundledLibraryId::Starter;
const KEY: &str = "openpencil-starter";
const VERSION: u32 = 1;

#[wasm_bindgen(module = "/src/web_bundled_comments.js")]
extern "C" {
    #[wasm_bindgen(js_name = readBundledComments)]
    fn read() -> js_sys::Promise;
    #[wasm_bindgen(js_name = saveBundledComments)]
    fn save(expected: &JsValue, value: &str) -> js_sys::Promise;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u32,
    library: String,
    threads: Vec<CanvasComment>,
}

#[derive(Serialize)]
struct WriteEnvelope<'a> {
    version: u32,
    library: &'static str,
    threads: &'a [CanvasComment],
}

fn decode(value: Option<&str>) -> Option<Vec<CanvasComment>> {
    let Some(value) = value else {
        return Some(Vec::new());
    };
    if value.len() > MAX_BUNDLED_COMMENT_FILE_BYTES {
        return None;
    }
    let envelope: Envelope = serde_json::from_str(value).ok()?;
    (envelope.version == VERSION && envelope.library == KEY).then_some(envelope.threads)
}

fn encode(state: &EditorState) -> Option<String> {
    let candidate = serde_json::to_string(&WriteEnvelope {
        version: VERSION,
        library: KEY,
        threads: state.review_comments(),
    })
    .ok()?;
    (candidate.len() <= MAX_BUNDLED_COMMENT_FILE_BYTES).then_some(candidate)
}

#[derive(Default)]
pub(crate) struct Binding {
    // None until successfully validated. Some(None) is confirmed absent.
    baseline: Option<Option<String>>,
    busy: bool,
}

pub(crate) enum Operation {
    Load,
    Save {
        expected: Option<String>,
        value: String,
    },
}

pub(crate) enum Completion {
    Loaded(Result<Option<String>, JsValue>),
    Saved { value: String, committed: bool },
}

impl Operation {
    pub(crate) async fn run(self) -> Completion {
        match self {
            Self::Load => Completion::Loaded(JsFuture::from(read()).await.and_then(|raw| {
                if raw.is_null() {
                    Ok(None)
                } else {
                    raw.as_string().map(Some).ok_or(raw)
                }
            })),
            Self::Save { expected, value } => {
                let expected = expected.as_deref().map_or(JsValue::NULL, JsValue::from_str);
                let committed = JsFuture::from(save(&expected, &value))
                    .await
                    .is_ok_and(|result| result.as_bool() == Some(true));
                Completion::Saved { value, committed }
            }
        }
    }
}

impl Binding {
    pub(crate) fn next(&mut self, state: &mut EditorState) -> Option<Operation> {
        if self.busy || state.bundled_library_id() != Some(LIBRARY) {
            return None;
        }
        let retry = state.take_bundled_comment_refresh();
        let status = state.bundled_comment_status();
        let operation = match status {
            Some(status) if status.has_unsaved_edits() => {
                if status != BundledCommentStatus::PendingSave && !retry {
                    return None;
                }
                let Some((expected, value)) = self.baseline.clone().zip(encode(state)) else {
                    state.acknowledge_bundled_comment_save(LIBRARY, false);
                    return None;
                };
                Operation::Save { expected, value }
            }
            None => Operation::Load,
            _ if retry => Operation::Load,
            _ => return None,
        };
        self.busy = true;
        Some(operation)
    }

    pub(crate) fn finish(&mut self, state: &mut EditorState, completion: Completion) {
        self.busy = false;
        if state.bundled_library_id() != Some(LIBRARY) {
            return;
        }
        match completion {
            Completion::Loaded(result) => {
                if state
                    .bundled_comment_status()
                    .is_some_and(BundledCommentStatus::has_unsaved_edits)
                {
                    // Refresh raced a local edit. Keep its original baseline;
                    // the atomic write must still compare against that version.
                    return;
                }
                self.baseline = None;
                if let Ok(raw) = result {
                    if let Some(threads) = decode(raw.as_deref()) {
                        if state.install_bundled_comments(LIBRARY, threads).is_ok() {
                            self.baseline = Some(raw);
                            return;
                        }
                    }
                }
                state.bundled_comment_load_failed(LIBRARY);
            }
            Completion::Saved { value, committed } => {
                if committed {
                    let current = encode(state).as_deref() == Some(value.as_str());
                    self.baseline = Some(Some(value));
                    // Edits made while this write was in flight stay pending
                    // and are sent against the newly acknowledged baseline.
                    if current {
                        state.acknowledge_bundled_comment_save(LIBRARY, true);
                    }
                } else {
                    state.acknowledge_bundled_comment_save(LIBRARY, false);
                }
            }
        }
    }
}
