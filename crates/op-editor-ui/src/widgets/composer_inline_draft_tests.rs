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
    let mut panel = AIChatPlaceholder::from_editor(&state);
    panel.workbench = false; // This path still displays references inline.
    let rect = Rect::xywh(61.0, 855.5, 410.0, 21.0);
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
    let mut panel = AIChatPlaceholder::from_editor(&state);
    panel.workbench = false;
    let rect = Rect::xywh(256.0, 984.5, 498.0, 21.0);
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
    assert!((caret_rect(&panel, rect).origin.x - boxes[1].origin.x - boxes[1].size.x).abs() < 0.01);
}

#[test]
fn workbench_paints_files_between_typed_fragments_and_wraps_them_like_text() {
    let mut state = editor();
    state.sync_chat_draft_layers(1);
    state.chat.focus_input_at_end(1);
    let file = || op_editor_core::chat::ChatAttachment {
        name: "officecli-workspace.pen".into(),
        media_type: "application/json".into(),
        data: b"{}".to_vec(),
    };
    assert!(state.chat.add_attachment(file()));
    assert!(state.chat.insert_input_text(" 1312 ", 2));
    assert!(state.chat.add_attachment(file()));
    assert!(state.chat.insert_input_text(" 自定义 text", 3));
    let panel = AIChatPlaceholder::from_editor(&state);
    assert!(panel.workbench);
    let rect = Rect::xywh(10.0, 10.0, 640.0, 75.0);
    let mut backend = CaptureBackend::default();
    paint(
        &panel,
        &mut PaintCx {
            backend: &mut backend,
        },
        rect,
        true,
    );
    let boxes = layer_boxes(&View::new(&panel, rect, None));
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].origin.y, boxes[1].origin.y);
    assert!(boxes[0].origin.x + boxes[0].size.x < boxes[1].origin.x);
    let labels: Vec<_> = backend.texts.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(
        labels,
        [
            "officecli-workspace.pen",
            " 1312 ",
            "officecli-workspace.pen",
            " 自定义 text"
        ]
    );

    let narrow = Rect::xywh(10.0, 10.0, 210.0, 75.0);
    let boxes = layer_boxes(&View::new(&panel, narrow, None));
    assert!(boxes[0].origin.y < boxes[1].origin.y);
    assert!(boxes
        .iter()
        .all(|chip| chip.origin.x + chip.size.x <= narrow.origin.x + narrow.size.x));
}

#[test]
fn an_attachment_only_draft_does_not_paint_the_empty_placeholder_over_the_token() {
    let mut state = editor();
    state.sync_chat_draft_layers(1);
    assert!(state
        .chat
        .add_attachment(op_editor_core::chat::ChatAttachment {
            name: "notes.pen".into(),
            media_type: "text/plain".into(),
            data: vec![1],
        }));
    let panel = AIChatPlaceholder::from_editor(&state);
    let mut backend = CaptureBackend::default();
    paint(
        &panel,
        &mut PaintCx {
            backend: &mut backend,
        },
        Rect::xywh(0.0, 0.0, 360.0, 21.0),
        false,
    );
    assert_eq!(
        backend
            .texts
            .iter()
            .map(|(label, _)| label.as_str())
            .collect::<Vec<_>>(),
        ["notes.pen"]
    );
}
