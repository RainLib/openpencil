use super::*;
use crate::widgets::{
    layer_context_flow,
    layer_context_menu::{LayerContextAction as A, LayerContextMenu},
    AlignToolbar, PropertyPanelAction,
};
use crate::Point2D;
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::{LayerContextMenuState, LayerContextTarget};
use op_editor_core::NodeId as OpId;

const SOURCE: &str = include_str!("../../../../../docs/testing/r95-move-alignment/fixture.op");
const PANEL: Rect = Rect::xywh(591.0, 52.0, 221.0, 600.0);
const CANVAS: Rect = Rect::xywh(0.0, 52.0, 591.0, 600.0);

fn selected(ids: &[&str]) -> EditorState {
    let mut state =
        EditorState::from_document(op_pen_loader::load_canonical(SOURCE).unwrap().value);
    state.editor_ui.home.hide();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    for id in ids {
        state.toggle_selection(OpId::new(*id));
    }
    state
}

fn pos(state: &EditorState, id: &str) -> (f64, f64) {
    let base = op_editor_core::walkers::find_node(state.active_children(), &OpId::new(id))
        .unwrap()
        .base();
    (base.x.unwrap(), base.y.unwrap())
}

#[test]
fn supported_move_replaces_the_rail_with_the_same_order_and_hit_bounds() {
    for ids in [&["a", "b"][..], &["a", "oval"][..], &["a", "label"][..]] {
        let state = selected(ids);
        let panel = PropertyPanel::for_selection(&state).unwrap();
        assert!(supported(&state));
        assert!(AlignToolbar::for_canvas_region(CANVAS, &state).is_none());
        let (section, true, None) = panel.alignment_section(PANEL).unwrap() else {
            panic!("expected the unfocused Move row")
        };
        let id = NodeId(panel.id.0);
        let mut tree = TreeUpdate {
            tree: None,
            tree_id: accesskit::TreeId::ROOT,
            focus: id,
            nodes: vec![(id, Node::new(Role::Group))],
        };
        alignment_input::extend(&mut tree, &state, &panel, PANEL);
        assert_eq!(tree.nodes[0].1.children().len(), 6);
        for (((action, rect), (id, item)), label) in
            section.actions().zip(tree.nodes.iter().skip(1)).zip([
                "Align left",
                "Align center",
                "Align right",
                "Align top",
                "Align middle",
                "Align bottom",
            ])
        {
            let p = rect.origin + rect.size * 0.5;
            assert_eq!(rect.origin.y, 129.0);
            assert_eq!(rect.size.y, 24.0);
            assert_eq!(tree.nodes[0].1.children()[(id.0 - 2030) as usize], *id);
            assert_eq!(item.label(), Some(label));
            assert!(item.supports_action(Action::Click));
            assert_eq!(panel.hit_test_action(PANEL, p), Some(action));
        }
        assert_eq!(
            panel.hit_test_action(PANEL, Point2D::new(702.0, 141.0)),
            None,
            "6px gutter"
        );
        if panel.aggregate_move_alignment() {
            let code = code_rect(PANEL);
            assert_eq!(
                panel.hit_test_action(PANEL, code.origin + code.size * 0.5),
                Some(PropertyPanelAction::SetPropertyTab(PropertyTab::Code))
            );
        }
    }
}

#[test]
fn automatic_text_owns_the_inspector_row_and_context_distribution_requests_layout() {
    for growth in [TextGrowth::Auto, TextGrowth::FixedWidth] {
        let mut state = selected(&["a", "b", "label"]);
        let node = op_editor_core::walkers::find_node_mut(
            state.active_children_mut(),
            &OpId::new("label"),
        )
        .unwrap();
        let PenNode::Text(text) = node else {
            panic!("fixture text")
        };
        if growth == TextGrowth::Auto {
            text.width = None;
        }
        text.height = None;
        text.text_growth = Some(growth);
        assert!(supported(&state) && uses_scene(&state));
        assert!(AlignToolbar::for_canvas_region(CANVAS, &state).is_none());
        let panel = PropertyPanel::for_selection(&state).unwrap();
        assert!(panel
            .alignment_section(PANEL)
            .is_some_and(|(_, enabled, _)| enabled));
        let original = state.doc.clone();
        let mut next_id = 100;
        let step = layer_context_flow::apply_layer_context_action(
            &mut state,
            &mut next_id,
            A::DistributeHorizontal,
            LayerContextTarget::Layer(OpId::new("a")),
            0,
            (820.0, 900.0),
        );
        assert_eq!(
            step,
            layer_context_flow::LayerContextStep::AlignSelection(AlignAction::DistributeH)
        );
        assert_eq!(
            state.doc, original,
            "the state-only dispatch cannot use authored guesses"
        );
    }
}

#[test]
fn locked_rotated_path_and_hidden_inspector_retain_the_previous_fallback() {
    for ids in [&["a", "locked"][..], &["a", "path"][..]] {
        let mut state = selected(ids);
        assert!(!supported(&state));
        assert!(AlignToolbar::for_canvas_region(CANVAS, &state).is_some());
        assert!(PropertyPanel::for_selection(&state)
            .unwrap()
            .alignment_section(PANEL)
            .is_none());
        state.tool = Tool::Scale;
        assert!(AlignToolbar::for_canvas_region(CANVAS, &state).is_none());
    }
    let mut state = selected(&["a", "b"]);
    state.editor_ui.preserve_authored_geometry = true;
    assert!(!supported(&state));
    assert!(AlignToolbar::for_canvas_region(CANVAS, &state).is_some());
    state.editor_ui.preserve_authored_geometry = false;
    state.editor_ui.property_panel_collapsed = true;
    assert!(!supported(&state));
    assert!(AlignToolbar::for_canvas_region(CANVAS, &state).is_some());
    state.editor_ui.property_panel_collapsed = false;
    state.active_children_mut()[1].base_mut().rotation = Some(30.0);
    assert!(!supported(&state));
    assert!(AlignToolbar::for_canvas_region(CANVAS, &state).is_some());
}

#[test]
fn mixed_alignment_commits_once_and_focus_cannot_follow_the_same_anchor_into_another_batch() {
    let mut state = selected(&["a", "oval"]);
    let original = state.doc.clone();
    let p = PropertyPanel::for_selection(&state).unwrap();
    let action = p.hit_test_action(PANEL, Point2D::new(622.0, 141.0));
    let Some(PropertyPanelAction::Shape(action)) = action else {
        panic!("missing alignment action")
    };
    shape::apply(&mut state, action);
    assert_eq!(pos(&state, "oval"), (-230.0, 100.0));
    assert_eq!(alignment_input::focused(&state), Some(AlignAction::Left));
    state.selection.set[0] = OpId::new("b");
    assert_eq!(alignment_input::focused(&state), None);
    assert_eq!(state.history.past.len(), 1);
    assert!(state.undo());
    assert_eq!(state.doc, original);
}

#[test]
fn distribute_has_one_history_step_and_booleans_keep_their_menu_rows() {
    let mut state = selected(&["a", "b", "oval"]);
    let original = state.doc.clone();
    let target = LayerContextTarget::Layer(OpId::new("a"));
    let menu = LayerContextMenu::for_state(
        &state,
        LayerContextMenuState {
            target: target.clone(),
            canvas_paste_point: None,
            anchor_x: 50.0,
            anchor_y: 80.0,
            menu: Default::default(),
        },
    );
    for command in [
        A::DistributeHorizontal,
        A::DistributeVertical,
        A::BooleanUnion,
        A::BooleanSubtract,
        A::BooleanIntersect,
        A::BooleanExclude,
    ] {
        assert!(menu
            .rows()
            .any(|(action, _, enabled)| enabled && action == command));
    }
    let mut next_id = 100;
    layer_context_flow::apply_layer_context_action(
        &mut state,
        &mut next_id,
        A::DistributeHorizontal,
        target,
        0,
        (820.0, 900.0),
    );
    assert_eq!(pos(&state, "oval"), (-159.0, 100.0));
    assert_eq!(state.history.past.len(), 1);
    assert!(state.undo());
    assert_eq!(state.doc, original);
}
