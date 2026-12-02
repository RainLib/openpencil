use super::top_bar::*;
use super::top_bar_title::elide_filename_to_width;
use crate::widgets::icons::Icon;
use crate::widgets::{PaintCx, Widget};
use crate::{Color, Point2D, Rect};
use op_editor_core::editor_ui_state::EditorUiState;

fn nearly_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

fn title_test_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { size * 0.68 } else { size })
        .sum()
}

#[test]
fn long_file_name_middle_elides_and_preserves_extension() {
    let input = "oversized-synthetic-workspace-example.op";
    let output = elide_filename_to_width(input, 92.0, |text| title_test_width(text, 13.0));

    assert_ne!(output, input);
    assert!(output.contains('…'), "got {output:?}");
    assert!(
        output.ends_with(".op"),
        "extension must survive: {output:?}"
    );
    assert!(title_test_width(&output, 13.0) <= 92.0);
}

#[test]
fn long_dirty_title_stays_between_left_and_right_controls() {
    let mut bar = TopBar::new("oversized-synthetic-workspace-example.op");
    bar.edited = true;
    bar.label_edited = "— 已编辑";
    bar.agent_count = 0;
    bar.mcp_count = 0;
    bar.label_agents_and_mcp = "Agents & MCP";
    let rect = Rect {
        origin: Point2D::ZERO,
        size: Point2D::new(760.0, TOP_BAR_HEIGHT),
    };

    let layout = bar.title_layout(rect, title_test_width);
    let slot_right = layout.slot.origin.x + layout.slot.size.x;
    assert!(layout.file_name.ends_with(".op"));
    assert!(layout.file_name.contains('…'));
    assert!(
        layout.edited_x.is_some(),
        "dirty marker must remain allocated"
    );
    let git = layout.git_rect.expect("760px window still fits Git icon");
    assert!(layout.file_x >= layout.slot.origin.x);
    assert!(git.origin.x + git.size.x <= slot_right + 0.01);
    assert_eq!(
        bar.hit_test(
            rect,
            Point2D::new(
                bar.git_button_rect(rect).origin.x + ICON_BUTTON / 2.0,
                TOP_BAR_HEIGHT / 2.0,
            ),
        ),
        Some(TopBarHit::ToggleGitPanel),
    );
}

#[test]
fn title_starts_after_workspace_entry_for_short_and_long_names() {
    let make_bar = |file_name: &str| {
        let mut bar = TopBar::new(file_name);
        bar.edited = true;
        bar.label_edited = "— 已编辑";
        bar.agent_count = 0;
        bar.mcp_count = 0;
        bar.label_agents_and_mcp = "Agents & MCP";
        bar
    };
    let short = make_bar("test.op");
    let long = make_bar("very-long-synthetic-workspace-filename-for-title-overflow.op");
    let rect = Rect {
        origin: Point2D::new(37.0, 0.0),
        size: Point2D::new(1_400.0, TOP_BAR_HEIGHT),
    };
    let short_layout = short.title_layout(rect, title_test_width);
    let long_layout = long.title_layout(rect, title_test_width);

    assert!(short_layout.git_rect.is_some());
    assert!(long_layout.git_rect.is_some());
    assert!(short_layout.file_x > short_layout.slot.origin.x);
    assert_eq!(long_layout.file_x, short_layout.file_x);
    assert!(long_layout.file_name.contains('…'), "{long_layout:?}");
    assert!(long_layout.file_name.ends_with(".op"));
}

#[test]
fn file_start_is_independent_of_right_cluster_width() {
    let rect = Rect {
        origin: Point2D::ZERO,
        size: Point2D::new(1_600.0, TOP_BAR_HEIGHT),
    };
    let mut compact = TopBar::new("Untitled");
    compact.git_branch = Some("main".to_string());

    let mut crowded = TopBar::new("Untitled");
    crowded.git_branch = Some("main".to_string());
    crowded.agent_count = 6;
    crowded.connected = [true; 8];
    crowded.mcp_count = 8;
    crowded.account_button_visible = true;
    crowded.collab.visible = true;
    crowded.collab.label = "Connected".to_string();

    for bar in [&compact, &crowded] {
        let layout = bar.title_layout(rect, title_test_width);
        assert!(layout.git_rect.is_some(), "{layout:?}");
        assert_eq!(
            layout.file_x,
            compact.title_layout(rect, title_test_width).file_x
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn measured_git_hit_tracks_the_painted_file_group() {
    let mut bar = TopBar::new("synthetic-document.op");
    bar.git_branch = Some("topic/synthetic/chrome".into());
    let top = Rect::xywh(0.0, 0.0, 1200.0, TOP_BAR_HEIGHT);
    let compact = |text: &str, size: f32| text.chars().count() as f32 * size * 0.2;
    let measured = bar.title_layout(top, compact).git_rect.unwrap();
    let estimated = bar.git_button_rect(top);
    assert!(measured.size.x + 8.0 < estimated.size.x);
    assert_eq!(measured.origin, estimated.origin);
    assert_eq!(
        bar.hit_test_with_measure(top, measured.origin + measured.size / 2.0, compact),
        Some(TopBarHit::ToggleGitPanel),
    );
    let beyond_paint = estimated.origin + Point2D::new(estimated.size.x - 1.0, 14.0);
    assert_ne!(
        bar.hit_test_with_measure(top, beyond_paint, compact),
        Some(TopBarHit::ToggleGitPanel)
    );
}

#[test]
fn narrow_dirty_title_drops_git_before_filename_extension_or_status() {
    let mut bar = TopBar::new("oversized-synthetic-workspace-example.op");
    bar.edited = true;
    bar.label_edited = "— 已编辑";
    bar.agent_count = 0;
    bar.mcp_count = 0;
    bar.label_agents_and_mcp = "Agents & MCP";
    let rect = crate::widgets::editor_workspace::top_bar_rect(680.0);

    let layout = bar.title_layout(rect, title_test_width);
    assert!(layout.file_name.ends_with(".op"), "{layout:?}");
    assert!(layout.edited_x.is_some());
    assert!(
        layout.git_rect.is_none(),
        "Git yields before identity/status"
    );
}

#[test]
fn short_file_name_remains_unelided_and_keeps_exact_git_gap() {
    let bar = TopBar::new("test.op");
    let top = Rect::xywh(0.0, 0.0, 1200.0, TOP_BAR_HEIGHT);
    let layout = bar.title_layout(top, title_test_width);
    let file = layout.file_rect.unwrap();
    let new = layout.new_file_rect.unwrap();
    let git = layout.git_rect.expect("wide title bar shows Git");

    assert_eq!(layout.file_name, "test.op");
    assert!(nearly_eq(new.origin.x - (file.origin.x + file.size.x), 4.0));
    assert!(nearly_eq(git.origin.x - (new.origin.x + new.size.x), 4.0));
}

#[test]
fn zero_width_title_slot_paints_no_filename_or_git_target() {
    let mut bar = TopBar::new("very-long-file-name.op");
    bar.edited = true;
    bar.label_edited = "— Edited";
    let rect = Rect {
        origin: Point2D::ZERO,
        size: Point2D::new(260.0, TOP_BAR_HEIGHT),
    };
    let layout = bar.title_layout(rect, title_test_width);

    assert_eq!(layout.slot.size.x, 0.0);
    assert!(layout.file_name.is_empty());
    assert!(layout.git_rect.is_none());
}

#[test]
fn new_carries_the_supplied_file_name() {
    let bar = TopBar::new("Untitled");
    assert_eq!(bar.file_name, "Untitled");
}

#[test]
fn layout_reports_full_width_and_top_bar_height() {
    let bar = TopBar::new("Untitled");
    let cx = super::LayoutCx {
        available_width: 1000.0,
        dpi: 1.0,
    };
    let lb = bar.layout(&cx);
    assert_eq!(lb.rect.size.x, 1000.0);
    assert_eq!(lb.rect.size.y, TOP_BAR_HEIGHT);
}

#[test]
fn access_node_advertises_header_role() {
    let node = TopBar::new("Untitled").access_node();
    assert_eq!(node.role(), accesskit::Role::Header);
}

#[test]
fn for_editor_ui_picks_up_button_hover() {
    let ui = EditorUiState {
        topbar_button_hover: Some(op_editor_core::TopBarButton::ToggleTheme),
        ..Default::default()
    };
    let bar = TopBar::for_editor_ui(&ui);
    assert!(bar.is_hovered(op_editor_core::TopBarButton::ToggleTheme));
    assert!(!bar.is_hovered(op_editor_core::TopBarButton::ToggleSidebar));
}

#[test]
fn for_editor_ui_uses_transient_host_theme_for_paint() {
    let ui = EditorUiState {
        theme_mode: op_editor_core::ThemeMode::Light,
        host_theme_override: Some(op_editor_core::ThemeMode::Dark),
        ..Default::default()
    };
    let bar = TopBar::for_editor_ui(&ui);
    assert_eq!(bar.theme_mode, op_editor_core::ThemeMode::Dark);
    assert!(bar.theme.background.r < 0.1);
    assert_eq!(ui.theme_mode, op_editor_core::ThemeMode::Light);
}

#[test]
fn for_editor_ui_picks_up_button_press() {
    let ui = EditorUiState {
        pressed_button: Some(op_editor_core::ButtonPressTarget::TopBar(
            op_editor_core::TopBarButton::ToggleTheme,
        )),
        ..Default::default()
    };
    let bar = TopBar::for_editor_ui(&ui);
    assert!(bar.is_pressed(op_editor_core::TopBarButton::ToggleTheme));
    assert!(!bar.is_pressed(op_editor_core::TopBarButton::ToggleSidebar));
}

#[test]
fn collaboration_chip_is_a_real_hit_target_only_when_available() {
    let rect = Rect {
        origin: Point2D::ZERO,
        size: Point2D::new(1200.0, TOP_BAR_HEIGHT),
    };
    let hidden = TopBar::for_editor_ui(&EditorUiState::default());
    assert!(!hidden.collab.visible);

    let mut ui = EditorUiState::default();
    ui.collab.availability = op_editor_core::CollabAvailability::Ready;
    let bar = TopBar::for_editor_ui(&ui);
    let chip = bar.collaboration_chip_rect_estimated(rect);
    assert!(chip.size.x > 0.0);
    assert_eq!(
        bar.hit_test(
            rect,
            Point2D::new(
                chip.origin.x + chip.size.x / 2.0,
                chip.origin.y + chip.size.y / 2.0,
            ),
        ),
        Some(TopBarHit::Collaboration)
    );
}

#[test]
fn agent_chip_hit_area_tracks_measured_text_width() {
    use op_editor_core::TopBarButton as B;
    let top = Rect::xywh(0.0, 0.0, 2000.0, TOP_BAR_HEIGHT);
    let chip = |text_w: f32| {
        let mut bar = TopBar::new("fixture.op");
        bar.agent_count = 4;
        bar.mcp_count = 2;
        bar.chip_text_w = Some(text_w);
        bar
    };
    let wide = chip(250.0);
    let narrow = chip(10.0);
    let w = wide.button_rect(top, B::OpenAgentSettings).unwrap();
    let n = narrow.button_rect(top, B::OpenAgentSettings).unwrap();
    assert!(w.size.x > n.size.x);
    assert!(nearly_eq(w.origin.x + w.size.x, n.origin.x + n.size.x));
    let probe = w.origin + Point2D::new(2.0, w.size.y / 2.0);
    assert_eq!(
        wide.hit_test(top, probe),
        Some(TopBarHit::OpenAgentSettings)
    );
    assert_ne!(
        narrow.hit_test(top, probe),
        Some(TopBarHit::OpenAgentSettings)
    );
}

#[test]
fn maximize_button_hit_tests_to_toggle_fullscreen() {
    let bar = TopBar::new("Untitled").with_traffic_controls(false);
    let rect = crate::widgets::editor_workspace::top_bar_rect(1000.0);
    let fullscreen = bar.fullscreen_button_rect(rect);
    assert_eq!(
        bar.hit_test(rect, fullscreen.origin + fullscreen.size / 2.0),
        Some(TopBarHit::ToggleFullscreen)
    );
    let play = bar.preview_button_rect(rect);
    assert!(play.origin.x > fullscreen.origin.x);
    assert_eq!(
        bar.hit_test(rect, play.origin + play.size / 2.0),
        Some(TopBarHit::TogglePreview)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn macos_window_controls_do_not_duplicate_fullscreen_in_the_command_capsule() {
    use op_editor_core::TopBarButton as B;
    let top = Rect::xywh(0.0, 0.0, 1280.0, TOP_BAR_HEIGHT);
    let mut bar = TopBar::new("release-desk.op").with_traffic_controls(true);
    bar.browser_available = true;
    bar.account_button_visible = true;
    bar.collab.visible = true;

    let bars = bar.workspace_bars(top);
    assert_eq!(bars.identity, Rect::xywh(8.0, 7.0, 199.0, 38.0));
    assert_eq!(bars.files, Rect::xywh(215.0, 7.0, 827.0, 38.0));
    assert_eq!(bars.commands, Rect::xywh(1050.0, 7.0, 222.0, 38.0));
    assert!(bar.button_rect(top, B::ToggleFullscreen).is_none());
    assert!(bar.button_rect(top, B::TogglePreview).is_some());

    bar.fullscreen = true;
    assert!(bar.button_rect(top, B::ToggleFullscreen).is_some());
    bar.fullscreen = false;
    let no_window_controls = bar.with_traffic_controls(false);
    assert!(no_window_controls
        .button_rect(top, B::ToggleFullscreen)
        .is_some());
}

#[test]
fn application_group_has_the_measured_play_and_assets_anchors() {
    let mut bar = TopBar::new("Untitled").with_traffic_controls(false);
    bar.browser_available = true;
    bar.browser_enabled = true;
    bar.account_button_visible = true;
    let rect = crate::widgets::editor_workspace::top_bar_rect(1280.0);
    let play = bar.preview_button_rect(rect);
    let asset_center = bar.asset_center_button_rect(rect);
    assert_eq!(play, Rect::xywh(1210.0, 12.0, 28.0, 28.0));
    assert_eq!(asset_center, Rect::xywh(1182.0, 12.0, 28.0, 28.0));
    for (r, hit) in [
        (play, TopBarHit::TogglePreview),
        (asset_center, TopBarHit::OpenAssetCenter),
        (bar.export_button_rect(rect), TopBarHit::OpenExportMenu),
        (bar.theme_button_rect(rect), TopBarHit::ToggleTheme),
    ] {
        assert_eq!(bar.hit_test(rect, r.origin + r.size / 2.0), Some(hit));
    }
}

#[test]
fn embed_closes_the_unused_fullscreen_slot_without_moving_the_primary_controls() {
    use op_editor_core::TopBarButton as B;
    let mut bar = TopBar::new("Untitled").with_traffic_controls(false);
    let top = crate::widgets::editor_workspace::top_bar_rect(820.0);
    let play = bar.preview_button_rect(top);
    bar.embed = op_editor_core::EmbedHost::VsCode;
    assert_eq!(bar.preview_button_rect(top), play);
    for hidden in [
        B::ToggleFullscreen,
        B::Home,
        B::FileTitle,
        B::NewFile,
        B::OpenImportMenu,
    ] {
        assert!(bar.button_rect(top, hidden).is_none(), "{hidden:?}");
    }
    let globe = bar.globe_rect(top);
    assert_eq!(
        bar.hit_test(top, globe.origin + globe.size / 2.0),
        Some(TopBarHit::ToggleLocale)
    );
}

/// Preview graduated out of the experimental-features gate (2026-07):
/// the Play button is now a regular always-on affordance on any host that
/// has `PREVIEW_BUTTON_AVAILABLE` (desktop, not wasm) — no
/// `EditorUiState.agent_settings.experimental_features_enabled` opt-in
/// required. `TopBar` no longer even carries an `experimental_enabled`
/// field; a fresh `TopBar` shows the button unconditionally.
#[test]
fn preview_button_is_always_visible_regardless_of_experimental_toggle() {
    let rect = Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(1000.0, TOP_BAR_HEIGHT),
    };
    let bar = TopBar::new("Untitled");
    let play = bar.preview_button_rect(rect);
    let probe = play.origin + play.size / 2.0;
    assert!(bar.preview_button_visible());
    assert_eq!(bar.hit_test(rect, probe), Some(TopBarHit::TogglePreview));
}

#[test]
fn icon_only_git_button_centers_glyph_in_hover_rect() {
    let mut bar = TopBar::new("Untitled");
    bar.git_branch = None;
    let rect = Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(1000.0, TOP_BAR_HEIGHT),
    };
    let git_rect = bar.git_button_rect(rect);
    let icon_left = TopBar::git_icon_left(git_rect);
    let icon_center = icon_left + ICON_SIZE / 2.0;
    let hover_center = git_rect.origin.x + git_rect.size.x / 2.0;

    assert!(
        nearly_eq(icon_center, hover_center),
        "icon-only git button should center the branch glyph in its hover rect"
    );
}

#[derive(Default)]
struct SvgColorCapture {
    svgs: Vec<Color>,
    fills: Vec<(String, Point2D, f32, f32, Color)>,
}

impl crate::RenderBackend for SvgColorCapture {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {}
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &crate::TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, color: Color, _: f32) {
        self.svgs.push(color);
    }
    fn fill_svg_path(&mut self, d: &str, top_left: Point2D, size: f32, viewbox: f32, color: Color) {
        self.fills
            .push((d.to_owned(), top_left, size, viewbox, color));
    }
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _: Point2D) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

fn color_eq(a: Color, b: Color) -> bool {
    (a.r - b.r).abs() < 0.001
        && (a.g - b.g).abs() < 0.001
        && (a.b - b.b).abs() < 0.001
        && (a.a - b.a).abs() < 0.001
}

#[test]
fn sidebar_button_inks_its_actual_hover_target() {
    use op_editor_core::TopBarButton as B;
    let mut bar = TopBar::new("fixture.op").with_traffic_controls(false);
    let top = Rect::xywh(0.0, 0.0, 1280.0, TOP_BAR_HEIGHT);
    let sidebar = bar.button_rect(top, B::ToggleSidebar).unwrap();
    let glyph = sidebar.origin + Point2D::splat(7.0);
    for (hover, ink) in [
        (None, bar.theme.muted_foreground),
        (Some(B::ToggleSidebar), bar.theme.foreground),
    ] {
        bar.hover = hover;
        let mut trace = super::test_capture_backend::CaptureBackend::default();
        bar.paint_chrome(
            &mut PaintCx {
                backend: &mut trace,
            },
            top,
        );
        assert!(trace.svg_strokes.iter().any(|(path, origin, _, color, _)| {
            Icon::PanelLeft.paths().contains(&path.as_str())
                && *origin == glyph
                && color_eq(*color, ink)
        }));
    }
}

#[test]
fn import_button_uses_supplied_filled_svg_in_its_hit_target() {
    let bar = TopBar::new("fixture.op").with_traffic_controls(false);
    let top = Rect::xywh(0.0, 0.0, 1280.0, TOP_BAR_HEIGHT);
    let import = bar.import_button_rect(top);
    let mut capture = SvgColorCapture::default();
    bar.paint_chrome(
        &mut PaintCx {
            backend: &mut capture,
        },
        top,
    );

    let import_paths: Vec<_> = capture
        .fills
        .iter()
        .filter(|(_, origin, _, _, _)| import.contains(*origin))
        .collect();
    assert_eq!(
        import_paths.len(),
        2,
        "the supplied import SVG has two paths"
    );
    let expected_y = import.origin.y + (ICON_BUTTON - ICON_SIZE * 1024.0 / 1201.0) / 2.0;
    for (path, origin, size, viewbox, color) in import_paths {
        assert!(path.starts_with('M'));
        assert!(nearly_eq(
            origin.x,
            import.origin.x + (ICON_BUTTON - ICON_SIZE) / 2.0
        ));
        assert!(nearly_eq(origin.y, expected_y));
        assert!(nearly_eq(*size, ICON_SIZE));
        assert!(nearly_eq(*viewbox, 1201.0));
        assert!(color_eq(*color, bar.theme.muted_foreground));
    }
}

#[test]
fn agent_chip_counts_ready_builtin_agents() {
    // A ready API-key builtin (MiniMax/GLM) is as much an agent as a
    // connected CLI provider — the chip's count must include it.
    use op_editor_core::agent_settings::{BuiltinAgentConfig, BuiltinAgentKind};
    use op_editor_core::agent_settings_builtin_presets::BuiltinAgentPresetKey;
    let mut ui = EditorUiState::default();
    ui.agent_settings.builtin_agents.push(BuiltinAgentConfig {
        id: "bi-1".into(),
        preset: BuiltinAgentPresetKey::Custom,
        display_name: "MiniMax M3".into(),
        kind: BuiltinAgentKind::OpenAiCompat,
        api_key: "sk-test".into(),
        models: vec!["MiniMax-M3".into()],
        base_url: "https://api.minimaxi.com/v1".into(),
        enabled: true,
    });
    // A second builtin that is NOT ready (no key) must not count.
    ui.agent_settings.builtin_agents.push(BuiltinAgentConfig {
        id: "bi-2".into(),
        preset: BuiltinAgentPresetKey::Custom,
        display_name: "Unconfigured".into(),
        kind: BuiltinAgentKind::OpenAiCompat,
        api_key: "".into(),
        models: vec!["x".into()],
        base_url: "".into(),
        enabled: true,
    });
    let bar = TopBar::for_editor_ui(&ui);
    assert_eq!(
        bar.agent_count, 1,
        "one ready builtin counts; the unconfigured one does not"
    );
}

/// Built-in (API-key) agents count toward the chip label but paint no brand
/// icon — the chip must hug `[pad][dot][text][pad]` with no phantom icon
/// cluster (measured: "4 agents · 2 MCP" with zero CLI providers reserved a
/// blank 4-icon span, user screenshot 2026-07-11).
#[test]
fn chip_with_only_builtin_agents_reserves_no_icon_cluster() {
    let mut bar = TopBar::new("test.op");
    bar.agent_count = 4;
    bar.connected = [false; 8];
    assert_eq!(bar.agent_icons_span(), 0.0, "no painted icons, no span");

    bar.connected = [true, false, false, false, false, false, false, false];
    assert!(
        bar.agent_icons_span() > 0.0,
        "a connected CLI provider brings the cluster back"
    );
}

#[test]
fn account_button_gate_off_removes_hit_target_and_layout_slot() {
    use op_editor_core::TopBarButton as B;
    let mut bar = TopBar::new("Untitled");
    let top = Rect::xywh(0.0, 0.0, 1000.0, TOP_BAR_HEIGHT);
    assert!(!bar.account_button_visible);
    assert!(bar.button_rect(top, B::OpenAccount).is_none());
    let unlinked = bar.button_rect(top, B::OpenAgentSettings).unwrap();
    bar.account_button_visible = true;
    assert!(bar.button_rect(top, B::OpenAccount).is_some());
    let linked = bar.button_rect(top, B::OpenAgentSettings).unwrap();
    assert!(
        linked.origin.x < unlinked.origin.x,
        "the linked account consumes actual space"
    );
}

#[test]
fn account_button_gate_on_restores_hit_target_and_layout_slot() {
    let mut bar = TopBar::new("Untitled");
    bar.account_button_visible = true;
    let rect = Rect::xywh(0.0, 0.0, 1000.0, TOP_BAR_HEIGHT);
    let account = bar.account_button_rect(rect);
    assert_eq!(
        bar.hit_test(rect, account.origin + account.size / 2.0),
        Some(TopBarHit::Account)
    );
}

#[test]
fn for_editor_ui_carries_signed_in_account() {
    let ui = EditorUiState {
        account_ui_available: true,
        account: op_editor_core::AccountState::SignedIn {
            display_name: "Fini".to_string(),
            username: "fini".to_string(),
        },
        ..EditorUiState::default()
    };
    let bar = TopBar::for_editor_ui(&ui);
    assert!(bar.account.is_signed_in());
    assert_eq!(bar.account.initial(), 'F');
}

#[test]
fn replay_motion_button_is_present_only_in_play_and_uses_its_own_rect() {
    use op_editor_core::{editor_ui_state::EditorUiState, TopBarButton};
    let mut ui = EditorUiState::default();
    let rect = Rect::xywh(0.0, 0.0, 1200.0, TOP_BAR_HEIGHT);
    let bar = TopBar::for_editor_ui(&ui);
    assert!(bar.button_rect(rect, TopBarButton::ReplayMotion).is_none());
    ui.preview.mode = true;
    let bar = TopBar::for_editor_ui(&ui);
    let replay = bar.button_rect(rect, TopBarButton::ReplayMotion).unwrap();
    let point = replay.origin + replay.size * 0.5;
    assert_eq!(bar.hit_test(rect, point), Some(TopBarHit::ReplayMotion));
    let export = bar.export_button_rect(rect);
    assert_eq!(
        bar.hit_test(rect, export.origin + export.size * 0.5),
        Some(TopBarHit::OpenExportMenu)
    );
}
