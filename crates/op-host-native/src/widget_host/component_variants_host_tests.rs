use super::*;
use op_editor_core::component_variants::{ComponentVariantSet, VariantProperty, ANY_VARIANT_VALUE};
use op_editor_ui::widgets::property_panel_variants::VariantAction;

const BUTTONS: &str = include_str!("../../../../docs/testing/fixtures/component-variants.op");
const AXES: &str = "Size: Small, Large | State: Default, Disabled";

fn choose(host: &mut WidgetHostNative, action: VariantAction) {
    let want = PropertyPanelAction::ComponentVariant(action);
    let point = point_for_action(host, |candidate| *candidate == want);
    assert!(host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H));
}

fn switch(host: &mut WidgetHostNative, axis: usize, value: usize) {
    choose(host, VariantAction::ToggleChoice(axis));
    choose(host, VariantAction::SetValue { axis, value });
}

#[test]
fn native_component_variants_run_through_the_property_panel_and_history() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, BUTTONS);
    let state = host.editor_state_mut();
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
    let group = host.editor_state().selection.anchor.clone();
    assert!(host
        .editor_state_mut()
        .configure_component_variant_axes(AXES));
    choose(&mut host, VariantAction::AddProperty);
    let point = point_for_focus(
        &host,
        PropertyFocus::ComponentVariantProperty(VariantProperty::Axis(2)),
    );
    assert!(host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H));
    assert!(host.apply_select_all());
    assert!(host.apply_input_paste("Density"));
    assert!(host.apply_send());
    choose(&mut host, VariantAction::AddValue(2));
    let set =
        ComponentVariantSet::from_group(host.editor_state().selected_node().unwrap()).unwrap();
    assert_eq!(set.axes[2].name, "Density");
    assert_eq!(set.axes[2].values, ["value", "value-2"]);
    assert!(set
        .members
        .iter()
        .all(|m| m.choices[2] == ANY_VARIANT_VALUE));
    choose(&mut host, VariantAction::InsertInstance);
    assert!(matches!(host.editor_state().selected_node(),
        Some(jian_ops_schema::node::PenNode::Ref(r)) if r.target == "small-default"));
    let point = point_for_focus(&host, PropertyFocus::ComponentVariantText(0));
    assert!(host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H));
    assert!(host.apply_select_all());
    assert!(host.apply_input_paste("New instance"));
    assert!(host.apply_send());
    assert!(matches!(host.editor_state().selected_node(),
        Some(jian_ops_schema::node::PenNode::Ref(r))
        if r.descendants.as_ref().unwrap()["sd-label"]["content"] == "New instance"));
    host.editor_state_mut()
        .set_single_selection(NodeId::new("checkout-button"));
    switch(&mut host, 0, 1);
    switch(&mut host, 1, 1);
    let check = |host: &WidgetHostNative, target: &str, child_id: &str| {
        let Some(jian_ops_schema::node::PenNode::Ref(r)) = host.editor_state().selected_node()
        else {
            panic!("the real Ref stays selected")
        };
        assert_eq!(r.target, target);
        assert_eq!(
            r.descendants.as_ref().unwrap()[child_id]["content"],
            "Continue"
        );
    };
    check(&host, "large-disabled", "lx-label");
    let before_theme = host.editor_state().snapshot_for_history();
    choose(&mut host, VariantAction::CyclePreviewTheme(0));
    assert_eq!(
        host.editor_state().ui.variables.active_theme["Mode"],
        "Dark"
    );
    assert_eq!(host.editor_state().snapshot_for_history(), before_theme);
    check(&host, "large-disabled", "lx-label");
    assert!(host.apply_undo());
    check(&host, "large-default", "ld-label");
    assert!(host.apply_redo());
    check(&host, "large-disabled", "lx-label");
    let persisted = serde_json::to_string(&host.editor_state().doc).unwrap();
    let mut reopened = WidgetHostNative::new();
    seed(&mut reopened, &persisted);
    reopened.editor_state_mut().set_single_selection(group);
    assert!(
        ComponentVariantSet::from_group(reopened.editor_state().selected_node().unwrap()).is_some()
    );
    reopened
        .editor_state_mut()
        .set_single_selection(NodeId::new("checkout-button"));
    check(&reopened, "large-disabled", "lx-label");
    switch(&mut reopened, 0, 0);
    check(&reopened, "small-disabled", "sx-label");
}
