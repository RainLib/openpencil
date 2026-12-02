//! Window preferences shared by fresh documents and parked desktop tabs.

use op_editor_core::EditorState;

/// Carry app-level preferences from the previously open document onto a
/// freshly loaded / reset one (theme / locale / recents / agent config
/// / UIKits / theme presets / chat model selection). `from_document`
/// resets these to built-ins, so the New / Open paths re-apply them.
/// Public — called by both the carved load path and the desktop
/// residual's `run_action` New branch (codex Issue 4 — shared helper).
pub fn preserve_app_preferences(previous: &EditorState, next: &mut EditorState) {
    let previous_selected_model = previous.chat.selected_model_entry().cloned();
    next.editor_ui.entry_surface = previous.editor_ui.entry_surface;
    // A fresh document starts with the compact composer. A parked tab
    // retains its own conversation body and draft instead.
    if !previous.chat.has_streaming_turn() {
        next.chat.minimize();
    }
    next.editor_ui.chat_selected_agent = previous.editor_ui.chat_selected_agent;
    copy_app_preferences(previous, next);
    restore_preferred_chat_model(next, previous_selected_model);
}

/// Apply settings changed elsewhere in the window without treating a parked
/// tab as a newly opened document or replacing its chat model choice.
pub fn refresh_parked_document_preferences(previous: &EditorState, next: &mut EditorState) {
    let selected_model = next.chat.selected_model_entry().cloned();
    next.editor_ui.window_fullscreen = previous.editor_ui.window_fullscreen;
    next.editor_ui.reduced_motion = previous.editor_ui.reduced_motion;
    copy_app_preferences(previous, next);
    restore_preferred_chat_model(next, selected_model);
}

fn copy_app_preferences(previous: &EditorState, next: &mut EditorState) {
    next.editor_ui.welcome.completed = previous.editor_ui.welcome.completed;
    next.editor_ui.welcome.muted = previous.editor_ui.welcome.muted;
    next.editor_ui.welcome.resume_step = previous.editor_ui.welcome.resume_step;
    next.editor_ui.theme_mode = previous.editor_ui.theme_mode;
    next.editor_ui.account_ui_available = previous.editor_ui.account_ui_available;
    next.editor_ui.account = previous.editor_ui.account.clone();
    next.editor_ui.locale = previous.editor_ui.locale;
    next.editor_ui.recent_files = previous.editor_ui.recent_files.clone();
    next.editor_ui.font_import_supported = previous.editor_ui.font_import_supported;
    next.editor_ui.batch_frame_export_supported = previous.editor_ui.batch_frame_export_supported;
    next.editor_ui.link_project_assets_supported = previous.editor_ui.link_project_assets_supported;
    next.editor_ui.scene_template_center.save_current_supported = previous
        .editor_ui
        .scene_template_center
        .save_current_supported;
    next.editor_ui.deck_html_export_supported = previous.editor_ui.deck_html_export_supported;
    next.editor_ui.motion_export.mp4_available = previous.editor_ui.motion_export.mp4_available;
    next.editor_ui.slide_thumbnails_supported = previous.editor_ui.slide_thumbnails_supported;
    next.editor_ui.scene_template_generate_supported =
        previous.editor_ui.scene_template_generate_supported;
    next.editor_ui.system_fonts_loaded = previous.editor_ui.system_fonts_loaded;
    next.editor_ui.system_font_families = previous.editor_ui.system_font_families.clone();
    next.editor_ui.bundled_font_families = previous.editor_ui.bundled_font_families.clone();
    next.editor_ui.imported_font_families = previous.editor_ui.imported_font_families.clone();
    next.editor_ui.prompt_center.custom_prompts =
        previous.editor_ui.prompt_center.custom_prompts.clone();
    next.editor_ui.prompt_center.custom_store_writable =
        previous.editor_ui.prompt_center.custom_store_writable;
    next.editor_ui.prompt_center.custom_store_dirty =
        previous.editor_ui.prompt_center.custom_store_dirty;
    // Imported UIKits are app-level (persisted in `uikits.json`), not
    // document state — `from_document` reset them to the built-ins.
    next.ui_kits = previous.ui_kits.clone();
    // #20: theme presets are app-level too (`theme-presets.json`).
    next.theme_presets = previous.theme_presets.clone();
    next.theme_presets_dirty = previous.theme_presets_dirty;
    next.editor_ui.agent_settings = previous.editor_ui.agent_settings.clone();
    next.chat.discovered_models = previous.chat.discovered_models.clone();
    let _ = next.replace_hosted_model_catalog(previous.editor_ui.hosted_model_routes().to_vec());
    next.rebuild_chat_models();
}

fn restore_preferred_chat_model(
    next: &mut EditorState,
    selected: Option<op_editor_core::chat::ModelEntry>,
) {
    if let Some(prev) = selected {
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
