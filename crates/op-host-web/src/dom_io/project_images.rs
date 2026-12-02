//! A browser-opened file grants only its own bytes. The project-folder picker
//! supplies a separate, read-only FileList. No URL or daemon path is inferred.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};

use op_editor_core::editor_toast::EditorToastLevel;
use op_editor_core::project_images::{
    relative_image_sources, resolve_relative_path, ProjectImageBuilder,
};
use op_editor_core::EditorState;
use wasm_bindgen_futures::{spawn_local, JsFuture};

use super::browser_files::{html_project_file_path, open_project_folder_picker};
use super::{InnerRc, RepaintContext};

thread_local! {
    static LINK_GENERATION: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn link_project_assets<C: RepaintContext + 'static>(inner: &InnerRc<C>) {
    let (name, epoch, generation, referenced) = {
        let ctx = inner.borrow();
        let host = ctx.host();
        let state = host.editor_state();
        (
            state.editor_ui.file_name_display.clone(),
            host.document_epoch(),
            state.document_generation(),
            relative_image_sources(&state.doc),
        )
    };
    if referenced.is_empty() {
        notify(inner, "projectAssets.none");
        return;
    }
    let Some(name) = name else {
        notify(inner, "projectAssets.openFirst");
        return;
    };
    let request = LINK_GENERATION.with(|latest| {
        latest.set(latest.get().wrapping_add(1));
        latest.get()
    });
    let inner = inner.clone();
    let is_current = move |ctx: &C| {
        LINK_GENERATION.with(Cell::get) == request
            && ctx.host().document_epoch() == epoch
            && ctx.host().editor_state().document_generation() == generation
    };
    open_project_folder_picker(Box::new(move |files| {
        spawn_local(async move {
            if !is_current(&inner.borrow()) {
                return;
            }
            let plan = match match_project_files(files, &name, &referenced) {
                Ok(plan) => plan,
                Err(key) => {
                    notify(&inner, key);
                    return;
                }
            };
            let mut images = ProjectImageBuilder::default();
            for (source, file) in plan {
                if !is_current(&inner.borrow()) {
                    return;
                }
                let limit = images.byte_limit();
                if limit == 0 {
                    break;
                }
                let size = file.size();
                if size <= 0.0 || size > limit as f64 {
                    continue;
                }
                if let Ok(value) = JsFuture::from(file.array_buffer()).await {
                    if let Some(bytes) = super::js_bytes(&value) {
                        images.insert_bytes(source, &bytes);
                    }
                }
            }
            let mut ctx = inner.borrow_mut();
            if !is_current(&ctx) {
                return;
            }
            let images = images.finish();
            let key = if images.len() < referenced.len() {
                "projectAssets.unresolved"
            } else {
                "projectAssets.linked"
            };
            let host = ctx.host_mut();
            host.editor_state_mut().project_images = images;
            note(host.editor_state_mut(), key);
            host.mark_editor_state_dirty();
            let _ = ctx.repaint();
        });
    }));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FolderMatchError {
    MissingDocument,
    AmbiguousDocument,
}

fn match_project_files(
    files: Vec<web_sys::File>,
    name: &str,
    referenced: &BTreeSet<String>,
) -> Result<Vec<(String, web_sys::File)>, &'static str> {
    let paths = files.iter().map(html_project_file_path).collect::<Vec<_>>();
    let plan = file_plan(&paths, name, referenced, nfc).map_err(|error| match error {
        FolderMatchError::MissingDocument => "projectAssets.wrongFolder",
        FolderMatchError::AmbiguousDocument => "projectAssets.ambiguous",
    })?;
    Ok(plan
        .into_iter()
        .map(|(source, index)| (source, files[index].clone()))
        .collect())
}

fn nfc(s: &str) -> String {
    js_sys::JsString::from(s).normalize("NFC").into()
}

/// The first component of webkitRelativePath is the picker grant's folder
/// name, not a path component the document can climb into. Normal files
/// without a relative path (single-file picker) can never form a grant.
fn file_plan(
    paths: &[String],
    document_name: &str,
    referenced: &BTreeSet<String>,
    normalize_name: impl Fn(&str) -> String,
) -> Result<Vec<(String, usize)>, FolderMatchError> {
    let name = normalize_name(document_name);
    let mut entries = paths.iter().enumerate().filter_map(|(i, path)| {
        let (root, relative) = path.split_once('/')?;
        (!root.is_empty() && !relative.is_empty()).then_some((i, root, relative))
    });
    let docs = entries.clone().filter(|(_, _, path)| {
        path.rsplit('/')
            .next()
            .is_some_and(|file| normalize_name(file) == name)
    });
    let mut docs = docs.take(2);
    let (_, root, document_path) = docs.next().ok_or(FolderMatchError::MissingDocument)?;
    if docs.next().is_some() {
        return Err(FolderMatchError::AmbiguousDocument);
    }
    let doc = document_path.split('/').collect::<Vec<_>>();
    let mut by_path = HashMap::new();
    for (index, _, path) in entries.by_ref().filter(|(_, prefix, _)| *prefix == root) {
        by_path
            .entry(normalize_name(path))
            .and_modify(|entry| *entry = None)
            .or_insert(Some(index));
    }
    Ok(referenced
        .iter()
        .filter_map(|source| {
            let parts = resolve_relative_path(&doc, source)?;
            let index = (*by_path.get(&normalize_name(&parts.join("/")))?)?;
            Some((source.clone(), index))
        })
        .collect())
}

pub(crate) fn note_link_project_assets(state: &mut EditorState) {
    note(state, "projectAssets.linkHint");
}

fn notify<C: RepaintContext + 'static>(inner: &InnerRc<C>, key: &'static str) {
    let mut ctx = inner.borrow_mut();
    let host = ctx.host_mut();
    note(host.editor_state_mut(), key);
    host.mark_editor_state_dirty();
    let _ = ctx.repaint();
}

fn note(state: &mut EditorState, key: &'static str) {
    let level = if key == "projectAssets.linked" {
        EditorToastLevel::Info
    } else {
        EditorToastLevel::Warn
    };
    state
        .editor_ui
        .show_toast(key, Vec::new(), level, crate::listener::now_ms_perf());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_in_the_picked_project_are_matched() {
        let paths = [
            "project/board/design.pen",
            "project/board/images/红.png",
            "project/shared/café.png",
            "other/private.png",
        ]
        .map(str::to_owned);
        let references = [
            "images/红.png",
            "../shared/caf%C3%A9.png",
            "../../other/private.png",
            "missing.png",
            "/private.png",
        ]
        .map(str::to_owned)
        .into();
        assert_eq!(
            file_plan(&paths, "design.pen", &references, str::to_owned).unwrap(),
            vec![
                ("../shared/caf%C3%A9.png".to_owned(), 2),
                ("images/红.png".to_owned(), 1)
            ]
        );
        assert_eq!(
            file_plan(
                &["design.pen".into()],
                "design.pen",
                &references,
                str::to_owned
            ),
            Err(FolderMatchError::MissingDocument),
        );
        assert_eq!(
            file_plan(
                &["project/a/design.pen".into(), "project/b/design.pen".into()],
                "design.pen",
                &references,
                str::to_owned,
            ),
            Err(FolderMatchError::AmbiguousDocument),
        );
    }
}
