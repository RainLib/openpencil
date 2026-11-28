//! Editor Escape after a settled Slides selection, through native routes.
use super::*;
use serde_json::json;

const PORTRAIT: &str = include_str!("../../../../docs/testing/r69-slides-framing/portrait.op");

// Mirror the Desktop keyboard order. PDF may consume the key in Slides
// first, unlike a stable row whose Escape reaches the editor ladder.
fn escape(host: &mut WidgetHostNative) -> bool {
    host.apply_slides_key("Escape", false) || host.apply_escape()
}

#[test]
fn settled_slide_escape_clears_without_refitting_either_aperture() {
    for view in VIEWS {
        for (shape, fixture) in [("original", EAST), ("portrait", PORTRAIT)] {
            let mut host = host_from_sample(fixture);
            host.editor_state_mut().clear_selection();
            paint(&mut host, view, "");
            let list = tree(&mut host, view);
            let doc = host.editor_state().doc.clone();
            let mut rows = Vec::new();
            for (label, color) in [
                ("R48 A", [242, 114, 100]),
                ("R48 C", [112, 169, 248]),
                ("R48 B", [69, 187, 137]),
            ] {
                pointer(&mut host, view, center(named(&list, label).1));
                assert_eq!(active(&tree(&mut host, view)), Some(label));
                let pose = host.editor_state().viewport;
                assert!(escape(&mut host));
                assert!(host.editor_state().selection.is_empty());
                assert_eq!(host.editor_state().viewport, pose, "{label} clear");
                let sx = if view.0 == 820.0 { 514.5 } else { 753.5 };
                let mut raster = paint(
                    &mut host,
                    view,
                    &format!("r72-{shape}-{}", label.as_bytes()[4] as char),
                );
                assert_eq!(pixel(&mut raster, sx, view.1 * 0.5), color);
                escape(&mut host);
                assert_eq!(host.editor_state().viewport, pose, "second Escape");
                rows.push(json!({"board":label,"zoom":pose.zoom,"pan":[pose.pan_x,pose.pan_y]}));
            }

            let c = center(named(&list, "R48 C").1);
            let (w, h) = view;
            let x = if w == 820.0 { 516.0 } else { 802.0 };
            for collapsed in [false, true] {
                pointer(&mut host, view, c);
                if collapsed {
                    assert!(host.apply_press(w - 34.0, 72.0, w, h));
                    host.apply_release_with_viewport(w, h);
                    assert!(!host.editor_state().right_rail_visible());
                    pointer(&mut host, view, c);
                }
                let fit = host.editor_state().viewport;
                assert!(host.apply_pan_gesture(x, h * 0.56, -31.0, 12.0, w, h));
                assert!(host.apply_pinch_gesture(x, h * 0.56, -140.0, w, h));
                let changed = host.editor_state().viewport;
                assert_ne!(fit.zoom, changed.zoom);
                assert!(escape(&mut host));
                assert!(host.editor_state().selection.is_empty());
                assert_eq!(
                    host.editor_state().viewport,
                    changed,
                    "no fit from pan or zoom"
                );
                assert!(!host.editor_state().right_rail_visible());
                rows.push(json!({"collapsed":collapsed,"zoom":changed.zoom,"pan":[changed.pan_x,changed.pan_y]}));
            }
            assert!(host.editor_state().history.past.is_empty());
            assert_eq!(doc, host.editor_state().doc);
            eprintln!("{}", json!({"view":[w,h,2],"shape":shape,"retained":rows}));
        }
    }
}
