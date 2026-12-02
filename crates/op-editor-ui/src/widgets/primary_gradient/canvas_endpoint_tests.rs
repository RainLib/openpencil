use super::super::tests::{fixture, SIZE};
use super::*;
use jian_ops_schema::style::{LinearBoxGeometry, PenFill};
use op_editor_core::{fills::node_fills_mut, walkers::find_node_mut};
use op_pen_loader::{editor_state_to_active_page_layout_scene, SceneBuildCache};

const START: Point2D = Point2D::new(520.0, 280.0);
const END: Point2D = Point2D::new(588.0, 280.0);

fn placed() -> (EditorState, LayoutScene) {
    let (mut s, _) = fixture();
    let id = s.selection.anchor.clone();
    let node = find_node_mut(s.active_children_mut(), &id).unwrap();
    let PenFill::LinearGradient(body) = &mut node_fills_mut(node).unwrap()[0] else {
        panic!("R122 Linear Path");
    };
    body.box_geometry = Some(LinearBoxGeometry {
        center: [0.5, 0.0],
        length: 1.0,
    });
    let scene = editor_state_to_active_page_layout_scene(&s);
    assert!(model::open(&mut s));
    (s, scene)
}

fn drag_from(
    s: &mut EditorState,
    scene: &LayoutScene,
    point: Point2D,
    shift: bool,
) -> EndpointPointer {
    let EndpointPress::Captured(pointer) = press(s, scene, SIZE, (point, point), 20, shift) else {
        panic!("real white-grip hit");
    };
    pointer
}

#[test]
fn white_hit_boundary_midpoint_and_modal_ownership_are_separate_from_color() {
    let (mut s, scene) = placed();
    for (point, grip) in [(START, LinearEndpoint::Start), (END, LinearEndpoint::End)] {
        for sign in [-1.0, 1.0] {
            let hit = white_hit(&s, &scene, SIZE, point + Point2D::new(sign * 10.0, 0.0), 20);
            assert_eq!(hit.unwrap().0, Target::Grip(grip));
        }
        assert_eq!(cursor(&s, &scene, SIZE, point, 20), Some(CursorHint::Grab));
    }
    // The outward 12px samples are not on the guide either.
    assert!(cursor(&s, &scene, SIZE, START - Point2D::new(12.0, 0.0), 20).is_none());
    assert!(cursor(&s, &scene, SIZE, END + Point2D::new(12.0, 0.0), 20).is_none());
    let midpoint = START.lerp(END, 0.5);
    assert_eq!(
        cursor(&s, &scene, SIZE, midpoint, 20),
        Some(CursorHint::Default)
    );
    s.ui.gradient_inspector.as_mut().unwrap().nested_stop = Some(0);
    assert!(cursor(&s, &scene, SIZE, START, 20).is_none());
    assert!(matches!(
        press(&mut s, &scene, SIZE, (START, START), 21, false),
        EndpointPress::Pass
    ));
    s.ui.gradient_inspector.as_mut().unwrap().nested_stop = None;

    let before = s.doc.clone();
    assert!(matches!(
        press(&mut s, &scene, SIZE, (midpoint, midpoint), 22, false),
        EndpointPress::Handled
    ));
    assert!(s.selection.is_empty());
    assert!(model::session(&s).is_none());
    assert!(model::endpoint_drag_kind(&s).is_none());
    assert_eq!(s.doc, before);
    assert!(!s.history.can_undo());

    let (mut legacy, scene) = fixture();
    assert!(model::open(&mut legacy));
    assert!(white_hit(&legacy, &scene, SIZE, START, 20).is_none());
}

#[test]
fn white_drag_snaps_only_y_at_the_measured_strict_css_boundaries() {
    for (point, x, index) in [(START, -17.0, 0), (END, 18.0, 1)] {
        let (mut s, scene) = placed();
        let pointer = drag_from(&mut s, &scene, point, true);
        let frozen = pointer.start_end[1 - index];
        for (edge, normalized) in [(0.0, 0.0), (11.0, 0.5), (22.0, 1.0)] {
            for sign in [-1.0, 1.0] {
                assert!(pointer.update(&mut s, point + Point2D::new(x, edge + sign * 4.75)));
                let picked = model::endpoint_preview(&s).unwrap().endpoints;
                assert_eq!(picked[1 - index], frozen);
                assert_eq!(picked[index][1], normalized);
                assert_eq!(
                    picked[index][0],
                    pointer.start_end[index][0] + f64::from(x) / 68.0
                );

                assert!(pointer.update(&mut s, point + Point2D::new(x, edge + sign * 5.0)));
                let picked = model::endpoint_preview(&s).unwrap().endpoints;
                let expected = f64::from(edge + sign * 5.0) / 22.0;
                assert!(
                    (picked[index][1] - expected).abs() < 1e-12,
                    "exact 5px stays free"
                );
            }
        }
        s.editor_ui.agent_settings.snap_to_objects = false;
        assert!(s.editor_ui.agent_settings.snap_to_pixel_grid);
        assert!(pointer.update(&mut s, point + Point2D::new(x + 0.25, 6.25)));
        let actual = model::endpoint_preview(&s).unwrap().endpoints[index];
        assert!((actual[1] - 6.25 / 22.0).abs() < 1e-12);
        assert!(
            (actual[0] - (pointer.start_end[index][0] + f64::from(x + 0.25) / 68.0)).abs() < 1e-12
        );
        assert!(pointer.update(&mut s, point));
        assert!(model::endpoint_preview(&s).is_none());
    }
}

#[test]
fn detached_near_edge_and_free_pose_feed_paint_and_screen_normal_stops() {
    let (mut s, scene) = placed();
    let revision = s.document_revision();
    let original = s.doc.clone();
    let pointer = drag_from(&mut s, &scene, END, false);
    for (y, landed) in [(19.0, 22.0), (31.0, 31.0)] {
        assert!(pointer.can_continue(&s, &scene, SIZE, 21));
        assert!(pointer.update(&mut s, END + Point2D::new(18.0, y)));
        let cache = SceneBuildCache::default();
        let (draft, _) =
            crate::widgets::selection_move::canvas_selection_preview(&s, &cache, None, None)
                .unwrap();
        let overlay = super::super::Overlay::from_editor(&s, &draft).unwrap();
        assert!(overlay.white_endpoints);
        let screen = overlay.ramp.project(projection_origin(&s, SIZE), 1.0);
        assert_eq!(screen.start, START);
        assert_eq!(screen.end, END + Point2D::new(18.0, landed));
        let direction = Point2D::new(86.0, landed).normalize();
        let offset = Point2D::new(-direction.y, direction.x) * 18.0;
        assert!((screen.grip(0.0) - (START + offset)).length() < 0.0001);
        assert!((screen.grip(1.0) - (screen.end + offset)).length() < 0.0001);
        assert_eq!(s.doc, original);
        assert_eq!(s.document_revision(), revision);
        assert!(!s.history.can_undo());
    }
    s.viewport.pan_y += 1.0;
    assert!(!pointer.can_continue(&s, &scene, SIZE, 22));
    assert!(model::cancel_canvas_drag(&mut s));
    assert_eq!(s.doc, original);
    assert!(model::endpoint_preview_roots(&s).is_none());
}

#[test]
fn actual_white_hit_uses_precise_press_but_motion_uses_the_compatibility_anchor() {
    let (mut s, scene) = placed();
    s.viewport.pan_x += 0.5;
    let actual = END + Point2D::new(10.5, 0.0);
    let legacy = END + Point2D::new(11.0, 0.0);
    let EndpointPress::Captured(pointer) = press(&mut s, &scene, SIZE, (actual, legacy), 20, false)
    else {
        panic!("actual 10px hit, not the out-of-range compatibility anchor");
    };
    assert!(pointer.update(&mut s, legacy + Point2D::new(18.0, 17.25)));
    assert_eq!(model::endpoint_preview(&s).unwrap().endpoints[1][1], 1.0);
    assert!(pointer.update(&mut s, legacy + Point2D::new(18.0, 17.0)));
    assert!((model::endpoint_preview(&s).unwrap().endpoints[1][1] - 17.0 / 22.0).abs() < 1e-12);
}
