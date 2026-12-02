//! Chat-attachment file picker — the rfd-backed host half.
//!
//! The headless attachment helpers (base64, temp-file spill, prompt
//! building, the Claude image-Read flow) live in
//! [`op_host_services::chat_attachment`]; this module keeps only the
//! native file picker that stages a chosen image on the chat state.

use std::{fs, io::Read, path::Path, sync::Arc};

use op_editor_core::chat::composer_mentions::ChatDocumentFile;
use op_editor_core::chat::{ChatAttachment, MAX_ATTACHMENTS, MAX_ATTACHMENT_BYTES};
use op_editor_core::editor_toast::EditorToastLevel;
use op_host_native::WidgetHostNative;
use op_host_services::chat_attachment::media_type_for_path;

use crate::DesktopApp;

pub(crate) fn sync_mention_sources(app: &mut DesktopApp) {
    let documents: Vec<_> = app
        .chat_document_bindings()
        .filter_map(|(id, path)| {
            Some(ChatDocumentFile {
                id,
                name: path.file_name()?.to_string_lossy().into_owned(),
            })
        })
        .collect();
    #[cfg(target_os = "macos")]
    let document_fonts = app.browser_document_families();
    let sources = &mut app.host.editor_state_mut().editor_ui.chat_mention_sources;
    sources.attach_file = true;
    #[cfg(target_os = "macos")]
    {
        sources.document_fonts = document_fonts;
    }
    if sources.documents.as_deref() != Some(&documents) {
        sources.documents = Some(Arc::new(documents));
    }
    if sources.bundled_skills.is_none() {
        sources.bundled_skills = Some(Arc::clone(
            op_host_services::chat_turn_context::bundled_catalog(),
        ));
    }
    if sources.installed_skills.is_none() {
        sources.installed_skills = Some(crate::chat_mentions::installed_skill_metadata());
    }
    crate::chat_project_context::sync_sources(app);
}

/// Drain `chat.pending_attachment_pick` (raised by the attach
/// button): open a native image picker and stage the chosen files on
/// `chat.pending_attachments`. Returns true when an attachment was
/// added (the caller redraws).
pub fn drain_attachment_pick(app: &mut DesktopApp) -> bool {
    let chat = &mut app.host.editor_state_mut().chat;
    if std::mem::take(&mut chat.pending_chat_project_folder_pick) {
        return crate::chat_project_context::choose_folder(app);
    }
    if let Some(id) = chat.pending_chat_project_file.take() {
        return stage_project_attachment(app, id);
    }
    if let Some(id) = chat.pending_chat_document_file.take() {
        let path = app
            .chat_document_bindings()
            .find(|(key, _)| *key == id)
            .map(|(_, path)| path.to_path_buf());
        return path.is_some_and(|path| stage_files(&mut app.host, [path.as_path()]));
    }
    let any_file = std::mem::take(&mut chat.pending_any_attachment_pick);
    if !std::mem::take(&mut chat.pending_attachment_pick) {
        return false;
    }
    let dialog = rfd::FileDialog::new();
    let dialog = if any_file {
        dialog
    } else {
        dialog.add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "svg"])
    };
    let Some(paths) = dialog.pick_files() else {
        return false;
    };
    stage_files(&mut app.host, paths.iter().map(|path| path.as_path()))
}

fn stage_project_attachment(app: &mut DesktopApp, id: u32) -> bool {
    if app.host.editor_state().chat.pending_attachments.len() >= MAX_ATTACHMENTS {
        return false;
    }
    let attachment = (|| {
        let binding = crate::chat_project_context::Binding::active(app)?;
        app.chat_project.read_selected(&binding, id, |name, file| {
            Some(attachment_for_path(Path::new(name), read_attachment(file)?))
        })
    })();
    if let Some(attachment) = attachment {
        app.host.editor_state_mut().chat.add_attachment(attachment)
    } else {
        let now = app.host.now_ms();
        app.host.editor_state_mut().editor_ui.show_toast(
            "Project file changed or is no longer available. Type @ to refresh.",
            Vec::new(),
            EditorToastLevel::Warn,
            now,
        );
        true
    }
}

fn stage_files<'a>(host: &mut WidgetHostNative, paths: impl IntoIterator<Item = &'a Path>) -> bool {
    let mut added = false;
    for path in paths {
        if host.editor_state().chat.pending_attachments.len() >= MAX_ATTACHMENTS {
            break;
        }
        added |= stage_attachment(host, path);
    }
    added
}

fn stage_attachment(host: &mut WidgetHostNative, path: &Path) -> bool {
    // Reject an oversized file before reading it fully into memory.
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() > MAX_ATTACHMENT_BYTES as u64 {
        return false;
    }
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let Some(data) = read_attachment(&file) else {
        return false;
    };
    host.editor_state_mut()
        .chat
        .add_attachment(attachment_for_path(path, data))
}

pub(super) fn read_attachment(file: &fs::File) -> Option<Vec<u8>> {
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_ATTACHMENT_BYTES as u64 {
        return None;
    }
    let mut data = Vec::new();
    file.take(MAX_ATTACHMENT_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() <= MAX_ATTACHMENT_BYTES).then_some(data)
}

pub(super) fn attachment_for_path(path: &Path, data: Vec<u8>) -> ChatAttachment {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("attachment")
        .to_string();
    let media_type = media_type_for_path(path);
    ChatAttachment {
        name,
        media_type,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_the_chosen_saved_document_bytes() {
        let scratch = tempfile::tempdir().unwrap();
        let file = scratch.path().join("synthetic.op");
        let bytes = br#"{"version":"1.0.0","pages":[]}"#;
        fs::write(&file, bytes).unwrap();
        let mut host = WidgetHostNative::new();
        assert!(stage_attachment(&mut host, &file));
        let [attachment] = host.editor_state().chat.pending_attachments.as_slice() else {
            panic!("exactly one attachment");
        };
        assert_eq!(attachment.name, "synthetic.op");
        assert_eq!(attachment.media_type, "application/json");
        assert_eq!(attachment.data.as_slice(), bytes);
    }

    #[test]
    fn batch_images_skip_unreadable_and_oversized_files_and_keep_the_count_cap() {
        let root = std::env::temp_dir().join(format!("op-reference-batch-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let large = root.join("large.png");
        fs::File::create(&large)
            .unwrap()
            .set_len(MAX_ATTACHMENT_BYTES as u64 + 1)
            .unwrap();
        let mut paths = vec![root.join("missing.png"), large];
        for i in 0..MAX_ATTACHMENTS + 1 {
            let path = root.join(format!("image-{i}.png"));
            fs::write(&path, [1, 2, 3]).unwrap();
            paths.push(path);
        }
        let mut host = WidgetHostNative::new();
        assert!(stage_files(&mut host, paths.iter().map(|p| p.as_path())));
        let attachments = &host.editor_state().chat.pending_attachments;
        assert_eq!(attachments.len(), MAX_ATTACHMENTS);
        assert_eq!(attachments[0].name, "image-0.png");
        assert_eq!(attachments[3].name, "image-3.png");
        assert!(!stage_files(&mut host, paths.iter().map(|p| p.as_path())));
        fs::remove_dir_all(root).unwrap();
    }
}
