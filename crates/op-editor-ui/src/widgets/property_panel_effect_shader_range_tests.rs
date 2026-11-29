use super::*;
use jian_scene::layout_scene::SceneEffectStage;
use op_editor_core::pen_glsl::{Parameter, ParameterKind};

fn value_slot(i: usize) -> Element {
    Element::Parameter(i, Part::Value)
}

fn point(host: &Host, i: usize, fraction: f32) -> Point2D {
    let row = shader_card::body(&host.state, host.layout()).control(value_slot(i));
    row.origin + Point2D::new(fraction * row.size.x, row.size.y * 0.5)
}

fn value_label(host: &Host, label: &str) -> String {
    let tree = host.tree();
    Host::node(&tree, Role::TextInput, label)
        .1
        .value()
        .unwrap()
        .to_owned()
}

fn isolated_host(size: (f32, f32)) -> Host {
    let effect = |file: &str, rows: f32| {
        serde_json::json!({
            "type": "shader",
            "penShader": {"url": file, "glsl": PROGRAM},
            "uniforms": {"rows": rows, "scene": "pencil:object", "key_level": 0.625}
        })
    };
    host_with_doc(
        size,
        serde_json::json!({"version": "1.0.0", "children": [
            {"type": "rectangle", "id": "r", "width": 100, "height": 80, "effects": [
                effect("before.glsl", 35.0), effect("active.glsl", 68.08), effect("after.glsl", 84.0)
            ]},
            {"type": "rectangle", "id": "other", "width": 100, "height": 80, "effects": [
                effect("other.glsl", 60.0)
            ]}
        ]}),
        1,
    )
}

#[test]
fn loaded_shader_range_captures_only_the_pressed_uniform_and_one_history_edge() {
    let mut host = isolated_host((1298.0, 900.0));
    let original = host.state.doc.clone();
    let entries = host.state.history.past.len();
    let mut cache = op_pen_loader::SceneBuildCache::new();
    let first = cache.maybe_rebuild(&host.state).unwrap();

    let p = point(&host, ROWS, 0.25);
    host.down(p);
    assert_eq!(value_label(&host, "Rows"), "44.52");
    assert_eq!(host.state.ui.property_focus, None);
    let tree = host.tree();
    assert_eq!(Host::node(&tree, Role::TextInput, "Rows").0, tree.focus);
    assert_eq!(
        host.state.doc, original,
        "only the provisional value changes while held"
    );
    let preview = cache.maybe_rebuild(&host.state).unwrap();
    assert_ne!(row_values(&first), row_values(&preview));
    assert_eq!(row_values(&preview), [35.0, 44.52, 84.0]);

    let x = point(&host, KEY, 0.65).x;
    assert_eq!(shader_range::moved(&mut host, x), Some(true));
    assert_eq!(value_label(&host, "Rows"), "97.84");
    assert_eq!(value_label(&host, "Key"), "0.625");
    let x = point(&host, ROWS, 0.75).x;
    assert_eq!(shader_range::moved(&mut host, x), Some(true));
    assert_eq!(value_label(&host, "Rows"), "111.48");
    assert_eq!(shader_range::moved(&mut host, x), Some(false));
    assert_eq!(host.state.history.past.len(), entries);
    assert!(shader_range::finish(&mut host));
    assert!(!shader_range::finish(&mut host));
    let after = host.state.doc.clone();
    let mut expected = serde_json::to_value(&original).unwrap();
    expected["children"][0]["effects"][1]["uniforms"]["rows"] = serde_json::json!(111.48_f32);
    assert_eq!(serde_json::to_value(&after).unwrap(), expected);
    assert_eq!(host.state.history.past.len(), entries + 1);

    assert!(host.state.undo());
    assert_eq!(host.state.doc, original);
    assert_eq!(model::index(&host.state), Some(1));
    assert_eq!(value_label(&host, "Rows"), "68.08");
    assert!(host.state.redo());
    assert_eq!(host.state.doc, after);
    assert_eq!(model::index(&host.state), Some(1));

    let same = point(&host, ROWS, 0.75);
    host.click(same);
    assert_eq!(host.state.history.past.len(), entries + 1);
    assert_eq!(host.state.doc, after);
}

fn row_values(scene: &LayoutScene) -> Vec<f32> {
    scene
        .active_page()
        .unwrap()
        .find("r")
        .unwrap()
        .effect_stack
        .iter()
        .filter_map(|stage| match stage {
            SceneEffectStage::Shader(shader) => shader
                .uniforms
                .iter()
                .find(|uniform| uniform.name == "rows")
                .map(|uniform| uniform.values[0]),
            _ => None,
        })
        .collect()
}

#[test]
fn loaded_shader_range_exact_edit_keeps_pointer_values_and_keyboard_precision() {
    let mut host = isolated_host((820.0, 760.0));
    let before = host.state.doc.clone();
    let rows = value_slot(ROWS);
    let number = center(
        shader_range::number_rect(&shader_card::body(&host.state, host.layout()), rows).unwrap(),
    );
    host.click(number);
    assert_eq!(host.state.ui.property_input.text(), "68.08");
    host.click(number);
    assert_eq!(host.state.ui.property_input.text(), "68.08");
    host.key("Enter", false);
    assert_eq!(host.state.doc, before);
    assert!(host.state.history.past.is_empty());

    let p = point(&host, ROWS, 0.75);
    host.click(p);
    host.key("Enter", false);
    assert_eq!(host.state.ui.property_input.text(), "111.48");
    assert!(host.state.ui.property_input.is_select_all());
    host.state.ui.property_input.set_text("42.75125");
    host.key("Tab", false);
    assert_eq!(value_label(&host, "Rows"), "42.75125");
    assert_eq!(
        host.state.ui.property_focus,
        Some(PropertyFocus::ShaderEffectParameter(1, KEY))
    );
    host.key("Escape", false);
    let tree = host.tree();
    let (id, _) = Host::node(&tree, Role::TextInput, "Rows");
    assert_eq!(
        accessibility::host_action(&mut host, id.0, true),
        Some(true)
    );
    assert_eq!(host.state.ui.property_input.text(), "42.75125");
    host.key("Escape", false);

    let p = point(&host, STEPS, 0.5);
    host.click(p);
    assert_eq!(host.state.ui.property_input.text(), "1");
    host.state.ui.property_input.set_text("3.9");
    host.key("Enter", false);
    assert_eq!(
        value_label(&host, "Steps"),
        "3",
        "non-ranged int still uses typed normalization"
    );
}

#[test]
fn loaded_shader_range_escape_stale_selection_and_net_noop_author_nothing() {
    let mut host = isolated_host((1298.0, 900.0));
    let doc = host.state.doc.clone();
    let rows = point(&host, ROWS, 0.25);
    host.down(rows);
    assert!(model::shader_range_preview(&host.state).is_some());
    host.key("Escape", false);
    assert!(model::shader_range_preview(&host.state).is_none());
    assert_eq!(model::index(&host.state), Some(1));
    assert!(!shader_range::finish(&mut host));
    assert_eq!(host.state.doc, doc);

    let quarter = point(&host, ROWS, 0.25);
    host.click(quarter);
    assert!(host.state.undo());
    let different = point(&host, ROWS, 0.75);
    host.down(different);
    let origin = point(&host, ROWS, (8.0 + 222.0 * 0.42) / 238.0).x;
    assert_eq!(shader_range::moved(&mut host, origin), Some(true));
    assert!(shader_range::finish(&mut host));
    assert_eq!(host.state.doc, doc);
    assert!(host.state.history.can_redo());
    host.state
        .set_single_selection(op_editor_core::NodeId::new("other"));
    assert!(model::open(&mut host.state, 0));
    let stale = point(&host, ROWS, 0.25);
    host.down(stale);
    host.state
        .set_single_selection(op_editor_core::NodeId::new("r"));
    assert!(model::open(&mut host.state, 1));
    assert!(!shader_range::finish(&mut host));
    assert_eq!(host.state.doc, doc);
    assert!(host.state.history.past.is_empty() && host.state.history.can_redo());
}

#[test]
fn loaded_shader_range_discriminates_inset_steps_and_integer_reflection() {
    use shader_range::Range;

    let from = |kind, min, max| {
        Range::new(&Parameter {
            name: "scalar".into(),
            slot: "scalar".into(),
            kind,
            label: None,
            default: None,
            range: Some([min, max]),
        })
        .unwrap()
    };
    let rows = from(ParameterKind::Float, 16.0, 140.0);
    let gain = from(ParameterKind::Float, 0.0, 4.0);
    let source = from(ParameterKind::Float, 0.0, 1.0);
    let integer = from(ParameterKind::Integer, 0.0, 7.0);
    for left in [336.0, 814.0] {
        let sample =
            |range: Range, offset| range.point_value([left, 238.0], left + offset).unwrap();
        for (offset, authored, display) in [
            (9.0, 16.0, "16"),
            (59.5, 44.52, "45"),
            (119.0, 78.0, "78"),
            (154.7, 97.84, "98"),
            (178.5, 111.48, "111"),
            (237.0, 140.0, "140"),
        ] {
            let value = sample(rows, offset);
            assert_eq!(value, authored);
            assert_eq!(rows.display(f64::from(value)), display);
        }
        assert_eq!(sample(gain, 12.0), 0.08);
        assert_eq!(sample(gain, 59.5), 0.92);
        assert_eq!(gain.display(f64::from(sample(gain, 119.0))), "2.00");
        assert_eq!(source.display(f64::from(sample(source, 119.0))), "0.50");
        assert_eq!(sample(integer, 119.0), 4.0);
    }
    assert_eq!(rows.display(68.08), "68");
}
