use super::*;
use op_editor_core::component_variants::{ComponentVariantSet, VariantProperty, ANY_VARIANT_VALUE};
use op_editor_ui::widgets::property_panel_variants::VariantAction;

const BUTTONS: &str = include_str!("../../../../docs/testing/fixtures/component-variants.op");
const AXES: &str = "Size: Small, Large | State: Default, Disabled";

fn choose(host: &mut WidgetHost, action: VariantAction) {
    let want = PropertyPanelAction::ComponentVariant(action);
    let point = point_for_action(host, |candidate| *candidate == want);
    assert!(host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H));
}

fn switch(host: &mut WidgetHost, axis: usize, value: usize) {
    choose(host, VariantAction::ToggleChoice(axis));
    choose(host, VariantAction::SetValue { axis, value });
}

#[test]
fn web_component_variants_run_through_the_property_panel() {
    let mut host = WidgetHost::new();
    seed(&mut host, BUTTONS);
    let state = &mut host.editor_state;
    state.selection.set = [
        "small-default",
        "small-disabled",
        "large-default",
        "large-disabled",
    ]
    .into_iter()
    .map(NodeId::new)
    .collect();
    state.selection.anchor = NodeId::new("large-disabled");
    choose(&mut host, VariantAction::CreateSet);
    assert!(host.editor_state.configure_component_variant_axes(AXES));
    choose(&mut host, VariantAction::AddProperty);
    let field = PropertyFocus::ComponentVariantProperty(VariantProperty::Axis(2));
    let point = point_for_focus(&host, field);
    assert!(host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H));
    assert_eq!(host.editor_state.ui.property_focus, Some(field));
    host.editor_state.ui.property_input.set_text("Density");
    assert!(host.apply_send());
    choose(&mut host, VariantAction::AddValue(2));
    let set = ComponentVariantSet::from_group(host.editor_state.selected_node().unwrap()).unwrap();
    assert_eq!(set.axes[2].name, "Density");
    assert_eq!(set.axes[2].values, ["value", "value-2"]);
    assert!(set
        .members
        .iter()
        .all(|m| m.choices[2] == ANY_VARIANT_VALUE));
    choose(&mut host, VariantAction::InsertInstance);
    assert!(
        matches!(host.editor_state.selected_node(), Some(PenNode::Ref(r)) if r.target == "small-default")
    );
    host.editor_state
        .set_single_selection(NodeId::new("checkout-button"));
    let point = point_for_focus(&host, PropertyFocus::ComponentVariantText(0));
    assert!(host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H));
    assert_eq!(host.editor_state.ui.property_input.text(), "Continue");
    host.editor_state.ui.property_input.set_text("Continue now");
    assert!(host.apply_send());
    switch(&mut host, 1, 1);
    switch(&mut host, 0, 1);
    let Some(PenNode::Ref(r)) = host.editor_state.selected_node() else {
        panic!("clicked variant controls must keep the real Ref selected");
    };
    assert_eq!(r.target, "large-disabled");
    assert_eq!(
        r.descendants.as_ref().unwrap()["lx-label"]["content"],
        "Continue now"
    );
    assert_eq!(
        r.descendants.as_ref().unwrap()["lx-dot"]["fill"][0]["color"],
        "#F9BC51"
    );
    assert_eq!(selected_scene_size(&mut host), (176.0, 54.0));
    let before_theme = host.editor_state.snapshot_for_history();
    choose(&mut host, VariantAction::CyclePreviewTheme(0));
    assert_eq!(host.editor_state.ui.variables.active_theme["Mode"], "Dark");
    assert_eq!(host.editor_state.snapshot_for_history(), before_theme);
    assert_eq!(selected_scene_size(&mut host), (176.0, 54.0));
}
