use super::*;
use crate::layout_scene::{NodeKind, ScenePage};
use crate::widgets::test_capture_backend::CaptureBackend;
use crate::Theme;
use op_editor_core::{Locale, NodeId};
use serde_json::{json, Value};

fn fixture() -> (EditorState, LayoutScene) {
    let mut doc: Value = serde_json::from_str(include_str!(
        "../../../../../docs/testing/r141-prototype-canvas-reference/two-screen.op"
    ))
    .unwrap();
    doc["pages"][0]["children"][0]["screen"] = json!("/");
    doc["pages"][1]["children"][0]["screen"] = json!("/b");
    let mut state = EditorState::from_document(serde_json::from_value(doc).unwrap());
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.locale = Locale::EnUs;
    state.set_single_selection(NodeId::new("r141-go-b"));
    let mut frame = SceneNode::leaf("r141-screen-a", NodeKind::Frame);
    frame.bounds = Rect::xywh(64.0, 96.0, 280.0, 210.0);
    let mut source = SceneNode::leaf("r141-go-b", NodeKind::Rect);
    source.bounds = Rect::xywh(110.0, 228.0, 140.0, 44.0);
    frame.children.push(source);
    let scene = LayoutScene {
        pages: vec![ScenePage {
            id: "r141-page-a".into(),
            name: "Page A".into(),
            children: vec![frame],
        }],
        active_page_index: 0,
    };
    (state, scene)
}

fn center_source(state: &mut EditorState, size: (f32, f32), zoom: f32) {
    state.sync_inspector_viewport(size.0);
    let middle = center(canvas::usable_canvas_rect(state, size.0, size.1));
    let (x, y) = canvas::canvas_origin(state);
    let pan = middle - Point2D::new(x, y) - Point2D::new(180.0, 250.0) * zoom;
    state.viewport.zoom = zoom;
    state.viewport.pan_x = pan.x;
    state.viewport.pan_y = pan.y;
}

#[test]
fn qualified_paint_and_hit_rects_agree_at_wide_and_narrow_viewports() {
    for (size, zoom) in [((1100.0, 760.0), 1.0), ((760.0, 760.0), 0.8)] {
        let (mut state, scene) = fixture();
        center_source(&mut state, size, zoom);
        let idle = Layout::from_editor(&state, &scene, size, 10).unwrap();
        let h = center(idle.handle);
        assert!(idle.handle_hit(h));
        assert!(
            !idle.handle_hit(idle.handle.origin),
            "hit follows the painted circle"
        );
        assert_eq!((idle.anchor - h).length(), GRIP_GAP);
        assert_eq!(
            idle.handle.size,
            Point2D::splat(GRIP),
            "handle is CSS-sized at any zoom"
        );
        assert!(idle.shown_rows().next().is_none());
        state.editor_ui.prototype_link.begin(idle.context, h);
        let held = Layout::from_editor(&state, &scene, size, 10).unwrap();
        let (_, screen, row) = held.shown_rows().next().unwrap();
        let target = center(row);
        assert_eq!(held.target_at(target), Some(screen));
        assert!(
            held.target_at(row.origin).is_none(),
            "rounded row corners are not targets"
        );
        assert!(held
            .target_at(row.origin - Point2D::new(0.1, 0.1))
            .is_none());
        assert!(held.target_at(h).is_none());
        assert!(held
            .target_for_release(state.editor_ui.prototype_link.draft().unwrap())
            .is_none());
        let mut paint = CaptureBackend::default();
        held.paint(&state, &mut paint, &Theme::dark());
        assert!(paint
            .round_fills
            .iter()
            .any(|(rect, _, color)| *rect == row && *color == Theme::dark().background));
        assert!(paint.texts.iter().any(|(text, _)| text == "Page B / B"));
        state.editor_ui.prototype_link.advance(target);
        let mut paint = CaptureBackend::default();
        held.paint(&state, &mut paint, &Theme::dark());
        assert!(paint
            .round_fills
            .iter()
            .any(|(rect, _, color)| *rect == row && *color == Theme::dark().row_selected_primary));
        let canvas_id = accesskit::NodeId(crate::accessibility_regions::CANVAS_WIDGET_ID);
        let mut root = accesskit::Node::new(accesskit::Role::Window);
        root.set_children(vec![canvas_id]);
        let mut tree = accesskit::TreeUpdate {
            nodes: vec![
                (accesskit::NodeId(crate::widgets::ROOT_WIDGET_ID.0), root),
                (canvas_id, accesskit::Node::new(accesskit::Role::Canvas)),
            ],
            tree: None,
            tree_id: accesskit::TreeId::ROOT,
            focus: accesskit::NodeId(crate::accessibility_regions::CANVAS_WIDGET_ID),
        };
        extend(&mut tree, &state, &held);
        let item = tree
            .nodes
            .iter()
            .find(|(_, node)| {
                node.label()
                    .is_some_and(|label| label.ends_with("Page B / B · /b"))
            })
            .unwrap();
        assert_eq!(item.1.bounds().unwrap().x0, f64::from(row.origin.x));
        let drop = held
            .target_for_release(state.editor_ui.prototype_link.draft().unwrap())
            .cloned();
        assert!(model::release(&mut state, drop.as_ref()));
        let committed = Layout::from_editor(&state, &scene, size, 10).unwrap();
        assert_eq!(
            committed.shown_rows().next().map(|(_, _, rect)| rect),
            Some(row)
        );
        assert!(
            committed.target_at(target).is_none(),
            "the passive marker never captures a release"
        );
    }
}

#[test]
fn tray_can_scroll_to_the_last_qualified_screen_without_switching_pages() {
    let (mut state, scene) = fixture();
    let mut doc = serde_json::to_value(&state.doc).unwrap();
    for index in 0..16 {
        doc["pages"].as_array_mut().unwrap().push(json!({
            "id": format!("extra-page-{index}"), "name":"Another page",
            "children":[{"id":format!("extra-frame-{index}"),"type":"frame","name":"Screen","screen":format!("/extra-{index}")}]
        }));
    }
    state.replace_document(serde_json::from_value(doc).unwrap());
    state.set_single_selection(NodeId::new("r141-go-b"));
    let size = (760.0, 760.0);
    center_source(&mut state, size, 0.8);
    let idle = Layout::from_editor(&state, &scene, size, 10).unwrap();
    state
        .editor_ui
        .prototype_link
        .begin(idle.context, center(idle.handle));
    let held = Layout::from_editor(&state, &scene, size, 10).unwrap();
    assert!(!held
        .shown_rows()
        .any(|(_, screen, _)| screen.route == "/extra-15"));
    assert!(state
        .editor_ui
        .prototype_link
        .scroll(1_000_000.0, held.scroll_limit()));
    let held = Layout::from_editor(&state, &scene, size, 10).unwrap();
    let (_, _, last) = held.shown_rows().last().unwrap();
    assert_eq!(
        held.target_at(center(last)).unwrap().page_id,
        "extra-page-15"
    );
    assert_eq!(state.ui.active_page_index, 0);
    assert_eq!(state.selection.anchor.as_str(), "r141-go-b");
    assert!(!state.history.can_undo());
}

#[test]
fn layout_uses_live_scene_identity_and_ancestor_transform() {
    let (mut state, mut scene) = fixture();
    let size = (1100.0, 760.0);
    center_source(&mut state, size, 1.0);
    let idle = Layout::from_editor(&state, &scene, size, 10).unwrap();
    let (x, y) = canvas::canvas_origin(&state);
    let pan = Point2D::new(x + state.viewport.pan_x, y + state.viewport.pan_y);
    assert_eq!(idle.anchor, pan + Point2D::new(250.0, 250.0));
    scene.pages[0].children[0].rotation = std::f32::consts::FRAC_PI_2;
    let rotated = Layout::from_editor(&state, &scene, size, 10).unwrap();
    // Parent center (204,201) rotates the child's right midpoint (250,250).
    assert!((rotated.anchor - pan - Point2D::new(155.0, 247.0)).length() < 0.01);
    scene.pages[0].id = "stale-page".into();
    assert!(Layout::from_editor(&state, &scene, size, 10).is_none());
    state.editor_ui.enter_preview();
    assert!(!available(&state, 10));
}
