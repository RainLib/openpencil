//! Workspace/file group geometry and the real Studio and Import targets.

use super::{test_capture_backend::CaptureBackend, top_bar::*};
use crate::theme::Theme;
use crate::widgets::{icons::Icon, PaintCx};
use crate::{Color, Point2D, Rect};
use op_editor_core::{ThemeMode, TopBarButton};

#[test]
fn file_group_keeps_studio_and_import_separate_in_both_host_chromes() {
    for width in [820.0, 1298.0] {
        let rect = super::editor_workspace::top_bar_rect(width);
        for (native, fullscreen) in [(false, false), (true, false), (true, true)] {
            let mut bar = TopBar::new("untitled.op").with_traffic_controls(native);
            bar.fullscreen = fullscreen;
            let inset = bar.left_inset();
            let buttons = [
                (
                    bar.file_menu_rect_for(rect),
                    13.0,
                    40.0,
                    TopBarHit::ToggleFileMenu,
                ),
                (
                    bar.import_button_rect(rect),
                    55.0,
                    40.0,
                    TopBarHit::OpenImportMenu,
                ),
                (bar.home_button_rect(rect), 97.0, 28.0, TopBarHit::Home),
            ];
            for (r, x, w, hit) in buttons {
                assert_eq!(r, Rect::xywh(x + inset, 12.0, w, 28.0));
                for dx in [0.5, w / 2.0, w - 0.5] {
                    assert_eq!(
                        bar.hit_test(rect, r.origin + Point2D::new(dx, 14.0)),
                        Some(hit)
                    );
                }
            }
            let divider = bar.title_divider_rect(rect);
            assert_eq!(divider, Rect::xywh(133.0 + inset, 18.0, 1.0, 16.0));
            assert_eq!(bar.title_layout_estimated(rect).file_x, 142.0 + inset);
            for x in [54.0, 96.0, 133.5, 144.0] {
                assert_eq!(bar.hit_test(rect, Point2D::new(x + inset, 26.0)), None);
            }
            assert_eq!(
                bar.asset_center_button_rect(rect),
                Rect::xywh(width - 112.0, 12.0, 28.0, 28.0)
            );
            assert_eq!(
                bar.theme_button_rect(rect),
                Rect::xywh(width - 80.0, 12.0, 28.0, 28.0)
            );
            assert_eq!(
                bar.preview_button_rect(rect),
                Rect::xywh(width - 48.0, 12.0, 28.0, 28.0)
            );
            assert!(bar.button_rect(rect, TopBarButton::ToggleSidebar).is_none());
        }
    }
}

#[test]
fn projects_wash_has_distinct_rest_hover_and_press_in_each_theme() {
    let rect = super::editor_workspace::top_bar_rect(820.0);
    let mut bar = TopBar::new("untitled.op").with_traffic_controls(false);
    let projects = bar.home_button_rect(rect);
    let glyph_origin = projects.origin + Point2D::splat(7.0);
    for (mode, rest, over, hover_alpha) in [
        (
            ThemeMode::Dark,
            Color::rgb_u8(200, 200, 200),
            Color::rgb_u8(244, 244, 245),
            0.10,
        ),
        (
            ThemeMode::Light,
            Color::rgb_u8(2, 2, 2),
            Color::rgb_u8(2, 2, 2),
            0.05,
        ),
    ] {
        bar.theme_mode = mode;
        bar.theme = if mode == ThemeMode::Dark {
            Theme::dark()
        } else {
            Theme::light()
        };
        for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
            bar.hover = hovered.then_some(TopBarButton::Home);
            bar.pressed = pressed.then_some(TopBarButton::Home);
            let mut trace = CaptureBackend::default();
            bar.paint_chrome(
                &mut PaintCx {
                    backend: &mut trace,
                },
                rect,
            );
            let wash = trace.round_fills.iter().find(|(r, _, _)| *r == projects);
            if hovered {
                let (_, radius, color) = wash.expect("paint feedback on actual Projects target");
                assert_eq!(*radius, 6.0);
                let alpha = if pressed {
                    hover_alpha * 1.8
                } else {
                    hover_alpha
                };
                assert!((color.a - alpha).abs() < 0.001);
            } else {
                assert!(wash.is_none());
            }
            let expected = if hovered { over } else { rest };
            assert!(trace.svg_strokes.iter().any(|(path, origin, _, ink, _)| {
                Icon::LayoutGrid.paths().contains(&path.as_str())
                    && *origin == glyph_origin
                    && *ink == expected
            }));
        }
    }
}

#[test]
fn filename_and_real_edit_status_share_the_title_baseline() {
    let rect = super::editor_workspace::top_bar_rect(1298.0);
    let mut bar = TopBar::new("untitled.op").with_traffic_controls(false);
    bar.label_edited = "— Edited";
    let paint = |bar: &TopBar| {
        let mut capture = CaptureBackend::default();
        bar.paint_chrome(
            &mut PaintCx {
                backend: &mut capture,
            },
            rect,
        );
        capture.texts
    };
    let clean = paint(&bar);
    assert!(clean.contains(&("untitled.op".into(), Point2D::new(142.0, 31.0))));
    assert!(!clean.iter().any(|(label, _)| label.contains("Edited")
        || label.contains("saved")
        || label.contains("synced")));

    bar.edited = true;
    let dirty = paint(&bar);
    let (_, status) = dirty.iter().find(|(label, _)| label == "— Edited").unwrap();
    assert!(status.x > 142.0);
    assert_eq!(status.y, 31.0);
}
