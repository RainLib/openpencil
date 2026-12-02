use super::*;
use op_editor_core::component_variants::ComponentVariantSet;
use op_editor_core::editor_ui_state::left_assets::ComponentOrigin;
use op_editor_core::walkers;

fn set(state: &EditorState) -> ComponentVariantSet {
    ComponentVariantSet::from_group(
        walkers::find_node(state.active_children(), &NodeId::new("buttons")).unwrap(),
    )
    .unwrap()
}

fn rows(raw: &Value) -> &[Value] {
    raw["children"][0]["children"].as_array().unwrap()
}

fn scoped<'a>(state: &'a EditorState, id: &str) -> &'a PenNode {
    walkers::find_node(state.active_children(), &NodeId::new(id)).unwrap()
}

const OPAQUE_VALUE: &str = r#"{"number":0.123456789012345678901,"escaped":"\u00e9"}"#;

#[test]
fn append_keeps_old_native_rules_and_reopens_an_editable_source_and_instance() {
    let native = NATIVE.replacen(
        r#""id":"large-fallback","#,
        &format!(r#""id":"large-fallback","future":{OPAQUE_VALUE},"#),
        1,
    );
    let fixture = Fixture::new(native.as_bytes());
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    let authored: Value = serde_json::from_str(&native).unwrap();
    let original = state.doc.clone();
    let before = set(&state);
    state.set_single_selection(NodeId::new("large-fallback"));
    let next = state
        .append_component_variant()
        .expect("append selected source");
    assert_eq!(state.selection.anchor, next);
    let extended = set(&state);
    assert_eq!(extended.members[..3], before.members);
    assert_eq!(extended.axes[0], before.axes[0]);
    assert_eq!(extended.axes[1].values, ["Small", "Large", "Large-2"]);
    assert_eq!(
        extended.matching(&[1, 1]).unwrap().component_id,
        "large-fallback"
    );
    assert_eq!(
        extended.matching(&[1, 2]).unwrap().component_id,
        next.as_str()
    );
    assert_eq!(
        extended.members[3].native_template(),
        Some("large-fallback")
    );
    let caption = scoped(&state, next.as_str()).children().unwrap()[0]
        .id_str()
        .to_owned();
    assert_ne!(caption, "large-caption");
    let clone = state.doc.clone();
    session.save(&state, &path).unwrap();
    let first_write = fs::read_to_string(&path).unwrap();
    assert!(state.undo());
    assert_eq!(state.doc, original);
    session.save(&state, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), native);
    assert!(state.redo());
    assert_eq!(state.doc, clone);
    session.save(&state, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), first_write);

    let PenNode::Text(text) =
        walkers::find_node_mut(state.active_children_mut(), &NodeId::new(&caption)).unwrap()
    else {
        panic!("editable live text")
    };
    text.content = jian_ops_schema::node::TextContent::Plain("Continue to shipping".into());
    let instance = state
        .insert_component_origin_at(
            &ComponentOrigin::VariantSet(NodeId::new("buttons")),
            Point2D::new(412., 321.),
        )
        .unwrap();
    state.set_single_selection(instance.clone());
    assert!(state.set_instance_variant_axis(1, 2));
    assert!(state.set_variant_instance_text(0, "Your shipping details"));
    session.save(&state, &path).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved.matches(OPAQUE_VALUE).count(), 2);
    assert!(!saved.contains("nativeTemplate"));
    let raw: Value = serde_json::from_str(&saved).unwrap();
    let children = raw["children"][0]["children"][0]["children"]
        .as_array()
        .unwrap();
    assert_eq!(
        children[..3],
        authored["children"][0]["children"][0]["children"]
            .as_array()
            .unwrap()[..]
    );
    assert_eq!(children[3]["id"], next.as_str());
    assert_eq!(children[3]["name"], "Any large");
    assert_eq!(children[3]["fill"], "#178051");
    assert_eq!(children[3]["reusable"], json!({"Size":"Large-2"}));
    assert_eq!(
        children[3]["children"][0]["content"],
        "Continue to shipping"
    );
    let original_refs: Vec<_> = rows(&authored)[1..].iter().collect();
    for old in original_refs {
        assert_eq!(rows(&raw).iter().find(|r| r["id"] == old["id"]), Some(old));
    }
    let written = rows(&raw)
        .iter()
        .find(|r| r["id"] == instance.as_str())
        .unwrap();
    assert_eq!(written["ref"], "buttons");
    assert_eq!(written["variant"], json!({"Size":"Large-2"}));
    assert_eq!(
        written["descendants"][&caption]["content"],
        "Your shipping details"
    );
    let (mut cold, mut reopened) = fixture.open();
    assert!(set(&cold)
        .members
        .iter()
        .all(|m| m.native_template().is_none()));
    let PenNode::Ref(old) = scoped(&cold, "large-instance") else {
        panic!("original instance")
    };
    assert_eq!(old.target, "large-fallback");
    let PenNode::Ref(new) = scoped(&cold, instance.as_str()) else {
        panic!("new instance")
    };
    assert_eq!(new.target, next.as_str());
    cold.set_single_selection(next.clone());
    let branch = cold
        .append_component_variant()
        .expect("append after cold open");
    reopened.save(&cold, &path).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved.matches(OPAQUE_VALUE).count(), 3);
    assert_eq!(
        set(&fixture.open().0).members[4].component_id,
        branch.as_str()
    );
}

#[test]
fn freeform_native_append_preserves_authored_order_and_original_positions() {
    let native = NATIVE
        .replacen(r#""layout": "horizontal","#, r#""layout": "none","#, 1)
        .replacen(
            r#""id":"default-button","#,
            r#""id":"default-button","x":10,"y":40,"#,
            1,
        )
        .replacen(
            r#""id":"large-fallback","#,
            r#""id":"large-fallback","x":182,"y":5,"#,
            1,
        )
        .replacen(
            r#""id":"large-accent","#,
            r#""id":"large-accent","x":408,"y":5,"#,
            1,
        );
    let original: Value = serde_json::from_str(&native).unwrap();
    let fixture = Fixture::new(native.as_bytes());
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    state.set_single_selection(NodeId::new("buttons"));
    let first = state.append_component_variant().unwrap();
    let second = state.append_component_variant().unwrap();
    assert_eq!(
        set(&state).members[4].native_template(),
        Some("default-button")
    );
    session.save(&state, &path).unwrap();
    let raw: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let group = rows(&raw)
        .iter()
        .find(|row| row["id"] == "buttons")
        .unwrap();
    let layers = group["children"].as_array().unwrap();
    let old_layers = rows(&original)
        .iter()
        .find(|r| r["id"] == "buttons")
        .unwrap()["children"]
        .as_array()
        .unwrap();
    assert_eq!(&layers[..3], old_layers);
    assert_eq!(layers[3]["id"], first.as_str());
    assert_eq!(layers[4]["id"], second.as_str());
    assert!(layers[3]["x"].as_f64().unwrap() > 408. + 214.);
    assert!(layers[4]["x"].as_f64().unwrap() > layers[3]["x"].as_f64().unwrap() + 148.);
    let (cold, _) = fixture.open();
    assert_eq!(
        scoped(&cold, "buttons").children().unwrap()[0].id_str(),
        second.as_str()
    );
    assert_eq!(
        set(&cold).matching(&[3, 0]).unwrap().component_id,
        second.as_str()
    );
}

#[test]
fn cold_open_preserves_an_earlier_snapshot_before_appending_from_a_different_source() {
    let fixture = Fixture::new(NATIVE.as_bytes());
    let (mut state, mut opening) = fixture.open();
    let path = opening.path().to_owned();
    state.set_single_selection(NodeId::new("buttons"));
    let first = state.append_component_variant().unwrap();
    opening.save(&state, &path).unwrap();
    let (mut state, mut reopened) = fixture.open();
    state.set_single_selection(NodeId::new("large-fallback"));
    let second = state.append_component_variant().unwrap();
    reopened.save(&state, &path).unwrap();
    let (state, _) = fixture.open();
    let group = set(&state);
    assert_eq!(group.members[3].component_id, first.as_str());
    assert_eq!(group.members[4].component_id, second.as_str());
    assert_eq!(
        group.matching(&[1, 1]).unwrap().component_id,
        "large-fallback"
    );
    assert_eq!(
        group.matching(&[1, 2]).unwrap().component_id,
        second.as_str()
    );
}
