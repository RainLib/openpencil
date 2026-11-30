use super::*;
use op_editor_core::component_variants::{set_for_component, VariantProperty};

const NATIVE: &str =
    include_str!("../../../../../docs/testing/r273-pen-variant-files/variants.pen");

#[path = "variant_instance_tests.rs"]
mod instances;
#[path = "variant_member_tests.rs"]
mod members;

#[test]
fn standalone_variants_save_as_native_without_touching_rules_or_overrides() {
    let fixture = Fixture::new(NATIVE.as_bytes());
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    assert!(!session.has_external_libraries());
    assert!(guard_canonical_target(&path).is_err());
    let (_, set) = set_for_component(&state.doc, "large-fallback").unwrap();
    let index = |name: &str| set.axes.iter().position(|axis| axis.name == name).unwrap();
    state.set_single_selection(NodeId::new("large-instance"));
    assert!(state.set_instance_variant_axis(index("Tone"), 0));
    assert!(state.set_instance_variant_axis(index("Size"), 0));
    session.save(&state, &path).unwrap();
    let disk = fs::read_to_string(&path).unwrap();
    assert_eq!(
        disk,
        NATIVE.replace(
            r#""variant":{"Tone":"Accent","Size":"Large"}"#,
            r#""variant":{"Tone":"Neutral","Size":"Small"}"#,
        )
    );
    let (mut cold, mut opened) = fixture.open();
    assert_eq!(cold.doc, state.doc);
    cold.set_single_selection(NodeId::new("large-instance"));
    assert!(cold.set_instance_variant_axis(index("Size"), 1));
    let PenNode::Ref(ref instance) = cold.selected_node().unwrap() else {
        panic!("instance")
    };
    assert_eq!(
        instance.descendants.as_ref().unwrap()["large-caption"]["content"],
        "Keep this override"
    );
    opened.save(&cold, &path).unwrap();
    let next = fs::read_to_string(&path).unwrap();
    assert_ne!(next, disk);
    assert!(next.contains(r#""variant":{"Tone":"Neutral","Size":"Large"}"#));

    cold.active_children_mut().push(plain_ref(
        "new-instance",
        "default-button",
        "Unsupported structural edit",
        0.,
        0.,
    ));
    assert!(opened.save(&cold, &path).is_err());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        next,
        "unrepresentable changes never overwrite the native file"
    );
}

#[test]
fn native_variant_save_works_with_no_explicit_selector_and_is_byte_reversible() {
    let fixture = Fixture::new(NATIVE.as_bytes());
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    let (_, set) = set_for_component(&state.doc, "default-button").unwrap();
    let size = set
        .axes
        .iter()
        .position(|axis| axis.name == "Size")
        .unwrap();
    state.set_single_selection(NodeId::new("default-instance"));
    assert!(state.set_instance_variant_axis(size, 1));
    session.save(&state, &path).unwrap();
    let disk = fs::read_to_string(&path).unwrap();
    assert_eq!(
        disk,
        NATIVE.replacen(
            r#""id":"default-instance""#,
            r#""id":"default-instance","variant":{"Size":"Large"}"#,
            1,
        )
    );
    assert!(state.undo());
    session.save(&state, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), NATIVE);

    let PenNode::Ref(instance) = op_editor_core::walkers::find_node_mut(
        state.active_children_mut(),
        &NodeId::new("default-instance"),
    )
    .unwrap() else {
        panic!("authored instance")
    };
    instance.base.x = Some(72.0);
    instance.base.name = Some("Moved default".into());
    let PenNode::Text(source) = op_editor_core::walkers::find_node_mut(
        state.active_children_mut(),
        &NodeId::new("default-caption"),
    )
    .unwrap() else {
        panic!("source text")
    };
    source.content = jian_ops_schema::node::TextContent::Plain("Begin".into());
    session.save(&state, &path).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        NATIVE
            .replace(
                r#""name":"Unqualified default","ref":"buttons","x":56"#,
                r#""name":"Moved default","ref":"buttons","x":72.0"#
            )
            .replace(r#""content":"Start""#, r#""content":"Begin""#)
    );
    assert_eq!(fixture.open().0.doc, state.doc);
}

#[test]
fn changes_to_axes_and_members_write_native_rules_and_rebase_requested_axes() {
    let fixture = Fixture::new(NATIVE.as_bytes());
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    state.set_single_selection(NodeId::new("buttons"));
    assert!(state.add_variant_property());
    assert!(state.rename_variant_property(VariantProperty::Axis(0), "Hue"));
    assert!(state.rename_variant_property(VariantProperty::Value(0, 1), "Vivid"));
    session.save(&state, &path).unwrap();
    let disk = fs::read_to_string(&path).unwrap();
    let expected = NATIVE
        .replace(r#""reusable": {"Tone": ["Neutral", "Accent"], "Size": ["Small", "Large"]}"#,
                 r#""reusable": {"Hue":["Neutral","Vivid"],"Size":["Small","Large"],"property":["value"]}"#)
        .replace(r#""Tone":"Neutral","Size":"Small""#, r#""Hue":"Neutral","Size":"Small""#)
        .replace(r#""reusable":{"Tone":"Accent","Size":"Large"}"#, r#""reusable":{"Hue":"Vivid","Size":"Large"}"#)
        .replace(r#""variant":{"Tone":"Accent","Size":"Large"}"#, r#""variant":{"Hue":"Vivid","Size":"Large"}"#);
    assert_eq!(disk, expected);
    let (cold, _) = fixture.open();
    let (_, set) = set_for_component(&cold.doc, "large-fallback").unwrap();
    assert_eq!(
        set.axes
            .iter()
            .map(|axis| axis.name.as_str())
            .collect::<Vec<_>>(),
        ["Hue", "Size", "property"]
    );
    let PenNode::Ref(reloaded) =
        op_editor_core::walkers::find_node(cold.active_children(), &NodeId::new("large-instance"))
            .unwrap()
    else {
        panic!("linked ref")
    };
    assert_eq!(set.instance_values(reloaded).unwrap(), [1, 1, 0]);

    state.set_single_selection(NodeId::new("large-fallback"));
    assert!(state.set_origin_variant_axis(0, 0));
    session.save(&state, &path).unwrap();
    let (cold, _) = fixture.open();
    let PenNode::Ref(r) =
        op_editor_core::walkers::find_node(cold.active_children(), &NodeId::new("large-instance"))
            .unwrap()
    else {
        panic!("linked ref")
    };
    assert_eq!(
        r.target, "large-accent",
        "the earlier rule no longer matches Vivid"
    );
    assert_eq!(
        r.descendants.as_ref().unwrap()["large-caption"]["content"],
        "Keep this override"
    );
    assert_eq!(cold.doc, state.doc);
}
