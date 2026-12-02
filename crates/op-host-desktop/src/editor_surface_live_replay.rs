//! Repaint and operate the native editor chrome on a private raster surface.
//! The resulting frames use the host paint and pointer paths at the measured viewport.

use op_editor_core::{AgentSettingsTab, ChatMessage, EditorState, Locale, TopBarButton};
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
use op_editor_ui::{
    widgets::{
        agent_settings_panel::AgentSettingsPanel, host_overlay_geometry as geometry, TopBar,
    },
    Rect,
};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use std::{fs, path::Path};

const W: f32 = 1579.;
const H: f32 = 1130.;

fn paint(host: &mut WidgetHostNative, out: &Path, name: &str, now: u64) {
    host.set_now_ms(now);
    let mut backend = NativeBackend::with_dpi(1.);
    let mut surface = skia_safe::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        W,
        H,
    );
    if name == "goodies" {
        let mut remote = crate::remote_image_host::RemoteImageSession::new();
        let mut decoder = crate::image_decode_host::ImageDecodeHost::new();
        let start = std::time::Instant::now();
        loop {
            let changed = remote.pump() | decoder.pump(&mut backend);
            host.paint(
                &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
                W,
                H,
            );
            if (!changed && !remote.is_pending() && !decoder.is_pending())
                || start.elapsed().as_secs() > 15
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    let png = surface
        .image_snapshot()
        .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
        .unwrap();
    fs::write(out.join(format!("candidate-{name}.png")), png.as_bytes()).unwrap();
}

fn top_button(host: &WidgetHostNative, button: TopBarButton) -> Rect {
    TopBar::for_editor(host.editor_state())
        .button_rect(geometry::top_bar_rect(W), button)
        .unwrap()
}

fn press(host: &mut WidgetHostNative, x: f32, y: f32) {
    assert!(host.apply_press(x, y, W, H), "native press at {x} {y}");
    host.apply_release_with_viewport(W, H);
}

fn press_center(host: &mut WidgetHostNative, r: Rect) {
    let p = r.origin + r.size * 0.5;
    press(host, p.x, p.y);
}

#[test]
#[ignore = "writes native Skia reference frames to OPENPENCIL_EDITOR_SURFACE_REPLAY_DIR"]
fn editor_chrome_geometry_and_pointer_replay() {
    let destination =
        std::env::var_os("OPENPENCIL_EDITOR_SURFACE_REPLAY_DIR").expect("scratch directory");
    let out = Path::new(&destination);
    fs::create_dir_all(out).unwrap();
    let doc = jian_ops_schema::load_str(r#"{"version":"1.0.0","children":[]}"#)
        .unwrap()
        .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    state.editor_ui.sidebar_open = false;
    state.editor_ui.file_name_display = Some("Editor surface study.pen".into());
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    paint(&mut host, out, "canvas", 90);
    let wordmark = top_button(&host, TopBarButton::ToggleFileMenu);
    press_center(&mut host, wordmark);
    assert!(host.editor_state().editor_ui.product_menu.showing_resources);
    host.apply_cursor_move(wordmark.origin.x + 50., wordmark.origin.y + 177.);
    paint(&mut host, out, "logo-menu", 110);
    assert!(host.apply_escape());
    let gift = top_button(&host, TopBarButton::OpenAssetCenter);
    press_center(&mut host, gift);
    let gallery = geometry::scene_template_panel_rect(host.editor_state(), W, H).unwrap();
    assert_eq!(gallery, Rect::xywh(16., 66., 1547., 998.));
    host.apply_cursor_move(790., 345.);
    paint(&mut host, out, "goodies", 480);
    assert!(host.apply_escape());

    host.editor_state_mut().editor_ui.agent_settings_open = true;
    paint(&mut host, out, "settings-start", 500);
    paint(&mut host, out, "settings-mid", 600);
    paint(&mut host, out, "settings", 700);
    let settings = AgentSettingsPanel::for_editor(host.editor_state());
    let r = settings.rect(W, H);
    assert_eq!(r, Rect::xywh(239.5, 216.5, 1100., 697.));
    let tabs = settings.navigation_tabs();
    let mcp = tabs
        .iter()
        .position(|tab| *tab == AgentSettingsTab::Mcp)
        .unwrap();
    let tab = settings.resolved_layout(r).nav_item_rect(mcp, tabs.len());
    press_center(&mut host, tab);
    assert_eq!(
        host.editor_state().editor_ui.agent_settings.tab,
        AgentSettingsTab::Mcp
    );
    paint(&mut host, out, "settings-mcp", 725);
    press_center(
        &mut host,
        op_editor_ui::widgets::agent_settings_panel::close_button_rect(r),
    );
    assert!(!host.editor_state().editor_ui.agent_settings_open);
    paint(&mut host, out, "settings-close-start", 735);
    paint(&mut host, out, "settings-closed", 950);

    let state = host.editor_state_mut();
    state.editor_ui.enter_chat_tab();
    assert!(state.editor_ui.chat_pinned());
    state.chat.title = "Utility dashboard".into();
    state.chat.messages.push(ChatMessage::user(
        "Show the dashboard and its usage history.",
    ));
    state.chat.messages.push(ChatMessage::assistant(
        "The dashboard frame includes current usage and a usage history table.",
    ));
    state.chat.set_input_text("Review the table spacing.");
    host.mark_editor_state_dirty();
    paint(&mut host, out, "chat-opening", 1000);
    paint(&mut host, out, "chat-ordinary", 1250);
    let revision = host.editor_state().document_revision();
    let expand = host
        .accessibility_tree_update(W, H)
        .nodes
        .into_iter()
        .find(|(id, _)| id.0 == op_editor_ui::accessibility_regions::PINNED_CHAT_EXPAND_ID)
        .expect("native expand button")
        .1
        .bounds()
        .unwrap();
    press(
        &mut host,
        ((expand.x1 + expand.x0) / 2.) as f32,
        ((expand.y1 + expand.y0) / 2.) as f32,
    );
    assert!(op_editor_ui::widgets::editor_workspace::chat_expanded(
        host.editor_state()
    ));
    paint(&mut host, out, "chat-expanded", 1260);
    assert_eq!(
        host.apply_editor_navigation_key("Escape", "", None, (false, false, false), false),
        Some(true)
    );
    assert!(!op_editor_ui::widgets::editor_workspace::chat_expanded(
        host.editor_state()
    ));
    press(
        &mut host,
        ((expand.x1 + expand.x0) / 2.) as f32,
        ((expand.y1 + expand.y0) / 2.) as f32,
    );
    assert!(op_editor_ui::widgets::editor_workspace::chat_expanded(
        host.editor_state()
    ));
    press(&mut host, 82., 74.);
    assert!(!op_editor_ui::widgets::editor_workspace::chat_expanded(
        host.editor_state()
    ));
    paint(&mut host, out, "chat-restored", 1270);
    assert_eq!(host.editor_state().document_revision(), revision);
}
