use super::*;
use crate::widgets::property_panel_commit::{self as commit, InspectorTabStop as Stop};
use accesskit::{Action, Node, NodeId as A11yId, Role, TreeId, TreeUpdate};
use op_editor_core::{NodeId, PenNodeExt};

const SVG: &str = include_str!("../../../../../docs/testing/r258-svg-complex/complex-paint.svg");
const RAIL: Rect = Rect {
    origin: Point2D::new(869.0, 50.0),
    size: Point2D::new(221.0, 1050.0),
};

fn node_id(state: &EditorState, name: &str) -> NodeId {
    let node = state.active_children()[0]
        .children()
        .unwrap()
        .iter()
        .find(|node| node.base().name.as_deref() == Some(name))
        .unwrap();
    NodeId::new(node.id_str())
}

fn fixture() -> EditorState {
    let mut state = EditorState::default();
    state.editor_ui.home.hide();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    assert_eq!(
        state.import_svg_named(&mut 1, SVG, (0., 0.), Some("R258")),
        9
    );
    state.set_single_selection(node_id(&state, "inherited-dash"));
    state
}

fn panel(state: &EditorState) -> PropertyPanel {
    PropertyPanel::for_selection(state).unwrap()
}

fn middle(r: Rect) -> Point2D {
    r.origin + 0.5 * r.size
}

fn accessibility_tree(state: &EditorState, panel: &PropertyPanel) -> TreeUpdate {
    let id = A11yId(panel.id.0);
    let mut tree = TreeUpdate {
        tree: None,
        tree_id: TreeId::ROOT,
        focus: id,
        nodes: vec![(id, Node::new(Role::Group))],
    };
    edges::accessibility::extend(&mut tree, state, panel, RAIL);
    accessibility::extend(&mut tree, state, panel, RAIL);
    crate::widgets::property_panel_inner_shadow::accessibility::extend(
        &mut tree,
        state,
        panel,
        RAIL,
        (1100.0, 1100.0),
    );
    tree
}

fn item(tree: &TreeUpdate, id: u64) -> &Node {
    &tree.nodes.iter().find(|(node, _)| node.0 == id).unwrap().1
}

#[test]
fn open_path_stroke_fields_share_responsive_geometry_and_real_hit_targets() {
    let state = fixture();
    let panel = panel(&state);
    for width in [221.0, 198.0] {
        let rail = Rect {
            size: Point2D::new(width, RAIL.size.y),
            ..RAIL
        };
        let layout = Layout::for_panel(&panel, rail).unwrap();
        let geometry = layout.inputs(false, false).collect::<Vec<_>>();
        let field = |focus| geometry.iter().find(|(key, _)| *key == focus).unwrap().1;
        let paint = field(F::StrokeHex);
        let weight = field(F::StrokeWidth);
        let dash = field(F::StrokeDash);
        let gap = field(F::StrokeGap);
        let [(_, position), (_, join), (_, cap), (_, style)] = layout.triggers();
        assert_eq!(position.size.x, (width - 64.0) / 2.0);
        assert_eq!(style.size.x, width - 58.0);
        assert_eq!(gap.origin.x - dash.origin.x - dash.size.x, 6.0);
        assert_eq!(
            [
                weight.origin.y,
                join.origin.y,
                style.origin.y,
                dash.origin.y
            ],
            [1.0, 2.0, 3.0, 4.0].map(|row| paint.origin.y + row * 46.0)
        );
        assert_eq!(position.origin.y, weight.origin.y);
        assert_eq!(join.origin.y, cap.origin.y);
        assert!(geometry
            .iter()
            .all(|(key, r)| r.size.y == 24.0 && panel.hit_test(rail, middle(*r)) == Some(*key)));
        assert_eq!(
            panel.hit_test_action(rail, middle(layout.button(Button::ToggleVisibility))),
            Some(A::PathStroke(Button::ToggleVisibility))
        );
        assert_eq!(
            panel.hit_test_action(rail, middle(layout.button(Button::Remove))),
            Some(A::PathStroke(Button::Remove))
        );
        assert_eq!(
            edges::rects(&panel, rail, false).collect::<Vec<_>>(),
            layout.triggers()
        );
    }
}

#[test]
fn open_path_stroke_accessibility_identifies_fields_and_real_menu_options() {
    let mut state = fixture();
    let tree = accessibility_tree(&state, &panel(&state));
    for (id, name, value) in [
        (2042, "Stroke opacity", "100"),
        (2043, "Weight", "8"),
        (2044, "Dash", "12"),
        (2045, "Gap", "10"),
        (2050, "Position", "Center"),
        (2020, "Join", "Bevel"),
        (2025, "Cap", "Round"),
        (2055, "Style", "Dashed"),
    ] {
        let node = item(&tree, id);
        assert_eq!(node.label(), Some(name));
        assert_eq!(node.value(), Some(value));
        assert!(node.supports_action(Action::Focus));
        assert!(node.supports_action(Action::Click));
    }
    edges::focus(&mut state, Edge::Style, Some(1));
    let tree = accessibility_tree(&state, &panel(&state));
    assert_eq!(tree.focus, A11yId(2058));
    for (id, label) in [(2057, "Solid"), (2058, "Dashed"), (2059, "Custom")] {
        assert_eq!(item(&tree, id).label(), Some(label));
    }
    state.edit_selected_path_stroke(Edit::Style(Style::Custom));
    let tree = accessibility_tree(&state, &panel(&state));
    assert_eq!(item(&tree, 2046).label(), Some("Dashes and gaps"));
    assert_eq!(item(&tree, 2046).value(), Some("32, 16, 8, 16"));
    assert!(!tree.nodes.iter().any(|(id, _)| matches!(id.0, 2044 | 2045)));
}

#[test]
fn open_path_stroke_tab_draft_commit_cancel_and_reverse_use_the_shared_order() {
    let mut state = fixture();
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    let step = |state: &mut EditorState, from, backward| {
        commit::step_workspace_stop(state, &scene, RAIL, from, backward, 100)
    };
    let order = [
        Stop::Input(F::StrokeWidth),
        Stop::StrokeEdge(Edge::Join),
        Stop::StrokeEdge(Edge::Cap),
        Stop::StrokeEdge(Edge::Style),
        Stop::Input(F::StrokeDash),
        Stop::Input(F::StrokeGap),
        Stop::StrokeEdge(Edge::EffectsAdd),
    ];
    for pair in order.windows(2) {
        assert_eq!(step(&mut state, pair[0], false), Some(pair[1]));
    }
    assert_eq!(
        step(&mut state, Stop::StrokeEdge(Edge::EffectsAdd), true),
        Some(Stop::Input(F::StrokeGap))
    );
    assert_eq!(state.ui.property_input.text(), "10");
    assert!(state.ui.property_input.is_select_all());
    state.ui.property_input.insert_str("14", 101);
    assert!(commit::commit_property_focus(&mut state, |_| Ok(())));
    assert_eq!(
        commit::property_focus_initial(F::StrokeGap, &panel(&state)),
        "14"
    );
    assert!(state.undo());
    assert_eq!(
        commit::property_focus_initial(F::StrokeGap, &panel(&state)),
        "10"
    );
    commit::seed_workspace_input(&mut state, F::StrokeDash, "12".into(), 102);
    state.ui.property_input.insert_str("33", 103);
    assert!(commit::discard_property_focus(&mut state));
    assert_eq!(
        commit::property_focus_initial(F::StrokeDash, &panel(&state)),
        "12"
    );
    assert!(state.edit_selected_path_stroke(Edit::Style(Style::Custom)));
    assert_eq!(
        step(&mut state, Stop::StrokeEdge(Edge::Style), false),
        Some(Stop::Input(F::StrokePattern))
    );
    assert!(state.ui.property_input.is_select_all());
    assert_eq!(
        step(&mut state, Stop::Input(F::StrokePattern), false),
        Some(Stop::StrokeEdge(Edge::EffectsAdd))
    );
}

#[test]
fn path_stroke_supports_closed_and_excludes_multi_and_shifts_effects_with_pattern_rows() {
    let mut state = fixture();
    let open = state.selection.anchor.clone();
    let closed = node_id(&state, "css-color");
    let effects = |state: &EditorState| {
        panel(state)
            .popup_action_rects(RAIL)
            .into_iter()
            .find(|(action, _)| *action == A::ToggleEffectAddPicker)
            .unwrap()
            .1
            .origin
            .y
    };
    let patterned = effects(&state);
    assert!(state.edit_selected_path_stroke(Edit::Style(Style::Solid)));
    assert_eq!(patterned - effects(&state), 46.0);
    assert!(state.edit_selected_path_stroke(Edit::Style(Style::Custom)));
    assert_eq!(patterned, effects(&state));
    state.toggle_selection(closed.clone());
    assert!(panel(&state).path_stroke.is_none());
    state.set_single_selection(closed);
    let profile = panel(&state).path_stroke.unwrap();
    assert!(profile.layout.editable);
    assert_eq!(profile.position, 0);
    assert!(state.edit_selected_path_stroke(Edit::Position(StrokeAlign::Outside)));
    assert_eq!(panel(&state).path_stroke.unwrap().position, 2);
    state.set_single_selection(open);
    assert!(panel(&state).path_stroke.is_some());
    state.editor_ui.preserve_authored_geometry = true;
    assert!(panel(&state).path_stroke.is_none());
}

#[test]
fn inline_path_stroke_menu_escape_releases_selection_without_a_document_edit() {
    let mut state = fixture();
    let path = state.selection.anchor.clone();
    let document = state.doc.clone();
    edges::focus(&mut state, Edge::Style, Some(2));
    edges::escape_open_menu(&mut state, Edge::Style, true);
    assert_eq!(state.selection_count(), 0);
    assert!(edges::current_focus(&state).is_none());
    assert_eq!(state.doc, document);

    state.set_single_selection(path.clone());
    edges::focus(&mut state, Edge::Cap, Some(1));
    edges::escape_open_menu(&mut state, Edge::Cap, false);
    assert_eq!(state.selection.anchor, path);
    assert_eq!(edges::current_focus(&state), Some((Edge::Cap, None)));
}

#[test]
fn stroke_plus_exposes_real_independent_paint_rows_above_one_geometry_block() {
    use crate::widgets::property_panel_dispatch::{
        apply_property_action, PropertyActionContext, PropertyActionOutcome,
    };
    use op_editor_core::host_keyboard_transitions::property_input_text;

    let mut state = fixture();
    let depth = state.history.past.len();
    let current = panel(&state);
    let before = Layout::for_panel(&current, RAIL).unwrap();
    let dispatch = |state: &mut EditorState, action: A| {
        assert_eq!(
            apply_property_action(
                state,
                &action,
                PropertyActionContext {
                    now_ms: 100,
                    resolved_sizing_fallback: None,
                    resolved_text_box: (None, None),
                    image_adjustment_drag: &mut None,
                    effect_radius_drag: &mut None,
                }
            ),
            PropertyActionOutcome::Handled
        );
    };
    let action = current
        .hit_test_action(RAIL, middle(before.button(Button::Add)))
        .unwrap();
    assert_eq!(action, A::PathStroke(Button::Add));
    assert_eq!(
        item(&accessibility_tree(&state, &current), 2049).label(),
        Some("Add stroke paint")
    );
    dispatch(&mut state, action);
    assert_eq!(state.history.past.len(), depth + 1);
    let current = panel(&state);
    let layout = Layout::for_panel(&current, RAIL).unwrap();
    let fields = layout.inputs(false, false).collect::<Vec<_>>();
    assert_eq!(
        fields
            .iter()
            .filter(|(key, _)| *key == F::StrokeWidth)
            .count(),
        1
    );
    assert_eq!(
        layout.triggers()[0].1.origin.y - before.triggers()[0].1.origin.y,
        PAINT_PITCH
    );
    assert_eq!(layout.bottom() - before.bottom(), PAINT_PITCH);
    let tree = accessibility_tree(&state, &current);
    for (index, hex, opacity) in [(0, "000000", "20"), (1, "F24919", "100")] {
        let hex_key = F::StrokePaintHex(index);
        let opacity_key = F::StrokePaintOpacity(index);
        let field_rect = |key| fields.iter().find(|(field, _)| *field == key).unwrap().1;
        assert_eq!(
            current.hit_test(RAIL, middle(field_rect(hex_key))),
            Some(hex_key)
        );
        assert_eq!(
            current.hit_test(RAIL, middle(field_rect(opacity_key))),
            Some(opacity_key)
        );
        assert_eq!(commit::property_focus_initial(hex_key, &current), hex);
        assert_eq!(
            commit::property_focus_initial(opacity_key, &current),
            opacity
        );
        let label = format!("Stroke color {}", index + 1);
        let (id, color) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label.as_str()))
            .unwrap();
        assert!(accessibility::text_focus(id.0));
        assert_eq!(color.value(), Some(hex));
        assert!(color.supports_action(Action::Focus));
        assert_eq!(
            current.hit_test_action(RAIL, middle(layout.swatch(index, false, false))),
            Some(A::OpenColorPicker(ColorTarget::StrokePaint(index)))
        );
    }

    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    let top_opacity = Stop::Input(F::StrokePaintOpacity(0));
    assert_eq!(
        commit::step_workspace_stop(&mut state, &scene, RAIL, top_opacity, false, 100),
        Some(Stop::Input(F::StrokePaintHex(1)))
    );
    for ch in "6419E6".chars() {
        assert_eq!(property_input_text(&mut state, ch, 101), Some(true));
    }
    assert!(commit::commit_property_focus(&mut state, |_| Ok(())));
    let current = panel(&state);
    assert_eq!(
        commit::property_focus_initial(F::StrokePaintHex(0), &current),
        "000000"
    );
    assert_eq!(
        commit::property_focus_initial(F::StrokePaintHex(1), &current),
        "6419E6"
    );
    assert_eq!(state.history.past.len(), depth + 2);
    assert_eq!(
        commit::step_workspace_stop(
            &mut state,
            &scene,
            RAIL,
            Stop::Input(F::StrokePaintHex(1)),
            true,
            102
        ),
        Some(top_opacity)
    );
    for ch in "35.5".chars() {
        assert_eq!(property_input_text(&mut state, ch, 103), Some(true));
    }
    assert!(commit::commit_property_focus(&mut state, |_| Ok(())));
    let current = panel(&state);
    assert_eq!(
        commit::property_focus_initial(F::StrokePaintOpacity(0), &current),
        "35.5"
    );
    assert_eq!(
        commit::property_focus_initial(F::StrokePaintOpacity(1), &current),
        "100"
    );

    let layout = Layout::for_panel(&current, RAIL).unwrap();
    let remove = Button::RemovePaint(0);
    let action = current
        .hit_test_action(RAIL, middle(layout.button(remove)))
        .unwrap();
    assert_eq!(action, A::PathStroke(remove));
    dispatch(&mut state, action);
    assert_eq!(state.history.past.len(), depth + 4);
    assert_eq!(
        commit::property_focus_initial(F::StrokeHex, &panel(&state)),
        "6419E6"
    );
    assert!(state.undo());
    assert_eq!(
        commit::property_focus_initial(F::StrokePaintOpacity(0), &panel(&state)),
        "35.5"
    );
    assert!(state.undo());
    assert_eq!(
        commit::property_focus_initial(F::StrokePaintOpacity(0), &panel(&state)),
        "20"
    );
    assert!(state.undo());
    assert_eq!(
        commit::property_focus_initial(F::StrokePaintHex(1), &panel(&state)),
        "F24919"
    );
    assert!(state.undo());
    assert_eq!(
        commit::property_focus_initial(F::StrokeHex, &panel(&state)),
        "F24919"
    );
}
