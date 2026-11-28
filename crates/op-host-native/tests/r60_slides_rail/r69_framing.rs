//! Native input and raster pixels for the calibrated Slides row fit.
use super::*;
use op_editor_core::Viewport;
use serde_json::json;

const PORTRAIT: &str = include_str!("../../../../docs/testing/r69-slides-framing/portrait.op");

fn camera(host: &WidgetHostNative) -> Viewport {
    host.editor_state().viewport
}

fn project(v: Viewport, p: (f32, f32)) -> Point2D {
    Point2D::new(v.pan_x + p.0 * v.zoom, v.pan_y + p.1 * v.zoom)
}

fn toggle_inspector(host: &mut WidgetHostNative, (w, h): (f32, f32)) {
    assert!(host.apply_press(w - 34.0, 72.0, w, h));
    host.apply_release_with_viewport(w, h);
}

fn check_camera(
    host: &WidgetHostNative,
    drawing_center: (f32, f32),
    screen_center: (f32, f32),
    scale: f32,
) {
    let v = camera(host);
    let p = project(v, drawing_center);
    assert!((v.zoom - scale).abs() < 0.0001, "{v:?} vs {scale}");
    assert!((p - Point2D::from(screen_center)).length() < 0.01, "{p:?}");
}

#[test]
fn native_click_fit_uses_both_axes_and_survives_disclosure_and_play() {
    for (view, target_x, a_zoom, c_zoom, tall_c, tall_b) in [
        (VIEWS[0], 753.5, 0.874603, 1.102, 0.595, 0.578472),
        (VIEWS[1], 514.5, 0.115873, 0.146, 0.146, 0.488889),
        ((1044.0, 765.0), 626.5, 0.471429, 0.594, 0.406429, 0.395139),
    ] {
        for portrait in [false, true] {
            if view.0 == 1044.0 && !portrait {
                continue;
            }
            let shape = if portrait { "portrait" } else { "original" };
            let mut host = host_from_sample(if portrait { PORTRAIT } else { EAST });
            host.editor_state_mut().clear_selection();
            paint(&mut host, view, "");
            let deck = tree(&mut host, view);
            let a = center(named(&deck, "R48 A").1);
            let c = center(named(&deck, "R48 C").1);
            let b = center(named(&deck, "R48 B").1);
            let old = host.editor_state().doc.clone();
            let initial = camera(&host);

            assert!(host.apply_press(a.x, a.y, view.0, view.1));
            assert_eq!(camera(&host), initial);
            assert!(host.editor_state().selection.is_empty());
            assert!(host.apply_release_with_viewport(view.0, view.1));
            let target = (target_x, view.1 / 2.0);
            check_camera(&host, (1285.0, 265.0), target, a_zoom);

            pointer(&mut host, view, c);
            let c_y = if portrait { 1695.0 } else { 1125.0 };
            check_camera(
                &host,
                (320.0, c_y),
                target,
                if portrait { tall_c } else { c_zoom },
            );
            let selected_c = camera(&host);
            let mut frame = paint(&mut host, view, &format!("r69-{shape}-selected-c"));
            assert_eq!(pixel(&mut frame, target.0, target.1), [112, 169, 248]);
            if view.0 == 820.0 {
                assert_eq!(pixel(&mut frame, 568.0, 333.0), [69, 187, 137]);
            }
            assert!(host.apply_pan_gesture(target.0, target.1, -35.0, -26.0, view.0, view.1));
            assert_ne!(camera(&host), selected_c);
            pointer(&mut host, view, c);
            assert_eq!(camera(&host), selected_c, "reselecting refits");

            toggle_inspector(&mut host, view);
            assert!(!host.editor_state().right_rail_visible());
            assert_eq!(camera(&host), selected_c);
            pointer(&mut host, view, b);
            if portrait {
                check_camera(&host, (685.0, 885.0), target, tall_b);
            }
            let b_pose = camera(&host);
            pointer(&mut host, view, c);
            assert_eq!(
                camera(&host),
                selected_c,
                "disclosure reserves the Inspector edge"
            );
            toggle_inspector(&mut host, view);
            assert!(host.editor_state().right_rail_visible());
            assert_eq!(camera(&host), selected_c);

            let deck = tree(&mut host, view);
            pointer(&mut host, view, center(named(&deck, "Export PDF").1));
            let pdf = tree(&mut host, view);
            pointer(
                &mut host,
                view,
                center(named(&pdf, "Export selected slides (1)").1),
            );
            assert_eq!(
                host.editor_state_mut().editor_ui.pending_file_action.take(),
                Some(FileAction::ExportDeckPdfSelection)
            );
            assert_eq!(
                op_editor_core::preview_slideshow::selected_page_boards(host.editor_state()),
                ["r48-c"]
            );

            assert!(host.apply_pan_gesture(target.0, target.1, -35.0, -26.0, view.0, view.1));
            let panned = camera(&host);
            let deck = tree(&mut host, view);
            pointer(&mut host, view, center(named(&deck, "Present").1));
            assert_eq!(
                host.editor_state()
                    .preview_slideshow()
                    .unwrap()
                    .current_board(),
                Some("r48-c")
            );
            let mut stage = paint(&mut host, view, &format!("r69-{shape}-stage"));
            assert_eq!(
                pixel(&mut stage, view.0 / 2.0, view.1 / 2.0),
                [112, 169, 248]
            );
            assert!(host.apply_escape());
            assert_eq!(host.editor_state().selection.anchor.as_str(), "r48-c");
            assert_eq!(camera(&host), panned);
            paint(&mut host, view, &format!("r69-{shape}-return"));
            assert_eq!(host.editor_state().doc, old);
            assert!(host.editor_state().history.past.is_empty());
            eprintln!(
                "{}",
                json!({
                    "view":[view.0,view.1,2], "shape":shape, "centre":target,
                    "aScale":a_zoom, "cScale":selected_c.zoom, "bScale":b_pose.zoom,
                    "pannedReturn":[panned.pan_x,panned.pan_y,panned.zoom],
                    "select":["r48-c"], "stage":"r48-c", "pdf":"r48-c", "history":0,
                })
            );
        }
    }
}
