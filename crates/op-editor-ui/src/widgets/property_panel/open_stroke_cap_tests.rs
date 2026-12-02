use super::*;
use crate::widgets::property_panel_layout::{action_button_rects, editable_input_rects};
use crate::widgets::PropertyPanelAction;
use op_editor_core::{EditorCommand, NodeId, PropertyFocus};

fn fixture() -> EditorState {
    let source = include_str!("../../../../../docs/testing/fixtures/editor-open-cap-geometry.op");
    let mut state =
        EditorState::from_document(op_pen_loader::load_canonical(source).unwrap().value);
    state.editor_ui.home.hide();
    state.set_single_selection(NodeId::new("r56-line"));
    state
}

const RAIL: Rect = Rect {
    origin: Point2D::new(1069.0, 52.0),
    size: Point2D::new(221.0, 640.0),
};

fn effect_anchor(panel: &PropertyPanel) -> Rect {
    action_button_rects(
        RAIL,
        panel.visible_sections(),
        &panel.snapshot.effects,
        &panel.snapshot.fills,
        &panel.snapshot.interactions,
    )
    .into_iter()
    .find(|(action, _)| *action == PropertyPanelAction::ToggleEffectAddPicker)
    .unwrap()
    .1
}

#[test]
fn open_stroke_fields_use_measured_anchors_without_affecting_the_legacy_shape() {
    let mut state = fixture();
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    let bare = PropertyPanel::for_selection(&state).unwrap();
    let full = PropertyPanel::for_selection_with_scene(&state, &scene).unwrap();
    let fields = |panel: &PropertyPanel, target: PropertyFocus| {
        editable_input_rects(RAIL, panel.visible_sections(), &panel.snapshot.fills, &[])
            .into_iter()
            .find(|(field, _)| *field == target)
            .unwrap()
            .1
    };
    let width = |panel: &PropertyPanel| fields(panel, PropertyFocus::StrokeWidth);
    let top = width(&bare).origin.y;
    assert_eq!(width(&bare), Rect::xywh(1214.0, top, 60.0, 30.0));
    assert_eq!(width(&full), Rect::xywh(1169.5, top + 46.0, 78.5, 24.0));
    assert_eq!(
        fields(&full, PropertyFocus::StrokeHex),
        Rect::xywh(1085.0, top, 163.0, 24.0)
    );
    let (edge, cap) = edges::rects(&full, RAIL, false).next().unwrap();
    assert_eq!(edge, edges::Edge::Cap);
    assert_eq!(
        cap,
        Rect::xywh(1169.5, width(&full).origin.y + 46.0, 78.5, 24.0)
    );
    let row = OpenCapRow::new(RAIL, width(&full).origin.y);
    assert_eq!(
        row.label,
        Rect::xywh(1169.5, cap.origin.y - 16.0, 78.5, 12.0)
    );
    assert_eq!(
        effect_anchor(&full).origin.y - effect_anchor(&bare).origin.y,
        86.0
    );
    assert_eq!(
        effect_anchor(&full).origin.y - cap.origin.y - cap.size.y,
        20.0
    );
    assert_eq!(full.content_height(RAIL) - bare.content_height(RAIL), 86.0);

    sync_layout(&mut state, &scene, true);
    state.editor_ui.property_panel_scroll.offset = 1000.0;
    let full = PropertyPanel::for_selection_with_scene(&state, &scene).unwrap();
    let cached = PropertyPanel::for_selection(&state).unwrap();
    assert_eq!(cached.content_height(RAIL), full.content_height(RAIL));
    assert_eq!(cached.scrolled_rect(RAIL), full.scrolled_rect(RAIL));
    let shift = cached.effective_scroll(RAIL);
    assert!(shift > 0.0);
    let tip = effect_anchor(&cached).origin + Point2D::new(10.0, 8.0 - shift);
    assert_eq!(
        cached.hit_test_action(RAIL, tip),
        Some(PropertyPanelAction::ToggleEffectAddPicker)
    );
    assert_eq!(
        full.hit_test_action(RAIL, tip),
        cached.hit_test_action(RAIL, tip)
    );
}

#[test]
fn the_layout_fact_cannot_survive_a_selection_or_document_change() {
    let mut state = fixture();
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    sync_layout(&mut state, &scene, true);
    let panel = |state: &EditorState| PropertyPanel::for_selection(state).unwrap();
    let height = panel(&state).content_height(RAIL);
    let visible = |s: &EditorState| panel(s).visible_sections().open_stroke_cap;
    assert!(visible(&state));
    state.set_single_selection(NodeId::new("r56-multi"));
    assert!(!visible(&state));
    sync_layout(&mut state, &scene, false);
    assert!(!visible(&state));

    state.set_single_selection(NodeId::new("r56-line"));
    sync_layout(&mut state, &scene, false);
    assert!(visible(&state));
    assert!(state.apply(EditorCommand::Batch {
        commands: vec![EditorCommand::PatchNodeData {
            node_id: NodeId::new("r56-line"),
            patch_json: r#"{"effects":[{"type":"blur","radius":4}]}"#.to_owned(),
            page_id: None,
        }],
    }));
    assert!(
        !visible(&state),
        "do not reuse a fact stamped before the edit"
    );
    let edited = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    sync_layout(&mut state, &edited, true);
    assert!(!visible(&state));
    assert!(state.undo());
    let restored = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    sync_layout(&mut state, &restored, true);
    assert!(visible(&state));
    assert_eq!(panel(&state).content_height(RAIL), height);
}
