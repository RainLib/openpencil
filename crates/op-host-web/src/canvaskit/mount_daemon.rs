//! Daemon-bound startup, never installed in a bundled-library tab.

use std::{cell::RefCell, rc::Rc};

use super::inner::{
    run_late_init_recovery, start_bootstrap_reset, CkInner, BOOTSTRAP_RESET_RETRIES,
};
use crate::widget_host::WidgetHost;

pub(super) fn prepare(
    window: &web_sys::Window,
    host: &mut WidgetHost,
) -> crate::web_settings::CredentialLoad {
    let state = host.editor_state_mut();
    // Standard editor boot starts with the compact chat input.
    state.chat.minimize();
    let search = window.location().search().unwrap_or_default();
    state.editor_ui.embed = op_editor_core::EmbedHost::from_query(&search);
    state.editor_ui.host_owns_chat = crate::web_settings::host_owns_chat_from_query(&search);
    let credentials = crate::web_settings::load_into(state);
    // Overlap the daemon probes with the CanvasKit download as before.
    crate::studio_web::probe_bound_file(state.editor_ui.embed);
    crate::web_generator_runner::probe_capability();
    crate::web_settings::theme::apply_after_load(state, credentials.payload_theme());
    if let Some(theme) = crate::web_settings::theme::host_theme_from_query(&search) {
        crate::web_settings::theme::set_host_override(state, theme);
    }
    if let Some(locale) = crate::web_settings::host_locale_from_query(&search) {
        state.editor_ui.set_host_locale_override(Some(locale));
    }
    credentials
}

pub(super) fn attach_before_repaint(
    inner: &Rc<RefCell<CkInner>>,
    canvas: &web_sys::HtmlCanvasElement,
) {
    let live_browser = super::live_browser::LiveBrowserOverlay::install(inner, canvas);
    inner.borrow_mut().live_browser = live_browser;
    // Reset the local credential queue before a render can enqueue a change.
    crate::web_credential_sync::reset();
    crate::studio_web::adopt_bound_file_answer(inner);
}

pub(super) fn enable_standard_controls(host: &mut WidgetHost) {
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.font_import_supported = true;
    ui.chat_mention_sources.attach_file = true;
    ui.link_project_assets_supported = true;
    ui.shader_image_file_picker_supported = cfg!(target_arch = "wasm32");
    ui.style_import_file_picker_supported = true;
    ui.account_mcp_tokens_entry = crate::daemon_base::tenant_param().is_some();
}

pub(super) fn drain_pointer(inner: &Rc<RefCell<CkInner>>) {
    if !inner.borrow().daemon_bound() {
        crate::web_chat::drain_chat_flags(inner); // Local tab controls only.
        crate::dom_io::drain_pending_file_action(inner);
        return;
    }
    crate::studio_web::drain_home_replace_confirm(inner);
    crate::web_chat::drain_chat_flags(inner);
    crate::studio_web::ensure_workspace_pump(inner);
    crate::web_image_panel::drain_image_jobs(inner);
    crate::web_builtin_model_discovery::drain_pending_builtin_model_discovery(inner);
    crate::iconify_web::drain_iconify_request(inner);
    crate::codegen_web::drain_codegen_flags(inner);
    crate::web_design_md::drain_design_md_action(inner);
    crate::web_style_import::drain_pending_style_import(inner);
    #[cfg(target_arch = "wasm32")]
    crate::web_shader_catalog::drain_source(inner);
    #[cfg(target_arch = "wasm32")]
    crate::web_shader_effect_source::drain(inner);
    #[cfg(target_arch = "wasm32")]
    crate::web_shader_effect_image::drain(inner);
    crate::dom_io::drain_pending_file_action(inner);
    crate::dom_io::drain_pending_attachment_pick(inner);
    crate::dom_io::drain_pending_kit_io(inner);
    crate::theme_preset_io::drain_pending_theme_preset_io(inner);
}

pub(super) fn drain_text(inner: &Rc<RefCell<CkInner>>) {
    crate::web_chat::drain_chat_flags(inner);
    if inner.borrow().daemon_bound() {
        crate::web_image_panel::drain_image_jobs(inner);
    }
}

pub(super) async fn start(
    inner: &Rc<RefCell<CkInner>>,
    window: &web_sys::Window,
    initial_credential_json: Option<String>,
) {
    // ---- daemon bootstrap: startup sequence ----
    //
    // The `SyncController` (gate + wire client + push single-flight) is shared
    // with the postMessage bridge, so both observe/mutate one instance. Build
    // it FIRST so the bridge listener installs before any daemon service.
    let sync_controller: crate::live_sync_glue::SharedSync =
        Rc::new(RefCell::new(crate::live_sync_glue::SyncController::new()));
    // 1. Install the bridge listener + observer BEFORE any daemon request, so an
    //    Init / OpenDocument arriving during bootstrap is never missed. The
    //    early phase (`install_early` above) already buffered anything that
    //    arrived during the wasm download; `install` replays it here.
    crate::vscode_bridge::install(inner, sync_controller.clone());
    // 2. Inside a webview iframe, await the host's Init (token) with a 2s
    //    fallback (proceed as a direct open on timeout). A standalone browser
    //    tab is a direct open and continues immediately.
    let is_iframe = crate::vscode_bridge::in_iframe(window);
    if is_iframe {
        crate::vscode_bridge::await_init(window, 2000).await;
    }
    // 3. Only now start the daemon-dependent services — in managed mode the
    //    token is present so their requests carry the auth header.
    crate::web_credential_sync::start();
    if let Some(json) = initial_credential_json {
        crate::web_credential_sync::credential_changed(json);
    }
    // Populate the chat model picker from the daemon's `/api/ai/models`
    // catalog (best-effort; async, repaints when the response lands).
    crate::web_chat::fetch_models(inner);
    crate::web_model_catalog::fetch_skills(inner);
    // Pull the brand-logo catalog (omitted from the wasm bundle) from the daemon
    // in the background so the icon picker / figma can resolve simple-icons.
    crate::iconify_web::fetch_brand_catalog(inner);
    // Mirror the daemon's agent-indicator registry so design runs paint
    // their agent borders / badges / reveal animations on web too.
    crate::agent_indicator_sync::start(inner);
    // Device-login relay: seed `account_ui_available` + any session the
    // daemon restored (shared with the desktop GUI), then drive login
    // flows through the daemon's `/api/auth/*` proxy.
    crate::web_auth_sync::start(inner);
    // Collaboration relay. Starts here rather than inside the sync-reset
    // completion because it neither reads nor writes the document — it drives
    // `editor_ui.collab` only — and the panel should report availability as
    // soon as the daemon can answer, not one bootstrap later.
    crate::collab_sync::start(inner);
    // 4. Reset the daemon's transient sync document, THEN emit the managed
    //    `ready` reply and start the live-sync ticks. The reset must complete
    //    FIRST for two reasons:
    //      * The 400 ms pull tick must not run before the reset (in BOTH
    //        managed + direct paths) or it pulls the pre-reset state.
    //      * `ready` must be serialized after the reset (managed path): the
    //        host opens a document as soon as it sees `ready`, and an open push
    //        landing before the bootstrap reset would be clobbered when the
    //        reset resets the daemon to `--file` content and the next pull tick
    //        pulls that over the just-opened canvas. `ready` is therefore posted
    //        from the reset-completion callback here, never from `handle_init`.
    //    Managed mode issues the reset with the token (attached automatically by
    //    the `live_sync` helper); direct open issues the same reset — replacing
    //    the fetch removed from index.html — but never emits `ready` (no bridge).
    {
        let base = crate::daemon_base::daemon_base();
        // Captured before the fallback reset is issued: `true` only when the
        // host's `init` (token) had ALREADY landed, so the fallback reset below
        // is itself tokened and authoritative. `false` covers both a standalone
        // tab and a managed webview whose `init` is still in flight.
        let managed = crate::live_sync::bridge_token().is_some();
        let inner_for_sync = inner.clone();
        let inner_for_ready = inner.clone();
        let inner_for_hook = inner.clone();
        let base_for_recovery = base.clone();
        let sync_for_start = sync_controller.clone();
        // Single guarded completion (guarded so `start_bootstrap_reset`'s retry
        // path can never double-emit or double-start): start the live-sync ticks,
        // then settle `ready`. Readiness is decided from the LIVE token, NOT the
        // `managed` flag captured before the reset was issued — a slow host's
        // `init` can land anywhere in the reset's round-trip (up to ~30s with the
        // XHR timeout + one retry). Three cases close the window from both sides:
        //   * token present since capture -> the fallback reset was tokened, so
        //     emit `ready` directly (fast path, no extra reset).
        //   * token arrived DURING the (unmanaged) reset's round-trip -> re-run
        //     the managed recovery inline (tokened reset -> `ready`).
        //   * token still absent -> register the one-shot LATE_INIT_HOOK so a
        //     later `init` runs the same recovery (see `handle_init`).
        // The hook is registered ONLY here, after the fallback reset completed,
        // so the recovery reset can't interleave with it; a standalone tab
        // (`!is_iframe`) never receives an `init`, so it registers nothing.
        let done = std::rc::Rc::new(std::cell::Cell::new(false));
        let complete: std::rc::Rc<dyn Fn()> = {
            let done = done.clone();
            std::rc::Rc::new(move || {
                if done.replace(true) {
                    return;
                }
                crate::live_sync_glue::start(&inner_for_sync, sync_for_start.clone());
                if managed {
                    crate::vscode_bridge::emit_ready(&inner_for_ready);
                } else if crate::live_sync::bridge_token().is_some() {
                    run_late_init_recovery(base_for_recovery.clone(), inner_for_ready.clone());
                } else if is_iframe {
                    let inner_hook = inner_for_hook.clone();
                    let base_hook = base_for_recovery.clone();
                    crate::vscode_bridge::register_late_init_hook(move || {
                        run_late_init_recovery(base_hook.clone(), inner_hook.clone());
                    });
                }
            })
        };
        start_bootstrap_reset(base, complete, BOOTSTRAP_RESET_RETRIES);
    }
}
