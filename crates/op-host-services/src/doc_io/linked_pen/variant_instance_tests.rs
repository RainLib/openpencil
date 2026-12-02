use super::*;
use op_editor_core::editor_ui_state::left_assets::ComponentOrigin;

fn place(state: &mut EditorState, x: f32, y: f32) -> NodeId {
    state
        .insert_component_origin_at(
            &ComponentOrigin::VariantSet(NodeId::new("buttons")),
            Point2D::new(x, y),
        )
        .expect("the native Components card has an actual linked origin")
}

fn find<'a>(children: &'a Value, id: &str) -> &'a Value {
    children
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .expect("authored local row")
}

fn selection(state: &mut EditorState, id: &NodeId, size: usize, tone: usize) {
    state.set_single_selection(id.clone());
    let (_, set) = set_for_component(&state.doc, "large-fallback").unwrap();
    let mut choices = [("Size", size), ("Tone", tone)];
    if tone == 0 {
        // The native matrix intentionally has no Accent + Small member.
        choices.reverse();
    }
    for (name, value) in choices {
        let index = set.axes.iter().position(|axis| axis.name == name).unwrap();
        if let PenNode::Ref(node) = state.selected_node().unwrap() {
            if set.instance_values(node).unwrap()[index] != value {
                assert!(state.set_instance_variant_axis(index, value));
            }
        }
    }
}

#[test]
fn native_variant_instances_keep_a_live_set_ref_and_per_member_text_across_save() {
    let fixture = Fixture::new(NATIVE.as_bytes());
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    state.clear_selection();
    let placed = place(&mut state, 640.0, 320.0);
    session.save(&state, &path).unwrap();
    let default = fs::read_to_string(&path).unwrap();
    let doc: Value = serde_json::from_str(&default).unwrap();
    let raw = find(&doc["children"][0]["children"], placed.as_str());
    assert_eq!(raw["ref"], "buttons");
    assert!(raw.get("variant").is_none());
    assert!(raw.get("children").is_none());
    assert!(state.undo());
    session.save(&state, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), NATIVE);
    assert!(state.redo());
    session.save(&state, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), default);

    selection(&mut state, &placed, 1, 1);
    assert!(matches!(state.selected_node(), Some(PenNode::Ref(r)) if r.target == "large-fallback"));
    assert!(state.set_variant_instance_text(0, "Pay now"));
    selection(&mut state, &placed, 0, 0);
    assert!(state.set_variant_instance_text(0, "Checkout"));
    selection(&mut state, &placed, 1, 1);
    session.save(&state, &path).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    let doc: Value = serde_json::from_str(&saved).unwrap();
    let raw = find(&doc["children"][0]["children"], placed.as_str());
    assert_eq!(raw["type"], "ref");
    assert_eq!(raw["ref"], "buttons");
    assert_eq!(raw["variant"], json!({"Tone":"Accent","Size":"Large"}));
    assert_eq!(
        raw["descendants"],
        json!({
            "default-caption": {"content":"Checkout"}, "large-caption": {"content":"Pay now"}
        })
    );
    let snippet = format!(",{}", serde_json::to_string(raw).unwrap());
    assert_eq!(saved.replacen(&snippet, "", 1), NATIVE);

    let (mut cold, mut reopened) = fixture.open();
    assert_eq!(cold.doc, state.doc);
    cold.set_single_selection(placed.clone());
    assert!(cold.set_variant_instance_text(0, "Pay securely"));
    reopened.save(&cold, &path).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        saved.replacen("Pay now", "Pay securely", 1)
    );
    assert!(cold.undo());
    reopened.save(&cold, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
}

#[test]
fn native_instance_text_patches_only_content_and_preserves_other_cell_bytes() {
    let source = NATIVE.replace(
        r#""content":"Keep this override""#,
        r#""content":"Keep this override","future":{"n":0.123456789012345678901,"s":"\u00e9"}"#,
    );
    let fixture = Fixture::new(source.as_bytes());
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    state.set_single_selection(NodeId::new("large-instance"));
    assert!(state.set_variant_instance_text(0, "A different label"));
    state.set_single_selection(NodeId::new("default-instance"));
    assert!(state.set_variant_instance_text(0, "Set on the small one"));
    session.save(&state, &path).unwrap();
    let expected = source.replace("Keep this override", "A different label").replace(
        r#""id":"default-instance""#,
        r#""id":"default-instance","descendants":{"default-caption":{"content":"Set on the small one"}}"#,
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert_eq!(fixture.open().0.doc, state.doc);

    // A mutation to an unrelated unknown field on the same override is
    // not an instance text edit and must never flatten the original cell.
    let PenNode::Ref(reference) = op_editor_core::walkers::find_node_mut(
        state.active_children_mut(),
        &NodeId::new("large-instance"),
    )
    .unwrap() else {
        panic!("native instance")
    };
    reference
        .descendants
        .as_mut()
        .unwrap()
        .get_mut("large-caption")
        .unwrap()["future"] = json!(false);
    assert!(session.save(&state, &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn native_nested_variant_instances_follow_the_real_parent_list() {
    for layout in ["none", "horizontal"] {
        let mut root: Value = serde_json::from_str(NATIVE).unwrap();
        let children = root["children"][0]["children"].as_array_mut().unwrap();
        let variants = children.remove(0);
        children.insert(
            0,
            json!({
                "type":"frame", "id":"parent", "name":"Container", "layout":layout,
                "children":[variants, {"type":"rectangle","id":"anchor","width":41,"height":23}]
            }),
        );
        let fixture = Fixture::new(serde_json::to_string(&root).unwrap().as_bytes());
        let (mut state, mut session) = fixture.open();
        state.set_single_selection(NodeId::new("buttons"));
        let placed = state.insert_component_variant_instance().unwrap();
        let path = session.path().to_owned();
        session.save(&state, &path).unwrap();
        let wire: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let list = &find(&wire["children"][0]["children"], "parent")["children"];
        let row = find(list, placed.as_str());
        assert_eq!(row["ref"], "buttons");
        assert_eq!(row.get("x").is_some(), layout == "none");
        let expected = if layout == "none" {
            [placed.as_str(), "buttons", "anchor"]
        } else {
            ["buttons", placed.as_str(), "anchor"]
        };
        assert_eq!(
            list.as_array()
                .unwrap()
                .iter()
                .map(|n| n["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(fixture.open().0.doc, state.doc);
    }
}

#[test]
fn native_variant_and_ordinary_component_refs_share_a_root_gap_in_paint_order() {
    let mut root: Value = serde_json::from_str(NATIVE).unwrap();
    root["children"][0]["children"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "type":"frame", "id":"chip", "name":"Simple chip", "reusable":true,
            "width":90, "height":40
        }));
    let fixture = Fixture::new(serde_json::to_string(&root).unwrap().as_bytes());
    let (mut state, mut session) = fixture.open();
    state.clear_selection();
    let under = place(&mut state, 480., 300.);
    let middle = state
        .insert_component_ref_at(&NodeId::new("chip"), Point2D::new(510., 300.))
        .unwrap();
    state.clear_selection();
    let over = place(&mut state, 550., 300.);
    let path = session.path().to_owned();
    session.save(&state, &path).unwrap();
    let wire: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let children = wire["children"][0]["children"].as_array().unwrap();
    for (row, (id, target)) in children.iter().skip(children.len() - 3).zip([
        (&under, "buttons"),
        (&middle, "chip"),
        (&over, "buttons"),
    ]) {
        assert_eq!(row["id"], id.as_str());
        assert_eq!(row["ref"], target);
    }
    assert_eq!(fixture.open().0.doc, state.doc);
}
