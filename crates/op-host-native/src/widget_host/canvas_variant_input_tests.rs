use super::*;
use crate::backend::{NativeBackend, NativeFrameBackend};
use op_editor_core::{component_variants::ComponentVariantSet, EditorState, NodeId, Tool};

const W: i32 = 1298;
const H: i32 = 1029;
const VIEW: (f32, f32) = (W as f32, H as f32);

fn render(host: &mut WidgetHostNative) -> Vec<u8> {
    let mut backend = NativeBackend::with_dpi(1.0);
    let mut surface = skia_safe::surfaces::raster_n32_premul((W, H)).unwrap();
    {
        let mut frame = NativeFrameBackend::new(&mut backend, surface.canvas());
        host.paint(&mut frame, VIEW.0, VIEW.1);
    }
    let mut pixels = vec![0; (W * H * 4) as usize];
    let info = skia_safe::ImageInfo::new(
        (W, H),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        None,
    );
    assert!(surface.read_pixels(&info, &mut pixels, (W * 4) as usize, (0, 0)));
    pixels
}

fn violet(pixels: &[u8], x: i32, y: i32) -> bool {
    let offset = ((y * W + x) * 4) as usize;
    let p = &pixels[offset..offset + 3];
    p[0] > 95 && p[2] > p[0] && p[2].saturating_sub(p[1]) > 40
}

#[test]
fn native_variant_dashes_and_add_share_the_resolved_skia_canvas() {
    let raw = include_str!("../../../../docs/testing/r274-variant-canvas/source.op");
    let mut state = EditorState::from_document(jian_ops_schema::load_str(raw).unwrap().value);
    let source = NodeId::new("source");
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.viewport.pan_x = 386.0;
    state.set_single_selection(source.clone());
    assert!(state.create_component_from_node_name(&source));
    let group = state.create_component_variant_set().unwrap();
    state.clear_selection();
    let mut host = WidgetHostNative::new();
    *host.editor_state_mut() = state;
    host.mark_paint_dirty_for_test();
    let dashed = render(&mut host);
    let (cx, cy, _, _) = host.canvas_region(VIEW.0, VIEW.1);
    let viewport = host.editor_state().viewport;
    let node = host
        .layout_scene
        .active_page()
        .unwrap()
        .find(group.as_str())
        .unwrap();
    assert_eq!(viewport.zoom, 1.0);
    let x = (cx + viewport.pan_x + node.bounds.origin.x).round() as i32;
    let y = (cy + viewport.pan_y + node.bounds.origin.y).round() as i32;
    let top_count = |pixels: &[u8]| {
        (x + 25..x + 309)
            .filter(|x| (y - 1..=y + 1).any(|y| violet(pixels, *x, y)))
            .count()
    };
    let dash_count = top_count(&dashed);
    assert!(
        (140..240).contains(&dash_count),
        "at ({x}, {y}): {dash_count} violet pixels"
    );

    host.editor_state_mut().set_single_selection(group.clone());
    host.mark_paint_dirty_for_test();
    assert_eq!(top_count(&render(&mut host)), 284);
    let tree = host.accessibility_tree_update(VIEW.0, VIEW.1);
    let (id, plus) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Add variant"))
        .unwrap();
    let button = plus.bounds().unwrap();
    assert_eq!(button.x1 - button.x0, 19.0);
    let x = ((button.x0 + button.x1) * 0.5) as f32;
    let y = ((button.y0 + button.y1) * 0.5) as f32;
    let before = host.editor_state().doc.clone();
    let history = host.editor_state().history.past.len();
    assert!(host.apply_press(x, y, VIEW.0, VIEW.1));
    assert_eq!(host.editor_state().history.past.len(), history + 1);
    assert!(!host.is_dragging_node());
    let _ = host.apply_release_with_viewport(VIEW.0, VIEW.1);
    assert_eq!(host.editor_state().history.past.len(), history + 1);
    let model = ComponentVariantSet::from_group(&host.editor_state().active_children()[0]).unwrap();
    assert_eq!(model.axes[0].values[2], "Frame 1-3");
    assert_eq!(
        host.editor_state().selection.anchor.as_str(),
        model.members[2].component_id
    );
    assert!(host.editor_state_mut().undo());
    assert_eq!(host.editor_state().doc, before);
    host.mark_paint_dirty_for_test();
    let _ = host.accessibility_tree_update(VIEW.0, VIEW.1);
    assert!(host.apply_a11y_action(id.0, false));
    assert_eq!(host.editor_state().history.past.len(), history + 1);
    host.editor_state_mut().tool = Tool::Hand;
    assert!(!host.apply_a11y_action(id.0, false));
}
