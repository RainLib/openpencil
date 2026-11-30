use super::*;
use accesskit::{Action, NodeId};
use op_editor_core::{
    AccountMenuRow, AccountState, AgentSettingsTab, CollabAvailability, CollabPanelHover,
    CollabPanelView, CollabUiAction, EditorState, FileAction, ThemeMode,
};
use op_editor_ui::widgets::{PaintCx, Widget};
use op_editor_ui::Point2D;

const W: f32 = 1280.0;
const H: f32 = 1130.0;

fn viewport(width: f32) -> (f32, f32) {
    (width, if width == W { H } else { 760.0 })
}

fn state() -> EditorState {
    let mut state = EditorState::starter();
    let ui = &mut state.editor_ui;
    ui.home.hide();
    ui.locale = Locale::EnUs;
    ui.theme_mode = ThemeMode::Dark;
    ui.reduced_motion = true;
    ui.account_ui_available = true;
    ui.account = AccountState::SignedIn {
        display_name: "R284 Fixture".into(),
        username: "r284-fixture".into(),
    };
    ui.collab.set_availability(CollabAvailability::Ready);
    op_editor_core::browser_layer::set_sidebar_capability(&mut state, true, false);
    state
}

fn host(state: EditorState, width: f32) -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    *host.editor_state_mut() = state;
    let (w, h) = viewport(width);
    host.accessibility_tree_update(w, h);
    host
}

fn press(host: &mut WidgetHostNative, width: f32, button: B) {
    let (w, h) = viewport(width);
    let bar = TopBar::for_editor(host.editor_state());
    let rect = bar
        .button_rect(editor_workspace::top_bar_rect(w), button)
        .unwrap();
    let point = rect.origin + rect.size * 0.5;
    assert!(host.apply_press(point.x, point.y, w, h));
}

fn press_row(host: &mut WidgetHostNative, width: f32, row: AccountMenuRow) {
    let (w, h) = viewport(width);
    let state = host.editor_state();
    let menu = AccountMenu::for_editor(state).unwrap();
    let panel = touch_overlay_geometry::account_menu_rect(state, &menu, w);
    let (_, rect) = menu.placed_rows(panel).find(|(r, _)| *r == row).unwrap();
    let center = rect.origin + rect.size * 0.5;
    assert!(host.apply_press(center.x, center.y, w, h));
}

fn key(host: &mut WidgetHostNative, key: &str) {
    assert!(
        host.apply_desktop_command_key(key, (false, false, false)),
        "{key}"
    );
}

#[test]
fn desktop_commands_account_gate_sign_in_entry_and_existing_settings() {
    let mut state = state();
    state.editor_ui.account = AccountState::Anonymous;
    state
        .editor_ui
        .collab
        .set_availability(CollabAvailability::SignInRequired);
    let mut host = host(state, W);
    press(&mut host, W, B::OpenAccount);
    assert!(host.editor_state().editor_ui.account_menu_open);
    assert!(!host.editor_state().editor_ui.login_modal_open);
    press_row(&mut host, W, AccountMenuRow::SignIn);
    assert!(!host.editor_state().editor_ui.account_menu_open);
    assert!(host.editor_state().editor_ui.login_modal_open);
    assert!(host.editor_state().editor_ui.login_modal_status.is_none());
    key(&mut host, "Escape");
    assert!(!host.editor_state().editor_ui.login_modal_open);

    host.editor_state_mut().editor_ui.account = AccountState::SignedIn {
        display_name: "R284 Fixture".into(),
        username: "r284-fixture".into(),
    };
    // The desktop must never inherit the online hub's token row.
    host.editor_state_mut().editor_ui.account_mcp_tokens_entry = true;
    let account_id = ax::desktop_command_id(B::OpenAccount).unwrap();
    assert!(host.apply_a11y_action(account_id, false));
    assert!(host.editor_state().editor_ui.account_menu_open);
    let action =
        account::activate_account_menu_row(host.editor_state_mut(), AccountMenuRow::McpToken, 0);
    assert_eq!(action, account::AccountMenuPress::Ignored);
    key(&mut host, "Enter");
    let ui = &host.editor_state().editor_ui;
    assert!(!ui.account_menu_open);
    assert!(ui.agent_settings_open);
    assert_eq!(ui.agent_settings.tab, AgentSettingsTab::Account);

    host.editor_state_mut().editor_ui.agent_settings_open = false;
    host.editor_state_mut().editor_ui.account_ui_available = false;
    assert!(host.apply_a11y_action(account_id, false));
    assert!(host.editor_state().editor_ui.account_menu_open);
    for row in [
        AccountMenuRow::Account,
        AccountMenuRow::SignIn,
        AccountMenuRow::SignOut,
    ] {
        assert!(!host.apply_a11y_action(account_ax::row_id(row), false));
    }
    press_row(&mut host, W, AccountMenuRow::Fonts);
    assert!(host.editor_state().editor_ui.agent_settings_open);
    assert_eq!(
        host.editor_state().editor_ui.agent_settings.tab,
        AgentSettingsTab::Fonts
    );
}

#[test]
fn desktop_commands_share_opens_real_create_and_only_the_panel_queues_start() {
    let mut host = host(state(), W);
    let doc = host.editor_state().doc.clone();
    let id = NodeId(ax::desktop_command_id(B::OpenCollaboration).unwrap());
    let tree = host.accessibility_tree_update(W, H);
    let node = &tree.nodes.iter().find(|(node, _)| *node == id).unwrap().1;
    assert_eq!(node.label(), Some("Share live session"));
    assert!(node.supports_action(Action::Click) && node.supports_action(Action::Focus));
    press(&mut host, W, B::OpenCollaboration);
    let collab = &host.editor_state().editor_ui.collab;
    assert!(collab.panel.open);
    assert_eq!(collab.panel.view, CollabPanelView::Create);
    assert!(collab.pending_action.is_none());

    assert!(host.apply_a11y_action(id.0, true));
    key(&mut host, "Tab");
    assert_eq!(
        host.editor_state().editor_ui.collab.panel.hover,
        Some(CollabPanelHover::Start)
    );
    assert!(host
        .editor_state()
        .editor_ui
        .collab
        .pending_action
        .is_none());
    key(&mut host, "Enter");
    let collab = &mut host.editor_state_mut().editor_ui.collab;
    assert_eq!(collab.take_pending_action(), Some(CollabUiAction::Start));
    assert_eq!(host.editor_state().doc, doc);
}

#[test]
fn desktop_commands_review_rejects_stale_share_but_keeps_the_real_tools() {
    let width = 640.0;
    let mut review = host(state().into_bundled_library(), width);
    let id = ax::desktop_command_id(B::OpenCollaboration).unwrap();
    assert!(!review.apply_a11y_action(id, false));
    assert!(!review.editor_state().editor_ui.collab.panel.open);
    assert!(review
        .editor_state()
        .editor_ui
        .collab
        .pending_action
        .is_none());
    assert!(!review.apply_a11y_action(ax::TOP_BAR_BROWSER_ID, false));
    assert!(
        op_editor_core::browser_layer::take_sidebar_request(review.editor_state_mut()).is_none()
    );
    press(&mut review, width, B::OpenAssetCenter);
    assert!(review.editor_state().editor_ui.scene_template_center.open);

    let mut host = host(state(), width);
    assert!(host.apply_a11y_action(ax::TOP_BAR_BROWSER_ID, false));
    assert_eq!(
        op_editor_core::browser_layer::take_sidebar_request(host.editor_state_mut()),
        Some(op_editor_core::browser_layer::BrowserSidebarRequest::Toggle)
    );
    op_editor_core::browser_layer::set_sidebar_capability(host.editor_state_mut(), false, false);
    assert!(!host.apply_a11y_action(ax::TOP_BAR_BROWSER_ID, false));
}

#[test]
fn desktop_commands_keyboard_walk_changes_theme_and_locale_without_editing() {
    let mut host = host(state(), 820.0);
    let doc = host.editor_state().doc.clone();
    key(&mut host, "Tab");
    let focus = |host: &WidgetHostNative| {
        host.editor_state()
            .editor_ui
            .editor_chrome_motion
            .keyboard_focus
    };
    let account_focus = Some(ax::desktop_command_focus(B::OpenAccount));
    assert_eq!(focus(&host), account_focus);
    key(&mut host, "Enter");
    for _ in 0..4 {
        key(&mut host, "ArrowDown");
    }
    assert_eq!(
        host.editor_state().editor_ui.account_menu_focus,
        Some(AccountMenuRow::Theme)
    );
    let theme_id = ax::desktop_command_id(B::ToggleTheme).unwrap();
    assert!(!host.apply_a11y_action(theme_id, false));
    assert_eq!(
        host.editor_state().editor_ui.effective_theme_mode(),
        ThemeMode::Dark
    );
    key(&mut host, " ");
    assert_eq!(
        host.editor_state().editor_ui.effective_theme_mode(),
        ThemeMode::Light
    );
    assert_eq!(focus(&host), account_focus);

    key(&mut host, "Enter");
    assert!(host.apply_a11y_action(account_ax::row_id(AccountMenuRow::Language), false));
    assert!(host.editor_state().editor_ui.locale_picker.open);
    assert!(
        !host.apply_a11y_action(theme_id, false),
        "the open picker owns input"
    );
    key(&mut host, "ArrowDown");
    let next = host.editor_state().editor_ui.locale_picker.hover.unwrap();
    assert_ne!(Locale::ALL[next], Locale::EnUs);
    key(&mut host, "Enter");
    assert!(!host.editor_state().editor_ui.locale_picker.open);
    assert_eq!(
        host.editor_state().editor_ui.effective_locale(),
        Locale::ALL[next]
    );
    assert_eq!(host.editor_state().doc, doc);
}

#[test]
fn account_menu_semantic_rows_share_geometry_and_restore_focus_on_escape() {
    let mut host = host(state(), 640.0);
    let (w, h) = viewport(640.0);
    let trigger = ax::desktop_command_id(B::OpenAccount).unwrap();
    assert!(host.apply_a11y_action(trigger, false));
    assert!(!host.apply_a11y_action(ax::TOP_BAR_SIDEBAR_ID, false));
    let export = account_ax::row_id(AccountMenuRow::Export);
    assert!(host.apply_a11y_action(export, true));
    let tree = host.accessibility_tree_update(w, h);
    let node = &tree.nodes.iter().find(|(id, _)| id.0 == export).unwrap().1;
    assert_eq!(node.role(), accesskit::Role::MenuItem);
    assert!(node.supports_action(Action::Click) && node.supports_action(Action::Focus));
    assert_eq!(tree.focus, NodeId(export));
    let state = host.editor_state();
    let menu = AccountMenu::for_editor(state).unwrap();
    let panel = touch_overlay_geometry::account_menu_rect(state, &menu, w);
    let (_, bounds) = menu
        .placed_rows(panel)
        .find(|(row, _)| *row == AccountMenuRow::Export)
        .unwrap();
    assert_eq!(node.bounds().unwrap().y0, f64::from(bounds.origin.y));

    // Mouse movement over blank menu chrome must not drop keyboard focus.
    host.apply_cursor_move(panel.origin.x + 8.0, panel.origin.y + 2.0);
    assert_eq!(
        host.editor_state().editor_ui.account_menu_focus,
        Some(AccountMenuRow::Export)
    );
    key(&mut host, "Escape");
    assert_eq!(host.accessibility_tree_update(w, h).focus, NodeId(trigger));
    assert!(!host.apply_a11y_action(export, false));

    key(&mut host, "Enter");
    assert!(host.apply_a11y_action(export, false));
    let export_rect = host.export_quick_menu_rect(w);
    assert_eq!(export_rect.origin.y, panel.origin.y);
    assert_eq!(
        export_rect.origin.x + export_rect.size.x,
        panel.origin.x + panel.size.x
    );
    assert!(host.editor_state().editor_ui.export_quick_menu_open);
    key(&mut host, "Enter");
    assert!(!host.editor_state().editor_ui.export_quick_menu_open);
    assert_eq!(
        host.editor_state().editor_ui.pending_file_action,
        Some(FileAction::ExportImage)
    );
}

#[test]
fn account_menu_opens_collaboration_management_instead_of_shortcutting_to_share() {
    let mut host = host(state(), W);
    press(&mut host, W, B::OpenAccount);
    press_row(&mut host, W, AccountMenuRow::Collaboration);
    let collab = &host.editor_state().editor_ui.collab;
    assert!(collab.panel.open);
    assert_eq!(collab.panel.view, CollabPanelView::Home);
    assert!(collab.pending_action.is_none());
    key(&mut host, "Escape");
    press(&mut host, W, B::OpenCollaboration);
    assert_eq!(
        host.editor_state().editor_ui.collab.panel.view,
        CollabPanelView::Create
    );
}

#[cfg(not(target_os = "windows"))]
#[test]
fn desktop_commands_present_enters_the_existing_native_preview() {
    let mut host = host(state(), W);
    let before = host.editor_state().doc.clone();
    assert!(host.apply_a11y_action(ax::TOP_BAR_PLAY_ID, false));
    assert!(host.preview_active());
    assert!(host.apply_escape());
    // Device Play may retain its session during its exit transition. Advance
    // the same host clock that retires that transition on the next frame.
    host.set_now_ms(host.now_ms() + 500);
    host.settle_mode_transition();
    assert!(!host.preview_active());
    assert_eq!(host.editor_state().doc, before);
}

#[test]
fn desktop_commands_dpr2_share_focus_changes_only_its_pixels() {
    let mut backend = crate::NativeBackend::with_dpi(2.0);
    for width in [1280.0, 820.0, 640.0] {
        let (w, h) = viewport(width);
        let mut host = host(state(), w);
        let top = editor_workspace::top_bar_rect(w);
        let size = ((w * 2.0) as i32, (h * 2.0) as i32);
        let bg = skia_safe::Color::from_rgb(245, 245, 245);
        let render = |backend: &mut crate::NativeBackend, host: &WidgetHostNative| {
            let mut surface = skia_safe::surfaces::raster_n32_premul(size).unwrap();
            let canvas = surface.canvas();
            canvas.clear(bg).scale((2.0, 2.0));
            let mut frame = crate::NativeFrameBackend::new(backend, canvas);
            TopBar::for_editor(host.editor_state()).paint(
                &mut PaintCx {
                    backend: &mut frame,
                },
                top,
            );
            drop(frame);
            surface.image_snapshot()
        };
        let _ = render(&mut backend, &host);
        let before = render(&mut backend, &host);
        let id = ax::desktop_command_id(B::OpenCollaboration).unwrap();
        assert!(host.apply_a11y_action(id, true));
        let rect = TopBar::for_editor(host.editor_state()).collaboration_chip_rect_estimated(top);
        let after = render(&mut backend, &host);
        let base = before.peek_pixels().unwrap();
        let focus = after.peek_pixels().unwrap();
        assert_eq!(base.get_color((size.0 - 3, 50)), bg);
        assert_eq!(
            base.get_color((size.0 - 100, 20)),
            skia_safe::Color::from_rgb(24, 24, 27)
        );
        let mut changed = 0;
        for y in 0..size.1 {
            for x in 0..size.0 {
                if base.get_color((x, y)) == focus.get_color((x, y)) {
                    continue;
                }
                changed += 1;
                let p = Point2D::new((x as f32 + 0.5) / 2.0, (y as f32 + 0.5) / 2.0);
                let margin = Point2D::splat(1.5);
                assert!(
                    op_editor_ui::Rect {
                        origin: rect.origin - margin,
                        size: rect.size + margin * 2.0
                    }
                    .contains(p),
                    "{w}: pixel {x}/{y} leaked out of the Share focus ring"
                );
            }
        }
        assert!(changed > 60, "{w}: there should be a visible focus ring");
        if let Some(out) = std::env::var_os("OP_R284_OUTPUT") {
            let dir = std::path::PathBuf::from(out);
            std::fs::create_dir_all(&dir).unwrap();
            let png = after
                .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
                .unwrap();
            std::fs::write(
                dir.join(format!("commands-{}.png", w as u32)),
                png.as_bytes(),
            )
            .unwrap();
        }
    }
}
