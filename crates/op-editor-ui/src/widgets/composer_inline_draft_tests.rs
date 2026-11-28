use super::*;
use crate::widgets::test_capture_backend::CaptureBackend;
use op_editor_core::NodeId;

fn editor() -> EditorState {
    let incoming = jian_ops_schema::load_str(include_str!(
        "../../../../docs/testing/r110-draft-context/fixture.op"
    ))
    .unwrap();
    let mut state = EditorState::from_document(incoming.value);
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state
}

fn layer_boxes(view: &View) -> Vec<Rect> {
    view.layout
        .rows
        .iter()
        .enumerate()
        .flat_map(|(i, row)| {
            row.fragments
                .iter()
                .filter_map(move |fragment| match *fragment {
                    Fragment::Layer { x, w, .. } => Some(view.layer_rect(i, x, w)),
                    Fragment::Text { .. } => None,
                })
        })
        .collect()
}

#[test]
fn interleaves_measured_glyphs_with_inline_label_and_both_hit_edges() {
    let mut state = editor();
    state.chat.set_input_text("draft AB");
    state.set_single_selection(NodeId::new("r110-a"));
    state.toggle_selection(NodeId::new("r110-b"));
    state.sync_chat_draft_layers(0);
    let dock = Rect::xywh(20.0, 844.0, 551.0, 44.0);
    let panel = AIChatPlaceholder::from_editor(&state);
    let rect = panel.input_text_rect(dock);
    assert_eq!(rect, Rect::xywh(61.0, 855.5, 410.0, 21.0));
    let mut backend = CaptureBackend::default();
    paint(
        &panel,
        &mut PaintCx {
            backend: &mut backend,
        },
        rect,
        false,
    );
    let boxes = layer_boxes(&View::new(&panel, rect, None));
    assert_eq!(boxes.len(), 1);
    let atom = boxes[0];
    assert!((atom.origin.y - 856.55).abs() < 0.001);
    assert_eq!(atom.size.y, 16.0);
    assert_eq!(
        atom.origin.x,
        rect.origin.x + measure(&mut backend, "draft AB")
    );
    assert_eq!(
        backend
            .texts
            .iter()
            .map(|(s, _)| s.as_str())
            .collect::<Vec<_>>(),
        ["draft AB", "2 nodes"]
    );
    assert!(!backend.svg_strokes.is_empty());
    let y = atom.origin.y + atom.size.y / 2.0;
    assert_eq!(
        hit(&panel, rect, Point2D::new(atom.origin.x + 1.0, y)),
        AIChatHit::SelectDraftLayer(8, 8)
    );
    assert_eq!(
        hit(
            &panel,
            rect,
            Point2D::new(atom.origin.x + atom.size.x - 1.0, y)
        ),
        AIChatHit::SelectDraftLayer(8, 9)
    );
    assert_eq!(
        hit(
            &panel,
            rect,
            Point2D::new(atom.origin.x + atom.size.x + 3.0, y)
        ),
        AIChatHit::SelectInputText(9)
    );
}

#[test]
fn pinned_layer_stays_before_text_and_the_new_live_layer_is_after_text() {
    let mut state = editor();
    state.set_single_selection(NodeId::new("r110-a"));
    state.sync_chat_draft_layers(0);
    state.chat.focus_input_at_end(0);
    state.chat.insert_input_text(" tail", 1);
    state.set_single_selection(NodeId::new("r110-b"));
    state.sync_chat_draft_layers(2);
    let panel = AIChatPlaceholder::from_editor(&state);
    let rect = panel.input_text_rect(Rect::xywh(215.0, 973.0, 639.0, 44.0));
    let mut backend = CaptureBackend::default();
    paint(
        &panel,
        &mut PaintCx {
            backend: &mut backend,
        },
        rect,
        true,
    );
    let labels: Vec<&str> = backend.texts.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(labels, ["Rectangle", " tail", "Second Rectangle"]);
    let boxes = layer_boxes(&View::new(&panel, rect, None));
    assert_eq!(boxes[0].origin.x, 256.0);
    let width = measure(&mut backend, " tail");
    assert!((boxes[1].origin.x - boxes[0].origin.x - boxes[0].size.x - width).abs() < 0.01);
    assert!(
        (panel
            .input_caret_rect(Rect::xywh(215.0, 973.0, 639.0, 44.0))
            .origin
            .x
            - boxes[1].origin.x
            - boxes[1].size.x)
            .abs()
            < 0.01
    );
}
