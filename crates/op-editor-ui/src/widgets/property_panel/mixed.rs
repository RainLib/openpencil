//! The common editable subset of a workspace Text + Rectangle selection.

use super::{shape, shape_paint, PropertyPanel};
use crate::util::format_panel_number;
use crate::widgets::PaintCx;
use crate::Rect;
use jian_ops_schema::node::{NumberOrExpression, PenNode};
use op_editor_core::walkers::{
    find_node, find_node_mut, find_parent_and_index, is_flow_child_of_flex,
};
use op_editor_core::{EditorState, PenNodeExt, PropertyFocus as F, PropertyTab};

pub(crate) const FILL_SUMMARY_HEIGHT: f32 = 68.0;

#[derive(Debug)]
pub(crate) struct MixedFields {
    uniform: [Option<f64>; 6],
    pub(super) properties_editable: bool,
    pub(super) position_editable: bool,
    pub(super) opacity_editable: bool,
    mixed_fills: bool,
}

impl MixedFields {
    pub(super) fn from_state(state: &EditorState) -> Option<Self> {
        if state.selection_count() < 2
            || !crate::widgets::editor_workspace::active(state)
            || state.editor_ui.effective_property_tab() != PropertyTab::Design
        {
            return None;
        }
        let active = state.active_children();
        let mut values = None;
        let (mut saw_text, mut saw_rect, mut editable, mut same_space) = (false, false, true, true);
        let mut first_parent = None;
        let mut first_fills = None;
        let mut mixed_fills = false;
        let mut numeric_opacity = true;
        for id in &state.selection.set {
            let node = find_node(active, id)?;
            match node {
                PenNode::Text(_) => saw_text = true,
                PenNode::Rectangle(_) => saw_rect = true,
                _ => return None,
            }
            editable &= state.is_editable(id);
            let parent = find_parent_and_index(active, id)?.0;
            same_space &= !is_flow_child_of_flex(active, id)
                && first_parent.as_ref().is_none_or(|first| *first == parent);
            first_parent.get_or_insert(parent);
            let fills = op_editor_core::fills::node_fills(node);
            mixed_fills |= first_fills.is_some_and(|first| first != fills);
            first_fills.get_or_insert(fills);

            let current = FIELDS.map(|f| number(node, f));
            numeric_opacity &= current[3].is_some();
            let uniform = values.get_or_insert(current);
            for (slot, value) in uniform.iter_mut().zip(current) {
                if slot.is_some_and(|old| value.is_none_or(|next| !same(old, next))) {
                    *slot = None;
                }
            }
        }
        (saw_text && saw_rect).then_some(Self {
            uniform: values?,
            properties_editable: editable,
            position_editable: editable && same_space,
            opacity_editable: editable && numeric_opacity,
            mixed_fills,
        })
    }

    pub(crate) fn value(&self, field: F) -> Option<String> {
        self.uniform_number(field)
            .map(|number| format_panel_number(number as f32))
    }

    fn uniform_number(&self, field: F) -> Option<f64> {
        self.uniform[FIELDS.iter().position(|f| *f == field)?]
    }

    pub(crate) fn initial_draft(&self, field: F) -> String {
        // Compact display rounds, but focusing and blurring must not.
        self.uniform_number(field)
            .map(|number| number.to_string())
            .unwrap_or_default()
    }

    pub(super) fn editable(&self, field: F) -> bool {
        match field {
            F::PositionX | F::PositionY => self.position_editable,
            F::Rotation => self.properties_editable,
            F::Opacity => self.opacity_editable,
            _ => false,
        }
    }
}

const FIELDS: [F; 6] = [
    F::PositionX,
    F::PositionY,
    F::Rotation,
    F::Opacity,
    F::SizeW,
    F::SizeH,
];

fn number(node: &PenNode, field: F) -> Option<f64> {
    let b = node.base();
    match field {
        F::PositionX => Some(b.x.unwrap_or_default()),
        F::PositionY => Some(b.y.unwrap_or_default()),
        F::Rotation => Some(b.rotation.unwrap_or_default()),
        F::Opacity => match b.opacity.as_ref() {
            None => Some(100.0),
            Some(NumberOrExpression::Number(value)) => Some(value * 100.0),
            _ => None,
        },
        F::SizeW => node.width_px(),
        F::SizeH => node.height_px(),
        _ => unreachable!("not a common numeric field"),
    }
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.000_01
}

/// Validate the full selection before writing. A single draft becomes one
/// history entry and never silently edits only the unlocked/anchor layer.
pub(crate) fn commit(state: &mut EditorState, field: F, draft: &str) {
    if !MixedFields::from_state(state).is_some_and(|fields| fields.editable(field)) {
        return;
    }
    let Ok(value) = draft.trim().parse::<f64>() else {
        return;
    };
    if !value.is_finite() || value.abs() > f32::MAX as f64 {
        return;
    }
    let value = if field == F::Opacity {
        value.clamp(0.0, 100.0)
    } else {
        value
    };
    let ids: Vec<_> = state
        .selection
        .set
        .iter()
        .filter(|id| {
            find_node(state.active_children(), id)
                .and_then(|node| number(node, field))
                .is_some_and(|old| !same(old, value))
        })
        .cloned()
        .collect();
    if ids.is_empty() {
        return;
    }
    let before = state.snapshot_for_history();
    for id in ids {
        let base = find_node_mut(state.active_children_mut(), &id)
            .expect("all selected nodes were resolved before the batch")
            .base_mut();
        match field {
            F::PositionX => base.x = Some(value),
            F::PositionY => base.y = Some(value),
            F::Rotation => base.rotation = Some(value),
            F::Opacity => base.opacity = Some(NumberOrExpression::Number(value / 100.0)),
            _ => unreachable!("unsupported field was filtered before writing"),
        }
    }
    state.history_push_past(before);
}

pub(super) fn paint_fill_summary(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    profile: &MixedFields,
    rect: Rect,
    y: f32,
) -> f32 {
    let t = &panel.theme;
    shape_paint::header_label(cx, t, rect, y, panel.labels.fill);
    let message = if profile.mixed_fills {
        super::shape_style::control_text(panel.locale, "Mixed fills", "混合填充")
    } else {
        super::shape_style::control_text(panel.locale, "Edit fills per layer", "逐层编辑填充")
    };
    shape_paint::text(
        cx,
        shape::row(rect, y + 34.0),
        message,
        0.0,
        11.0,
        t.muted_foreground,
    );
    let end = y + FILL_SUMMARY_HEIGHT;
    shape_paint::divider(cx, t, rect, end);
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::NodeId;

    fn fixture(mutate: impl FnOnce(&mut serde_json::Value)) -> EditorState {
        let mut doc = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/testing/fixtures/editor-text-inspector.op"
        )))
        .unwrap();
        mutate(&mut doc);
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
        state.editor_ui.home.hide();
        state.set_single_selection(NodeId::new("studio-text"));
        state.toggle_selection(NodeId::new("studio-rect"));
        state
    }

    #[test]
    fn mixed_values_do_not_inherit_the_anchor_and_repeated_values_do_not_add_undo() {
        let mut state = fixture(|_| {});
        let fields = MixedFields::from_state(&state).unwrap();
        assert!(fields.editable(F::PositionX) && fields.editable(F::Opacity));
        assert_eq!(fields.value(F::PositionX), None);
        assert_eq!(fields.value(F::Opacity), None);
        assert_eq!(fields.value(F::Rotation).as_deref(), Some("0"));
        commit(&mut state, F::PositionX, "111");
        let fields = MixedFields::from_state(&state).unwrap();
        assert_eq!(fields.value(F::PositionX).as_deref(), Some("111"));
        commit(&mut state, F::PositionX, "111");
        commit(&mut state, F::Opacity, "NaN");
        commit(&mut state, F::SizeW, "42");
        assert_eq!(state.history.past.len(), 1);
    }

    #[test]
    fn opening_a_uniform_fractional_value_does_not_round_the_document() {
        let mut state = fixture(|doc| {
            let children = &mut doc["pages"][0]["children"][0]["children"];
            for child in children.as_array_mut().unwrap().iter_mut().take(2) {
                child["x"] = 68.1234567.into();
            }
        });
        let panel = PropertyPanel::for_selection(&state).unwrap();
        let draft =
            crate::widgets::property_panel_commit::property_focus_initial(F::PositionX, &panel);
        assert_eq!(draft, "68.1234567");
        commit(&mut state, F::PositionX, &draft);
        assert!(state.history.past.is_empty());
    }

    #[test]
    fn incompatible_local_coordinates_and_locked_nodes_do_not_partially_edit() {
        let mut separate = fixture(|doc| {
            let roots = doc["pages"][0]["children"].as_array_mut().unwrap();
            let rect = roots[0]["children"].as_array_mut().unwrap().remove(1);
            roots.push(rect);
        });
        let fields = MixedFields::from_state(&separate).unwrap();
        assert!(!fields.editable(F::PositionX) && fields.editable(F::Opacity));
        commit(&mut separate, F::PositionX, "111");
        assert!(separate.history.past.is_empty());

        let mut locked = fixture(|doc| {
            doc["pages"][0]["children"][0]["children"][1]["locked"] = true.into();
        });
        let fields = MixedFields::from_state(&locked).unwrap();
        assert!(!fields.editable(F::PositionX) && !fields.editable(F::Opacity));
        commit(&mut locked, F::Opacity, "72");
        assert!(locked.history.past.is_empty());
    }
}
