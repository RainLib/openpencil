//! Host-side dispatch tests for the Interactions section's write
//! path — `apply_property_action` + `EditorCommand::PatchNodeData` +
//! undo. Hit-test / popover-row / row-parsing coverage lives in
//! `op-editor-ui`'s `property_panel_interactions_tests.rs`; these
//! tests cover what only the host can exercise (real `EditorState`
//! mutation + history).

use super::WidgetHostNative;
use op_editor_core::interaction_edit::{InteractionActionKind, InteractionTrigger};
use op_editor_core::interaction_edit_apply::{InteractionEdit, InteractionMenuTarget};
use op_editor_core::NodeId;
use op_editor_ui::widgets::{PropertyPanel, PropertyPanelAction};
use op_editor_ui::Point2D;

const VIEWPORT_W: f32 = 1200.0;
const VIEWPORT_H: f32 = 800.0;

#[test]
fn inner_shadow_native_plus_click_enables_canonical_live_hex_and_offset_inputs() {
    use accesskit::Role;
    use op_editor_core::inner_shadow as model;

    let mut host = WidgetHostNative::new();
    seed(
        &mut host,
        r#"{"version":"1.0.0","children":[{"type":"rectangle","id":"r","width":120,"height":80}]}"#,
    );
    let state = host.editor_state_mut();
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.locale = op_i18n::Locale::EnUs;
    state.set_single_selection(NodeId::new("r"));
    let size = (1298.0, 900.0);
    let target = |host: &mut WidgetHostNative, role, label: &str| {
        let tree = host.accessibility_tree_update(size.0, size.1);
        tree.nodes.into_iter().find_map(|(id, node)| {
            (node.role() == role && node.label() == Some(label)).then(|| {
                let b = node.bounds().unwrap();
                (
                    id.0,
                    Point2D::new(((b.x0 + b.x1) * 0.5) as f32, ((b.y0 + b.y1) * 0.5) as f32),
                )
            })
        })
    };
    let click = |host: &mut WidgetHostNative, p: Point2D| {
        assert!(host.apply_press(p.x, p.y, size.0, size.1));
        host.apply_release_with_viewport(size.0, size.1);
    };
    let plus = [0.0, 120.0, 240.0, 480.0]
        .into_iter()
        .find_map(|offset| {
            host.editor_state_mut()
                .editor_ui
                .property_panel_scroll
                .offset = offset;
            target(&mut host, Role::Button, "Effects +")
        })
        .unwrap();
    click(&mut host, plus.1);
    let (_, item) = target(&mut host, Role::Button, "Inner Shadow").unwrap();
    let history = host.editor_state().history.past.len();
    click(&mut host, item);
    assert_eq!(host.editor_state().history.past.len(), history + 1);
    assert_eq!(model::index(host.editor_state()), Some(0));
    assert!(target(&mut host, Role::Dialog, "Inner Shadow").is_some());
    let (_, hex) = target(&mut host, Role::TextInput, "Color").unwrap();
    click(&mut host, hex);
    for c in "336699".chars() {
        assert!(host.apply_text(c));
    }
    assert!(host.apply_enter(false));
    assert_eq!(
        model::shadow(host.editor_state()).unwrap().color,
        "#33669940"
    );
    assert_eq!(host.editor_state().history.past.len(), history + 2);

    let (_, offset) = target(&mut host, Role::TextInput, "Offset X").unwrap();
    click(&mut host, offset);
    for c in "-7.5".chars() {
        assert!(host.apply_text(c));
    }
    assert!(host.apply_enter(false));
    assert_eq!(model::shadow(host.editor_state()).unwrap().offset_x, -7.5);
    assert_eq!(host.editor_state().history.past.len(), history + 3);
    assert!(host.apply_escape());
    assert!(model::index(host.editor_state()).is_none());
    assert_eq!(host.editor_state().selection.anchor, NodeId::new("r"));
    let tree = host.accessibility_tree_update(size.0, size.1);
    let row = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Inner Shadow") && n.is_expanded() == Some(false))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    click(
        &mut host,
        Point2D::new(
            ((row.x0 + row.x1) * 0.5) as f32,
            ((row.y0 + row.y1) * 0.5) as f32,
        ),
    );
    assert_eq!(model::shadow(host.editor_state()).unwrap().offset_x, -7.5);
    assert_eq!(host.editor_state().history.past.len(), history + 3);
}

fn seed(host: &mut WidgetHostNative, json: &str) {
    let doc = jian_ops_schema::load_str(json)
        .expect("fixture JSON parses")
        .value;
    *host.editor_state_mut() = op_editor_core::EditorState::from_document(doc);
    host.mark_paint_dirty_for_test();
}

fn node_events_json(host: &WidgetHostNative, id: &str) -> serde_json::Value {
    let node =
        op_editor_core::walkers::find_node(host.editor_state().active_children(), &NodeId::new(id))
            .expect("node present");
    serde_json::to_value(node).expect("node serializes")
}

/// Brute-force scan the property rail for a point the open
/// Interactions menu maps to row `want_row` — mirrors the
/// `point_for_action` scan in `property_panel_press_tests.rs`.
fn point_for_menu_row(host: &WidgetHostNative, want_row: usize) -> Point2D {
    let panel = PropertyPanel::for_selection(host.editor_state()).expect("property panel");
    let rect = host.property_rect(VIEWPORT_W, VIEWPORT_H);
    let mut y = rect.origin.y;
    while y < rect.origin.y + rect.size.y {
        let mut x = rect.origin.x;
        while x < rect.origin.x + rect.size.x {
            let point = Point2D::new(x, y);
            if panel.interaction_menu_row_at(rect, point) == Some(want_row) {
                return point;
            }
            x += 2.0;
        }
        y += 2.0;
    }
    panic!("no point maps to interaction-menu row {want_row}");
}

fn update_interaction_hover(host: &mut WidgetHostNative, point: Point2D) -> bool {
    let panel = PropertyPanel::for_selection(host.editor_state());
    host.update_interaction_menu_hover(point.x, point.y, VIEWPORT_W, VIEWPORT_H, panel.as_ref())
}

/// Find a point where an Effects popover row visually covers one of the
/// inspector body's action buttons. This is the exact geometry that used to
/// leave the covered button's stale hover wash visible through the popover.
fn point_where_effect_menu_overlaps_action(
    host: &WidgetHostNative,
    base_panel: &PropertyPanel,
) -> (Point2D, usize, usize) {
    let panel = PropertyPanel::for_selection(host.editor_state()).expect("property panel");
    let rect = host.property_rect(host.last_viewport_w, host.last_viewport_h);
    let popup = panel
        .effect_add_menu_rect(rect)
        .expect("open effect menu has painted bounds");
    for dy in 0..popup.size.y.ceil() as i32 {
        for dx in 0..popup.size.x.ceil() as i32 {
            let point = popup.origin + Point2D::new(dx as f32 + 0.5, dy as f32 + 0.5);
            if let (Some(row), Some(action)) = (
                panel.effect_add_menu_row_at(rect, point),
                base_panel.action_hover_index(rect, point),
            ) {
                return (point, action, row);
            }
        }
    }
    panic!("fixture must place an effect row over an inspector action");
}

const TWO_SCREENS: &str = r#"{ "version": "1.0.0", "children": [
    {"type":"frame","id":"home","name":"Home","screen":"/home","width":300,"height":600,
     "children":[
        {"type":"rectangle","id":"btn","name":"Button","width":100,"height":40},
        {"type":"rectangle","id":"sheet","name":"Sheet","visible":false,"width":300,"height":200}
     ]},
    {"type":"frame","id":"detail","name":"Detail","screen":"/detail","width":300,"height":600}
]}"#;

fn host_with_button() -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    seed(&mut host, TWO_SCREENS);
    host.last_viewport_w = VIEWPORT_W;
    host.last_viewport_h = VIEWPORT_H;
    host.editor_state_mut()
        .set_single_selection(NodeId::new("btn"));
    host
}

fn reveal_interactions(host: &mut WidgetHostNative) {
    use op_editor_core::property_panel_state::InspectorDisclosure;
    let state = host.editor_state_mut();
    let anchor = state.selection.anchor.clone();
    state
        .editor_ui
        .inspector_sections
        .toggle(&anchor, InspectorDisclosure::Context, false);
    state
        .editor_ui
        .inspector_sections
        .toggle(&anchor, InspectorDisclosure::Behavior, false);
}

#[test]
fn a_bare_frame_can_be_registered_from_the_native_inspector() {
    let mut host = WidgetHostNative::new();
    seed(
        &mut host,
        r#"{"version":"1.1","children":[{"type":"frame","id":"cover","width":320,"height":480}]}"#,
    );
    host.last_viewport_w = VIEWPORT_W;
    host.last_viewport_h = VIEWPORT_H;
    host.editor_state_mut()
        .set_single_selection(NodeId::new("cover"));
    reveal_interactions(&mut host);
    let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
    let rect = host.property_rect(VIEWPORT_W, VIEWPORT_H);
    let action = (0..rect.size.y as usize)
        .step_by(2)
        .find_map(|dy| {
            let p = Point2D::new(rect.origin.x + 32.0, rect.origin.y + dy as f32);
            panel
                .hit_test_action(rect, p)
                .filter(|action| *action == PropertyPanelAction::MarkPrototypeScreen)
        })
        .expect("native inspector provides a clickable screen registration row");
    host.apply_property_action(action);
    assert_eq!(node_events_json(&host, "cover")["screen"], "/");
    host.editor_state_mut().undo();
    assert!(node_events_json(&host, "cover").get("screen").is_none());
}

#[test]
fn toggle_interaction_menu_opens_swaps_and_closes() {
    let mut host = host_with_button();
    host.apply_property_action(PropertyPanelAction::ToggleInteractionMenu(
        InteractionMenuTarget::AddTrigger,
    ));
    assert!(host.editor_state().editor_ui.interaction_menu_open);
    let trig = InteractionMenuTarget::Trigger("onTap".into());
    host.apply_property_action(PropertyPanelAction::ToggleInteractionMenu(trig.clone()));
    assert_eq!(
        host.editor_state().editor_ui.interaction_menu_target,
        Some(trig.clone())
    );
    host.apply_property_action(PropertyPanelAction::ToggleInteractionMenu(trig));
    assert!(!host.editor_state().editor_ui.interaction_menu_open);
    assert_eq!(host.editor_state().editor_ui.interaction_menu_target, None);
}

#[test]
fn add_trigger_writes_push_to_the_other_screen_and_undoes_in_one_step() {
    let mut host = host_with_button();
    host.apply_property_action(PropertyPanelAction::EditInteraction(
        InteractionEdit::AddTrigger(InteractionTrigger::Tap),
    ));
    let value = node_events_json(&host, "btn");
    assert_eq!(value["events"]["onTap"][0]["push"], "\"/detail\"");
    assert!(!host.editor_state().editor_ui.interaction_menu_open);

    host.editor_state_mut().undo();
    let value = node_events_json(&host, "btn");
    assert!(
        value.get("events").is_none(),
        "undo restores no events: {value}"
    );
}

#[test]
fn show_layer_action_targets_the_hidden_sibling() {
    let mut host = host_with_button();
    host.apply_property_action(PropertyPanelAction::EditInteraction(
        InteractionEdit::AddTrigger(InteractionTrigger::Tap),
    ));
    host.apply_property_action(PropertyPanelAction::EditInteraction(
        InteractionEdit::SetActionKind {
            trigger: InteractionTrigger::Tap,
            index: 0,
            kind: InteractionActionKind::Show,
        },
    ));
    let value = node_events_json(&host, "btn");
    assert_eq!(value["events"]["onTap"][0]["show"], "sheet");
}

#[test]
fn remove_trigger_preserves_a_sibling_event_handler() {
    let mut host = WidgetHostNative::new();
    seed(
        &mut host,
        r#"{ "version": "1.0.0", "children": [
            {"type":"frame","id":"f1","name":"Frame",
             "events":{"onTap":[{"pop":null}],"onPanStart":[{"set":{"$state.x":"1"}}]}}
        ]}"#,
    );
    host.editor_state_mut()
        .set_single_selection(NodeId::new("f1"));
    host.apply_property_action(PropertyPanelAction::EditInteraction(
        InteractionEdit::RemoveTrigger("onTap".into()),
    ));
    let value = node_events_json(&host, "f1");
    assert!(value["events"].get("onTap").is_none());
    assert!(value["events"]["onPanStart"].is_array());
}

#[test]
fn text_param_input_commits_through_the_focus_lifecycle() {
    let mut host = host_with_button();
    host.apply_property_action(PropertyPanelAction::EditInteraction(
        InteractionEdit::AddTrigger(InteractionTrigger::LongPress),
    ));
    host.apply_property_action(PropertyPanelAction::EditInteraction(
        InteractionEdit::SetActionKind {
            trigger: InteractionTrigger::LongPress,
            index: 0,
            kind: InteractionActionKind::Toast,
        },
    ));
    reveal_interactions(&mut host);
    let focus = op_editor_core::PropertyFocus::InteractionParam(InteractionTrigger::LongPress, 0);
    let rect = host.property_rect(VIEWPORT_W, VIEWPORT_H);
    let panel = PropertyPanel::for_selection(host.editor_state()).expect("panel");
    // Find the painted input and press it like a user would.
    let mut hit = None;
    let mut y = rect.origin.y;
    'scan: while y < rect.origin.y + rect.size.y {
        let mut x = rect.origin.x;
        while x < rect.origin.x + rect.size.x {
            if panel.hit_test(rect, Point2D::new(x, y)) == Some(focus) {
                hit = Some(Point2D::new(x, y));
                break 'scan;
            }
            x += 4.0;
        }
        y += 4.0;
    }
    let point = hit.expect("toast text input is hit-testable");
    host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H);
    assert_eq!(host.editor_state().ui.property_focus, Some(focus));
    assert_eq!(host.editor_state().ui.property_input_draft, "Done");
    host.editor_state_mut()
        .ui
        .property_input
        .set_text("Saved!".to_string());
    host.editor_state_mut().ui.property_input_draft = "Saved!".into();
    host.commit_property_focus_if_any();
    let value = node_events_json(&host, "btn");
    assert_eq!(value["events"]["onLongPress"][0]["toast"], "\"Saved!\"");
}

#[test]
fn interaction_menu_hover_tracks_the_row_under_the_cursor() {
    let mut host = host_with_button();
    reveal_interactions(&mut host);
    host.apply_property_action(PropertyPanelAction::ToggleInteractionMenu(
        InteractionMenuTarget::AddTrigger,
    ));
    assert!(host.editor_state().editor_ui.interaction_menu_open);
    assert_eq!(host.editor_state().editor_ui.interaction_menu_hover, None);

    let point = point_for_menu_row(&host, 0);
    assert!(update_interaction_hover(&mut host, point));
    assert_eq!(
        host.editor_state().editor_ui.interaction_menu_hover,
        Some(0)
    );
    assert!(!update_interaction_hover(&mut host, point));
    assert!(update_interaction_hover(
        &mut host,
        Point2D::new(-500.0, -500.0)
    ));
    assert_eq!(host.editor_state().editor_ui.interaction_menu_hover, None);

    // Pressing row 0 ("On tap") writes the trigger and closes the menu.
    let consumed = host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H);
    assert!(
        !host.editor_state().editor_ui.interaction_menu_open,
        "row at {point:?}, consumed {consumed}, pressed {:?}, rect {:?}",
        host.editor_state().editor_ui.pressed_button,
        host.property_rect(VIEWPORT_W, VIEWPORT_H)
    );
    let value = node_events_json(&host, "btn");
    assert!(value["events"]["onTap"].is_array(), "{value}");
}

#[test]
fn interaction_menu_hover_is_a_no_op_while_closed() {
    let mut host = host_with_button();
    assert!(!host.editor_state().editor_ui.interaction_menu_open);
    assert!(!update_interaction_hover(&mut host, Point2D::new(0.0, 0.0)));
}

#[test]
fn effect_popover_hover_clears_the_covered_inspector_action_hover() {
    let mut host = WidgetHostNative::new();
    seed(
        &mut host,
        r#"{ "version": "1.0.0", "children": [
            {"type":"frame","id":"f1","name":"Frame"}
        ]}"#,
    );
    host.last_viewport_w = VIEWPORT_W;
    host.last_viewport_h = 1180.0;
    host.editor_state_mut()
        .set_single_selection(NodeId::new("f1"));
    let base_panel = PropertyPanel::for_selection(host.editor_state()).expect("property panel");
    host.apply_property_action(PropertyPanelAction::ToggleEffectAddPicker);

    let (point, covered_action, effect_row) =
        point_where_effect_menu_overlaps_action(&host, &base_panel);
    host.editor_state_mut().editor_ui.property_action_hover = Some(covered_action);

    assert!(host.apply_cursor_move(point.x, point.y));
    assert_eq!(
        host.editor_state().editor_ui.effect_add_menu_hover,
        Some(effect_row),
        "the top popover row should own hover"
    );
    assert_eq!(
        host.editor_state().editor_ui.property_action_hover,
        None,
        "the covered inspector action must not retain a hover wash"
    );

    // Even when the popover's own row is unchanged, it remains an owning
    // floating surface and must clear any stale lower hover before returning.
    host.editor_state_mut().editor_ui.property_action_hover = Some(covered_action);
    assert!(host.apply_cursor_move(point.x, point.y));
    assert_eq!(host.editor_state().editor_ui.property_action_hover, None);
}
