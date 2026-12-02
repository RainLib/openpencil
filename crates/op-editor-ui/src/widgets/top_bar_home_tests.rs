//! Geometry and paint against the three floating workspace groups.

use super::{test_capture_backend::CaptureBackend, top_bar::*};
use crate::widgets::{icons::Icon, top_bar_tooltip::ALL_TOP_BAR_BUTTONS, PaintCx};
use crate::{Color, Point2D, Rect};
use op_editor_core::{EmbedHost, TopBarButton as B};

fn capture(bar: &TopBar, top: Rect) -> CaptureBackend {
    let mut backend = CaptureBackend::default();
    bar.paint_chrome(
        &mut PaintCx {
            backend: &mut backend,
        },
        top,
    );
    backend
}

#[test]
fn professional_canvas_centers_a_short_file_strip_and_keeps_click_targets_inside() {
    let mut bar = TopBar::new("untitled.pen");
    bar.desktop_commands = true;
    let top = Rect::xywh(0.0, 0.0, 1579.0, TOP_BAR_HEIGHT);
    let bars = bar.workspace_bars(top);
    assert_eq!(bars.files.origin.x + bars.files.size.x / 2.0, 789.5);
    assert!(bars.files.size.x < 380.0);
    assert!(bar.home_button_rect(top).size.x > ICON_BUTTON);
    for width in [320.0, 760.0, 1579.0] {
        let top = Rect::xywh(0.0, 0.0, width, TOP_BAR_HEIGHT);
        let bars = bar.workspace_bars(top);
        assert!(bars.files.origin.x >= bars.identity.origin.x + bars.identity.size.x);
        assert!(bars.files.origin.x + bars.files.size.x <= bars.commands.origin.x);
        for button in [B::Home, B::FileTitle, B::NewFile] {
            if let Some(r) = bar.button_rect(top, button) {
                assert!(bars.files.contains(r.origin + r.size * 0.5));
            }
        }
    }
}

#[test]
fn the_three_capsules_leave_the_host_background_in_the_gaps() {
    let top = super::editor_workspace::top_bar_rect(1280.0);
    let bar = TopBar::new("fixture.op");
    let panels = bar.workspace_bars(top);
    if cfg!(target_os = "macos") {
        assert_eq!(panels.identity, Rect::xywh(8.0, 7.0, 199.0, 38.0));
        assert_eq!(panels.files, Rect::xywh(215.0, 7.0, 827.0, 38.0));
    }
    assert_eq!(panels.commands, Rect::xywh(1050.0, 7.0, 222.0, 38.0));

    let trace = capture(&bar, top);
    for panel in [panels.identity, panels.files, panels.commands] {
        assert!(trace
            .round_fills
            .contains(&(panel, 19.0, Color::rgb_u8(24, 24, 27))));
    }
    let left_gap = Point2D::new(panels.files.origin.x - BAR_INSET / 2.0, 26.0);
    let right_gap = Point2D::new(panels.commands.origin.x - BAR_INSET / 2.0, 26.0);
    for point in [left_gap, right_gap] {
        assert!(bar.hit_test(top, point).is_none());
        assert!(bar.window_drag_at(top, point, super::top_bar_geometry::estimated_text_width));
        assert!(trace.rect_fills.iter().all(|(r, _)| !r.contains(point)));
    }
}

#[test]
fn real_actions_keep_their_own_non_overlapping_targets_in_compact_and_embed() {
    for width in [760.0, 820.0, 1280.0] {
        for (native, fullscreen, embed) in [
            (false, false, EmbedHost::None),
            (true, false, EmbedHost::None),
            (true, true, EmbedHost::None),
            (false, false, EmbedHost::VsCode),
        ] {
            let top = super::editor_workspace::top_bar_rect(width);
            let mut bar = TopBar::new("synthetic-long-name-for-layout-overflow-replay.op")
                .with_traffic_controls(native);
            bar.fullscreen = fullscreen;
            bar.embed = embed;
            bar.edited = true;
            bar.label_edited = "— Edited";
            bar.git_branch = Some("topic/a-long-synthetic-branch-for-layout".into());
            bar.account_button_visible = true;
            bar.collab.visible = true;
            bar.collab.label = "Collaboration".into();
            bar.browser_available = embed == EmbedHost::None;
            bar.browser_enabled = bar.browser_available;
            let panels = bar.workspace_bars(top);
            let rects: Vec<_> = ALL_TOP_BAR_BUTTONS
                .into_iter()
                .filter_map(|b| bar.button_rect(top, b).map(|r| (b, r)))
                .collect();
            for (i, &(button, rect)) in rects.iter().enumerate() {
                let panel = match button {
                    B::ToggleSidebar | B::ToggleFileMenu => panels.identity,
                    B::OpenImportMenu | B::Home | B::FileTitle | B::NewFile | B::ToggleGitPanel => {
                        panels.files
                    }
                    _ => panels.commands,
                };
                assert!(panel.contains(rect.origin));
                assert!(
                    panel.contains(rect.origin + rect.size),
                    "{width} {button:?}: {rect:?} in {panel:?}"
                );
                let point = rect.origin + rect.size / 2.0;
                let hit = bar.hit_test(top, point).expect("shown control must hit");
                assert_eq!(super::editor_state_ext::topbar_button_hover(hit), button);
                assert!(!bar.window_drag_at(
                    top,
                    point,
                    super::top_bar_geometry::estimated_text_width
                ));
                for &(other, other_rect) in &rects[i + 1..] {
                    let end =
                        (rect.origin.x + rect.size.x).min(other_rect.origin.x + other_rect.size.x);
                    let start = rect.origin.x.max(other_rect.origin.x);
                    assert!(
                        end <= start + 0.001,
                        "{width} {button:?} overlaps {other:?}"
                    );
                }
            }
            if embed == EmbedHost::None {
                let title = bar.title_layout_estimated(top);
                assert!(title.file_name.ends_with(".op"), "{width}: {title:?}");
                for control in [
                    B::Home,
                    B::FileTitle,
                    B::NewFile,
                    B::OpenImportMenu,
                    B::BrowserSidebar,
                ] {
                    assert!(
                        bar.button_rect(top, control).is_some(),
                        "{width} {control:?}"
                    );
                }
            } else {
                assert_eq!(panels.files.size.x, 0.0);
            }
        }
    }
}

#[test]
fn browser_host_capability_is_not_an_invented_command() {
    let top = super::editor_workspace::top_bar_rect(820.0);
    let mut bar = TopBar::new("fixture.op");
    assert!(bar.button_rect(top, B::BrowserSidebar).is_none());
    bar.browser_available = true;
    let bounds = bar.button_rect(top, B::BrowserSidebar).unwrap();
    let center = bounds.origin + bounds.size / 2.0;
    assert_eq!(
        bar.hit_test(top, center),
        None,
        "host capability alone doesn't enable the Globe in a hidden editor"
    );
    assert!(!bar.window_drag_at(top, center, super::top_bar_geometry::estimated_text_width));
    bar.browser_enabled = true;
    assert_eq!(bar.hit_test(top, center), Some(TopBarHit::BrowserSidebar));
}

#[test]
fn home_paints_a_house_and_title_paints_only_real_edit_status() {
    let top = super::editor_workspace::top_bar_rect(1280.0);
    let mut bar = TopBar::new("fixture.op").with_traffic_controls(false);
    bar.label_edited = "— Edited";
    let home = bar.home_button_rect(top);
    let home_glyph_origin = home.origin + Point2D::splat(7.0);
    let clean = capture(&bar, top);
    assert!(clean.svg_strokes.iter().any(|(path, origin, _, _, _)| {
        Icon::Home.paths().contains(&path.as_str()) && *origin == home_glyph_origin
    }));
    assert!(clean.texts.iter().any(|(label, _)| label == "Home"));
    assert!(clean
        .texts
        .iter()
        .any(|(label, _)| label == crate::PRODUCT_NAME));
    assert!(
        !clean.texts.iter().any(|(label, _)| label.contains("Edited")
            || label.contains("saved")
            || label.contains("synced")
            || label == "Free")
    );

    bar.edited = true;
    let dirty = capture(&bar, top);
    let title = dirty
        .texts
        .iter()
        .find(|(label, _)| label == "fixture.op")
        .unwrap()
        .1;
    let status = dirty
        .texts
        .iter()
        .find(|(label, _)| label == "— Edited")
        .unwrap()
        .1;
    assert_eq!(title.y, status.y);
    assert!(status.x > title.x);
}
