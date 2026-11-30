//! Keyboard listener registration for the CanvasKit web mount.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::{prelude::*, JsCast};
use web_sys::KeyboardEvent;

use super::inner::CkInner;
use crate::listener::{add_listener, now_ms_perf, now_unix_secs, Listener};

pub(super) fn register_keyboard_listeners(
    inner: &Rc<RefCell<CkInner>>,
    win_target: &web_sys::EventTarget,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    // keydown → text input + editor shortcuts. `apply_key` is a stub on this
    // host; real input is dispatched per-key to apply_text / apply_backspace /
    // apply_send / nudge / reorder / clipboard / undo etc. (mirrors the skia
    // mount in lib.rs). Mod = Cmd/Ctrl; named-key shortcuts gate on `!is_mod`.
    {
        let inner = Rc::clone(inner);
        let overlay_enter = Cell::new(false);
        add_listener::<KeyboardEvent, _, _>(win_target, "keydown", listeners, move |evt| {
            use op_editor_core::ReorderDirection;
            if system_switch_key(&inner, &evt) {
                return;
            }
            // In-flight IME composition owns its keystrokes (handled on commit).
            if evt.is_composing() {
                return;
            }
            let key = evt.key();
            if key == "Enter" {
                if evt.repeat() && overlay_enter.get() {
                    evt.prevent_default();
                    return;
                }
                if !evt.repeat() {
                    overlay_enter.set(false);
                }
            }
            if matches!(key.as_str(), "Enter" | " ")
                && !evt.meta_key()
                && !evt.ctrl_key()
                && !evt.alt_key()
                && evt
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                    .is_some_and(|target| {
                        target.tag_name() == "BUTTON"
                            && crate::a11y_dom::A11yDomMirror::node_id_for_target(&target).is_some()
                    })
            {
                // Activate every mirror button, including modal triggers,
                // by its stable id. Suppress the default synthesized click:
                // the mirror can change between keydown and keyup.
                evt.prevent_default();
                if !evt.repeat() {
                    super::inner::dispatch_a11y_dom_event(&inner, evt.target(), false);
                }
                return;
            }
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            b.host.set_clocks(now_ms_perf(), now_unix_secs());
            let starts_space_pan = evt.code() == "Space"
                && !evt.repeat()
                && !evt.meta_key()
                && !evt.ctrl_key()
                && !evt.alt_key();
            let is_mod = evt.meta_key() || evt.ctrl_key();
            let shift = evt.shift_key();
            let daemon_bound = b.daemon_bound();
            let dom_text = b.ime.as_ref().is_some_and(|ime| ime.owns_dom_focus());
            let value = (key.chars().count() == 1).then_some(key.as_str());
            // Play owns the keys before overlay navigation, nudge, and editor commands.
            if b.host.is_preview_active() {
                if is_mod && !shift && !evt.alt_key() && key == "Enter" {
                    b.host.toggle_preview_shortcut();
                } else if !is_mod && key == "Escape" {
                    b.host.apply_escape();
                } else if b.host.preview_slideshow_active() {
                    if !is_mod && !evt.alt_key() && key != "Tab" {
                        b.host.apply_preview_key(&key, shift);
                    }
                    if !is_mod && key == "Tab" {
                        return; // the presentation's accessibility controls own Tab
                    }
                } else if !is_mod {
                    if key == "Tab" && !b.host.apply_preview_focus(shift) {
                        return;
                    }
                    if value.is_some() {
                        if crate::event::ime::keydown_should_insert_text(dom_text) {
                            b.host.apply_preview_text(&key);
                        }
                    } else if key != "Tab" {
                        b.host.apply_preview_key(&key, shift);
                    }
                } else if key.eq_ignore_ascii_case("v") {
                    return; // the DOM paste handler can deliver plain text to the runtime
                }
                evt.prevent_default();
                crate::repaint_coalescer::request();
                return;
            }
            let rail_menu_action = b.host.editor_rail_menu_active();
            let ui = &b.host.editor_state().editor_ui;
            let file_overlay_active = ui.home.dashboard.interactive() || ui.file_menu_open;
            let pinned_footer_activation =
                ui.pinned_composer_action_focused && matches!(key.as_str(), "Enter" | " ");
            use op_editor_ui::accessibility_regions::{
                composer_context_a11y as context, composer_model_a11y as model,
            };
            let context_open = context::open(b.host.editor_state());
            let mentions_open = b.host.editor_state().chat.mention_query().is_some();
            let overlay_owned_enter = key == "Enter"
                && (context_open || mentions_open || model::owns_keyboard(b.host.editor_state()));
            if let Some(consumed) = b.host.apply_editor_navigation_key(
                &key,
                &evt.code(),
                value,
                (is_mod, shift, evt.alt_key()),
                dom_text,
            ) {
                if consumed {
                    #[cfg(target_arch = "wasm32")]
                    if daemon_bound {
                        crate::web_shader_catalog::submit_copy(&inner, b.host.editor_state_mut());
                    }
                    if overlay_owned_enter {
                        overlay_enter.set(true);
                    }
                    evt.prevent_default();
                    crate::repaint_coalescer::request();
                }
                if daemon_bound && b.host.has_pending_web_pen_pick() {
                    drop(b);
                    crate::dom_io::drain_pending_web_pen_pick(&inner);
                } else if daemon_bound && b.host.editor_state().chat.pending_attachment_pick {
                    drop(b);
                    crate::dom_io::drain_pending_attachment_pick(&inner);
                } else if consumed
                    && (b
                        .host
                        .editor_state()
                        .editor_ui
                        .pending_close_chat_tab
                        .is_some()
                        || b.host.editor_state().chat.pending_new_chat
                        || pinned_footer_activation
                            && (b.host.editor_state().chat.pending_send.is_some()
                                || b.host.editor_state().chat.pending_stop_chat))
                {
                    drop(b);
                    crate::web_chat::drain_chat_flags(&inner);
                } else if file_overlay_active || rail_menu_action {
                    drop(b);
                    crate::dom_io::drain_pending_file_action(&inner);
                } else if daemon_bound
                    && b.host
                        .editor_state()
                        .editor_ui
                        .component_browser_kit_request
                        .is_some()
                {
                    drop(b);
                    crate::dom_io::drain_pending_kit_io(&inner);
                } else if consumed && daemon_bound {
                    #[cfg(target_arch = "wasm32")]
                    {
                        drop(b);
                        crate::web_shader_effect_image::drain(&inner);
                    }
                }
                return;
            }
            if key == "Tab" && !is_mod && !evt.alt_key() && dom_text {
                if let Some(trigger) = composer_tab_target(&b, shift) {
                    // Leave the draft caret alone. The mirror button, not
                    // the hidden text field, now owns keyboard activation.
                    b.host.editor_state_mut().chat.focused = false;
                    drop(b);
                    let _ = trigger.focus();
                    evt.prevent_default();
                    crate::repaint_coalescer::request();
                    return;
                }
            }
            if !is_mod
                && !evt.alt_key()
                && !dom_text
                && !b.host.input_active()
                && b.host.apply_slides_key(&key, shift)
            {
                evt.prevent_default();
                crate::repaint_coalescer::request();
                drop(b);
                crate::dom_io::drain_pending_file_action(&inner);
                return;
            }
            if is_mod
                && !shift
                && !evt.alt_key()
                && key == "Enter"
                && b.host.toggle_preview_shortcut()
            {
                evt.prevent_default();
                crate::repaint_coalescer::request();
                return;
            }
            let nudge = if shift { 10.0 } else { 1.0 };
            let image_popover_open = {
                let panel = &b.host.editor_state().editor_ui.image_panel;
                panel.search_open || panel.generate_open
            };
            let prompt_center_open = b.host.editor_state().editor_ui.prompt_center.open;
            let mut consumed = false;
            if starts_space_pan && !b.host.input_active() {
                b.host.set_space_pan(true);
                evt.prevent_default();
            }
            match key.as_str() {
                "Tab" if !is_mod && b.host.apply_workspace_property_tab(shift) => consumed = true,
                "Backspace" if !is_mod => consumed = b.host.apply_backspace(),
                "Delete" if !is_mod => consumed = b.host.apply_delete(),
                "Enter" if !is_mod => consumed = b.host.apply_enter(shift && !evt.alt_key()),
                "Escape" if !is_mod => consumed = b.host.apply_escape(),
                "ArrowUp" | "ArrowDown" if !is_mod && prompt_center_open => consumed = true,
                "ArrowLeft" | "ArrowRight" if is_mod && prompt_center_open => consumed = true,
                "ArrowUp" if !is_mod && image_popover_open => consumed = true,
                "ArrowDown" if !is_mod && image_popover_open => consumed = true,
                "ArrowUp" if !is_mod => {
                    consumed = b.host.apply_home_vertical_caret(false, shift)
                        || b.host.apply_text_edit_vertical(false)
                        || b.host.apply_chat_input_vertical_caret(false, shift)
                        || b.host.apply_workspace_line_height_step(nudge)
                        || b.host.apply_nudge(0.0, -nudge)
                }
                "ArrowDown" if !is_mod => {
                    consumed = b.host.apply_home_vertical_caret(true, shift)
                        || b.host.apply_text_edit_vertical(true)
                        || b.host.apply_chat_input_vertical_caret(true, shift)
                        || b.host.apply_workspace_line_height_step(-nudge)
                        || b.host.apply_nudge(0.0, nudge)
                }
                "ArrowLeft" if is_mod && image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(false, shift)
                }
                "ArrowRight" if is_mod && image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(true, shift)
                }
                "Home" if image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(false, shift)
                }
                "End" if image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(true, shift)
                }
                "ArrowLeft" if is_mod => consumed = b.host.apply_text_edit_line_edge(false),
                "ArrowRight" if is_mod => consumed = b.host.apply_text_edit_line_edge(true),
                "ArrowLeft" if !is_mod => {
                    consumed = b.host.apply_home_caret(false, shift)
                        || b.host.apply_prompt_center_caret(false, shift)
                        || b.host.apply_image_panel_caret(false, shift)
                        || b.host.apply_settings_caret(false)
                        || b.host.apply_chat_model_picker_caret(false)
                        || b.host.apply_chat_input_caret(false, shift)
                        || b.host.apply_rename_caret(false)
                        || b.host.apply_text_edit_caret(false)
                        || b.host.apply_property_caret(false)
                        || b.host.apply_workspace_step_board(false)
                        || b.host.apply_nudge(-nudge, 0.0);
                }
                "ArrowRight" if !is_mod => {
                    consumed = b.host.apply_home_caret(true, shift)
                        || b.host.apply_prompt_center_caret(true, shift)
                        || b.host.apply_image_panel_caret(true, shift)
                        || b.host.apply_settings_caret(true)
                        || b.host.apply_chat_model_picker_caret(true)
                        || b.host.apply_chat_input_caret(true, shift)
                        || b.host.apply_rename_caret(true)
                        || b.host.apply_text_edit_caret(true)
                        || b.host.apply_property_caret(true)
                        || b.host.apply_workspace_step_board(true)
                        || b.host.apply_nudge(nudge, 0.0);
                }
                "[" if !is_mod && !b.host.input_active() => {
                    consumed = b.host.apply_reorder(ReorderDirection::Down)
                }
                "]" if !is_mod && !b.host.input_active() => {
                    consumed = b.host.apply_reorder(ReorderDirection::Up)
                }
                "F" | "f" | "H" | "h" | "K" | "k"
                    if is_mod
                        && shift
                        && !evt.alt_key()
                        && !image_popover_open
                        && !prompt_center_open =>
                {
                    consumed =
                        b.host
                            .apply_keydown_shortcut(key.as_str(), is_mod, shift, evt.alt_key())
                }
                "d" | "D" if is_mod && !shift && !image_popover_open && !prompt_center_open => {
                    consumed = b.host.apply_duplicate()
                }
                // Cmd/Ctrl+T — open a fresh chat tab (MT.3).
                "t" | "T" if is_mod && !shift && !image_popover_open && !prompt_center_open => {
                    consumed = b.host.apply_new_chat_tab()
                }
                "a" | "A" if is_mod && !shift => consumed = b.host.apply_select_all(),
                "c" | "C" if is_mod && !shift => consumed = b.host.apply_copy(),
                "x" | "X" if is_mod && !shift => consumed = b.host.apply_cut(),
                // Cmd/Ctrl+V is owned by the DOM `paste` listener
                // (`dom_io::register_io_listeners` → `handle_paste_event`): it
                // routes the system clipboard first (Figma HTML / image / text),
                // then falls back to the internal node clipboard. Calling
                // `apply_paste` here would preempt that with the STALE internal
                // clipboard + double-paste, so leave Cmd+V unconsumed → the
                // browser's native paste fires the `paste` event. (Mirrors the
                // skia codegen build, lib.rs.)
                "v" | "V" if is_mod && !shift => {}
                _ if is_mod && prompt_center_open => consumed = true,
                // Case-insensitive: with Shift held, `key` is layout/IME
                // dependent — macOS Chromium can report either "z" or "Z"
                // for Cmd+Shift+Z, so branch on the shift flag alone.
                // In a live session history belongs to the session, not this
                // tab: undo becomes an M1 selective-undo request the daemon
                // sequences, and redo is refused outright. Both short-circuit
                // local history exactly as the desktop host does.
                "z" | "Z" if is_mod && !image_popover_open => {
                    consumed = b.host.apply_chat_draft_history(shift)
                        || if shift {
                            crate::collab_sync::reject_redo(b.host.editor_state_mut())
                                || b.host.apply_redo()
                        } else {
                            crate::collab_sync::request_undo(b.host.editor_state_mut())
                                || b.host.apply_undo()
                        };
                }
                "y" | "Y" if is_mod && !shift && !image_popover_open => {
                    consumed = b.host.apply_chat_draft_history(true)
                        || crate::collab_sync::reject_redo(b.host.editor_state_mut())
                        || b.host.apply_redo()
                }
                "s" | "S" if is_mod && shift && !daemon_bound => {
                    evt.prevent_default();
                    b.host.editor_state_mut().editor_ui.pending_file_action =
                        Some(op_editor_core::FileAction::SaveAs);
                    drop(b);
                    crate::dom_io::drain_pending_file_action(&inner);
                    return;
                }
                "s" | "S" if is_mod && !shift => {
                    // VS Code embed: the workbench cannot observe keystrokes
                    // inside this cross-origin iframe, so Cmd/Ctrl+S must be
                    // forwarded for a host-side save (extension runs the
                    // regular workbench save → saveCustomDocument). Outside
                    // the embed the browser default stays suppressed-by-noop.
                    if b.host.editor_state().editor_ui.embed == op_editor_core::EmbedHost::VsCode {
                        crate::web_clipboard::post_save_to_parent();
                    }
                    consumed = true;
                }
                _ if is_mod && image_popover_open => consumed = true,
                _ => {
                    // No Cmd/Ctrl held: a bare letter is first offered to the
                    // single-key tool router (V/R/O/L/T/F/P/Y/H), which self-
                    // gates on no input owning the keyboard; every other letter
                    // (and any keystroke while a field is focused) types via
                    // apply_text.
                    if !consumed && !is_mod {
                        // Alt-modified keys never switch tools — Alt is a chord
                        // modifier (and on macOS yields special glyphs like ®/π),
                        // so an Alt+letter must not trip the bare-letter router.
                        // A resulting printable char still types via apply_text.
                        if !evt.alt_key() && b.host.apply_tool_shortcut(key.as_str()) {
                            consumed = true;
                        } else if crate::event::ime::keydown_should_insert_text(dom_text) {
                            let mut chars = key.chars();
                            if let (Some(c), None) = (chars.next(), chars.next()) {
                                if !c.is_control() && b.host.apply_text(c) {
                                    consumed = true;
                                }
                            }
                        }
                    }
                }
            }
            if consumed {
                evt.prevent_default();
                crate::repaint_coalescer::request();
            }
            // Release the borrow before draining: Enter may have queued a chat
            // send (apply_send → pending_send) or an image-panel search
            // (apply_image_panel_send → search_epoch); the drains launch them.
            drop(b);
            if daemon_bound {
                crate::studio_web::drain_home_replace_confirm(&inner);
            }
            crate::web_chat::drain_chat_flags(&inner);
            if daemon_bound {
                crate::web_image_panel::drain_image_jobs(&inner);
                crate::web_builtin_model_discovery::drain_pending_builtin_model_discovery(&inner);
                crate::studio_web::ensure_workspace_pump(&inner);
            }
        })?;
    }

    {
        let inner = Rc::clone(inner);
        add_listener::<KeyboardEvent, _, _>(win_target, "keyup", listeners, move |evt| {
            if evt.code() != "Space" {
                return;
            }
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            if !b.host.is_preview_active() {
                b.host.set_space_pan(false);
            }
            evt.prevent_default();
        })?;
    }

    Ok(())
}

fn composer_tab_target(inner: &CkInner, backward: bool) -> Option<web_sys::HtmlElement> {
    use op_editor_ui::accessibility_regions::{
        composer_context_a11y as context, composer_model_a11y as model, RUN_SETTINGS_TRIGGER_ID,
    };
    if !inner.host.editor_state().chat.focused || inner.host.non_chat_input_owns_keyboard() {
        return None;
    }
    let document = inner.canvas.owner_document()?;
    let id = if backward {
        context::TRIGGER
    } else {
        document.get_element_by_id(&format!("op-accesskit-{}", model::TRIGGER))?;
        RUN_SETTINGS_TRIGGER_ID
    };
    document
        .get_element_by_id(&format!("op-accesskit-{id}"))?
        .dyn_into()
        .ok()
}

fn system_switch_key(inner: &Rc<RefCell<CkInner>>, event: &KeyboardEvent) -> bool {
    let key = event.key();
    if event.is_composing()
        || !matches!(key.as_str(), "Tab" | " " | "Enter")
        || event.ctrl_key()
        || event.meta_key()
        || event.alt_key()
    {
        return false;
    }
    let Ok(mut inner) = inner.try_borrow_mut() else {
        return false;
    };
    if !inner
        .host
        .apply_system_switch_settings_key(&key, event.repeat(), event.shift_key())
    {
        return false;
    }
    event.prevent_default();
    crate::repaint_coalescer::request();
    true
}
