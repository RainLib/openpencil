//! Desktop project-folder grants for external document images.

use std::path::Path;

use op_editor_core::editor_toast::EditorToastLevel;
use op_editor_core::EditorState;
use op_host_native::WidgetHostNative;
use op_host_services::doc_io::project_images::load_project_images;

pub(crate) fn load_for_open(state: &mut EditorState, document_path: &Path) -> bool {
    match load_project_images(&state.doc, document_path, None) {
        Ok(loaded) => {
            let unresolved = loaded.has_unresolved();
            state.project_images = loaded.images;
            unresolved
        }
        Err(error) => {
            eprintln!("[open] project images unavailable: {error}");
            true
        }
    }
}

pub(crate) fn pick_project_root(host: &mut WidgetHostNative, document_path: Option<&Path>) {
    let Some(document_path) = document_path else {
        note(host, "projectAssets.openFirst");
        return;
    };
    if op_editor_core::project_images::relative_image_sources(&host.editor_state().doc).is_empty() {
        note(host, "projectAssets.none");
        return;
    }
    let locale = host.editor_state().editor_ui.effective_locale();
    let mut dialog =
        rfd::FileDialog::new().set_title(op_i18n::translate(locale, "projectAssets.menu"));
    if let Some(parent) = document_path.parent() {
        dialog = dialog.set_directory(parent);
    }
    let Some(root) = dialog.pick_folder() else {
        return;
    };
    match load_project_images(&host.editor_state().doc, document_path, Some(&root)) {
        Ok(loaded) => {
            let unresolved = loaded.has_unresolved();
            host.editor_state_mut().project_images = loaded.images;
            note(
                host,
                if unresolved {
                    "projectAssets.unresolved"
                } else {
                    "projectAssets.linked"
                },
            );
        }
        Err(error) => {
            eprintln!("[open] project folder unavailable: {error}");
            note(host, "projectAssets.wrongFolder");
        }
    }
}

pub(crate) fn note(host: &mut WidgetHostNative, key: &'static str) {
    let now = host.now_ms();
    let level = if key == "projectAssets.linked" {
        EditorToastLevel::Info
    } else {
        EditorToastLevel::Warn
    };
    host.editor_state_mut()
        .editor_ui
        .show_toast(key, Vec::new(), level, now);
    host.mark_editor_state_dirty();
}
