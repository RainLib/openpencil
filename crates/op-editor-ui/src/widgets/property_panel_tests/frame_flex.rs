use crate::widgets::property_panel::shape::{ShapeAction, ShapeLayout};
use crate::widgets::property_panel::{LayoutAlignValue, LayoutJustifyValue, PropertyPanel};
use crate::widgets::property_panel_dispatch::{apply_property_action, PropertyActionContext};
use crate::widgets::property_panel_test_support::{state_from, CountingBackend};
use crate::widgets::{PaintCx, PropertyPanelAction as A, Widget};
use crate::{Point2D, Rect};
use op_editor_core::{
    property_panel_state::InspectorDisclosure, EditorState, NodeId, PropertyFocus,
};

fn vertical_frame() -> EditorState {
    let fixture = include_str!("../../../../../docs/testing/r84-inspector/fixture.op")
        .replace("\"layout\": \"none\"", "\"layout\": \"vertical\"");
    let mut state = state_from(&fixture);
    state.editor_ui.home.hide();
    state.set_single_selection(NodeId::new("r84-frame"));
    state
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

fn apply(state: &mut EditorState, action: &A) {
    let _ = apply_property_action(
        state,
        action,
        PropertyActionContext {
            now_ms: 0,
            resolved_sizing_fallback: None,
            resolved_text_box: (None, None),
            image_adjustment_drag: &mut None,
            effect_radius_drag: &mut None,
        },
    );
}

#[test]
fn frame_flex_uses_one_direction_row_and_only_real_alignment_cells() {
    let state = vertical_frame();
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let visible = panel.visible_sections();
    for [x, bottom] in [[1069.0, 1021.0], [591.0, 892.0]] {
        let rail = Rect::xywh(x, 52.0, 221.0, bottom - 52.0);
        let layout = ShapeLayout::new(rail, visible).unwrap();
        let details = layout.frame_flex.unwrap();
        assert!(layout.flex.is_none(), "no second direction/header block");
        assert_eq!(
            (layout.layout, layout.dimensions(), layout.appearance),
            (345.0, 568.0, 651.0)
        );
        let controls = layout.action_rects(visible, &panel.snapshot.interactions, false);
        assert_eq!(
            controls
                .iter()
                .filter(|(a, _)| matches!(a, A::SetFlexLayout(_)))
                .count(),
            3
        );

        for (index, axis) in [
            (0, (LayoutJustifyValue::Start, LayoutAlignValue::Start)),
            (2, (LayoutJustifyValue::End, LayoutAlignValue::End)),
        ] {
            assert_eq!(
                panel.hit_test_action(rail, center(details.grid_cell(index, index))),
                Some(A::SetLayoutAlignment {
                    justify: axis.0,
                    align: axis.1
                })
            );
        }
        let first = details.grid_cell(0, 0);
        for point in [
            center(first) + Point2D::new(first.size.x / 2.0 + 2.0, 0.0),
            center(first) + Point2D::new(0.0, first.size.y / 2.0 + 2.0),
        ] {
            assert_eq!(panel.hit_test_action(rail, point), None);
            assert_eq!(panel.hit_test(rail, point), None);
        }
        for (focus, y) in [
            (PropertyFocus::LayoutGap, 428.0),
            (PropertyFocus::PaddingTop, 522.0),
            (PropertyFocus::SizeW, 568.0),
        ] {
            let (_, field) = layout
                .input_rects(visible, &panel.snapshot.interactions)
                .into_iter()
                .find(|(f, _)| *f == focus)
                .unwrap();
            assert_eq!(field.origin.y, y);
            assert_eq!(panel.hit_test(rail, center(field)), Some(focus));
        }
    }

    let mut backend = CountingBackend::default();
    panel.paint(
        &mut PaintCx {
            backend: &mut backend,
        },
        Rect::xywh(1069.0, 52.0, 221.0, 969.0),
    );
    assert!(!backend
        .texts
        .iter()
        .any(|label| label.as_str() == panel.labels.flex_layout));
    assert!(backend
        .texts
        .iter()
        .any(|label| label.as_str() == panel.labels.size));
}

#[test]
fn frame_flex_disclosure_is_view_only_and_alignment_undo_restores_both_axes() {
    let mut state = vertical_frame();
    let saved = serde_json::to_value(&state.doc).unwrap();
    let before = state.document_revision();
    let rail = Rect::xywh(591.0, 52.0, 221.0, 840.0);
    let toggle = A::Shape(ShapeAction::Toggle(InspectorDisclosure::Layout));
    assert!(!state.history.can_undo());
    for open in [false, true] {
        apply(&mut state, &toggle);
        let panel = PropertyPanel::for_selection(&state).unwrap();
        let layout = ShapeLayout::new(rail, panel.visible_sections()).unwrap();
        assert_eq!(layout.frame_flex.is_some(), open);
        assert_eq!(layout.dimensions(), if open { 568.0 } else { 433.0 });
        assert_eq!(serde_json::to_value(&state.doc).unwrap(), saved);
        assert_eq!(state.document_revision(), before);
        assert!(!state.history.can_undo());
    }

    let panel = PropertyPanel::for_selection(&state).unwrap();
    let layout = ShapeLayout::new(rail, panel.visible_sections()).unwrap();
    let end = center(layout.frame_flex.unwrap().grid_cell(2, 2));
    let action = panel.hit_test_action(rail, end).unwrap();
    apply(&mut state, &action);
    let edited = PropertyPanel::for_selection(&state).unwrap();
    assert_eq!(edited.snapshot.layout_align, LayoutAlignValue::End);
    assert_eq!(edited.snapshot.layout_justify, LayoutJustifyValue::End);
    assert!(state.undo());
    assert_eq!(serde_json::to_value(&state.doc).unwrap(), saved);
    assert!(!state.history.can_undo());
}

#[test]
fn frame_flex_traversing_a_default_padding_draft_does_not_author_padding() {
    use crate::widgets::property_panel_commit::{commit_property_focus, seed_workspace_input};

    let mut state = vertical_frame();
    let saved = serde_json::to_value(&state.doc).unwrap();
    let revision = state.document_revision();
    seed_workspace_input(&mut state, PropertyFocus::PaddingTop, "0".into(), 10);
    assert!(commit_property_focus(&mut state, |_| Ok(())));
    assert_eq!(serde_json::to_value(&state.doc).unwrap(), saved);
    assert_eq!(state.document_revision(), revision);
    assert!(!state.history.can_undo());

    seed_workspace_input(&mut state, PropertyFocus::PaddingTop, "12".into(), 20);
    assert!(commit_property_focus(&mut state, |_| Ok(())));
    assert_ne!(serde_json::to_value(&state.doc).unwrap(), saved);
    assert!(state.undo());
    assert_eq!(serde_json::to_value(&state.doc).unwrap(), saved);
}

#[test]
fn frame_flex_scrolled_hit_and_ime_anchor_follow_the_same_field() {
    let mut state = vertical_frame();
    state.editor_ui.property_panel_scroll.offset = 180.0;
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let rail = Rect::xywh(591.0, 52.0, 221.0, 840.0);
    let scrolled = panel.scrolled_rect(rail);
    let (gap, inset) = crate::widgets::property_panel::shape::frame_flex_ime_rect(
        &panel,
        scrolled,
        PropertyFocus::LayoutGap,
    )
    .unwrap();
    assert_eq!(gap.origin.y, 428.0 - 180.0);
    assert_eq!(inset, 10.0);
    assert_eq!(
        panel.hit_test(rail, center(gap)),
        Some(PropertyFocus::LayoutGap)
    );
}
