//! Translate Pen's named, first-match rules to canonical component variants.

use op_editor_core::component_variants::{ComponentVariantSet, VariantAxis, ANY_VARIANT_VALUE};
use serde_json::{Map, Value};

pub(super) fn decode(group: &Value) -> Option<ComponentVariantSet> {
    let axes = group
        .get("reusable")?
        .as_object()?
        .iter()
        .map(|(name, values)| {
            Some(VariantAxis {
                name: name.clone(),
                values: values
                    .as_array()?
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned))
                    .collect::<Option<_>>()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let mut members = Vec::new();
    for child in group.get("children")?.as_array()? {
        let Some(rule) = child.get("reusable") else {
            continue;
        };
        if rule != &Value::Bool(true) && !rule.is_object() {
            continue;
        }
        members.push((
            child.get("id")?.as_str()?.to_owned(),
            choices(&axes, rule.as_object(), ANY_VARIANT_VALUE)?,
        ));
    }
    ComponentVariantSet::from_native_axes(axes, members)
}

fn choices(
    axes: &[VariantAxis],
    rules: Option<&Map<String, Value>>,
    omitted: usize,
) -> Option<Vec<usize>> {
    let selected = axes
        .iter()
        .map(|axis| match rules.and_then(|r| r.get(&axis.name)) {
            None => Some(omitted),
            Some(value) => {
                let value = value.as_str()?;
                axis.values.iter().position(|allowed| allowed == value)
            }
        });
    selected.collect()
}

pub(super) fn convert_group(group: &mut Map<String, Value>, set: &ComponentVariantSet) -> bool {
    let Some(marker) = set.marker() else {
        return false;
    };
    group.insert("type".into(), "group".into());
    group.insert("explain".into(), marker.into());
    group.remove("reusable");
    group.entry("layout").or_insert_with(|| "horizontal".into());
    for key in ["width", "height"] {
        group.entry(key).or_insert_with(|| "fit_content".into());
    }
    if let Some(Value::Array(children)) = group.get_mut("children") {
        for child in children.iter_mut().filter_map(Value::as_object_mut) {
            if child
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| set.member(id).is_some())
            {
                // The descriptor also registers native non-frame members.
                child.insert("reusable".into(), Value::Bool(true));
            }
        }
    }
    true
}

pub(super) fn retarget(
    reference: &mut Map<String, Value>,
    set: &ComponentVariantSet,
) -> Option<()> {
    let rules = match reference.get("variant") {
        None => None,
        Some(value) => Some(value.as_object()?),
    };
    let choices = choices(&set.axes, rules, 0)?;
    let member = set.matching(&choices)?;
    let explain = reference.get("explain").and_then(Value::as_str);
    if let Some(explain) = ComponentVariantSet::native_instance_marker(explain, member, &choices) {
        reference.insert("explain".into(), explain.into());
    }
    reference.insert("ref".into(), member.component_id.clone().into());
    Some(())
}

#[cfg(test)]
mod tests {
    use jian_ops_schema::node::{PenNode, RefNode, TextContent};
    use op_editor_core::{walkers, EditorState, NodeId, PenNodeExt};

    const SAMPLE: &str =
        include_str!("../../../../docs/testing/r273-pen-variant-files/variants.pen");

    fn reference<'a>(state: &'a EditorState, id: &str) -> &'a RefNode {
        let PenNode::Ref(r) =
            walkers::find_node(state.active_children(), &NodeId::new(id)).unwrap()
        else {
            panic!("the instance is still an authored Ref");
        };
        r
    }

    fn caption(state: &EditorState, ref_child_id: &str) -> String {
        let roots = op_editor_core::ref_resolve::resolve_refs_for_canvas_roots_with_components(
            state.active_children(),
            &state.components,
            &state.doc,
        );
        let PenNode::Text(node) = walkers::find_node(&roots, &NodeId::new(ref_child_id)).unwrap()
        else {
            panic!("the selected source has a text child");
        };
        let TextContent::Plain(text) = &node.content else {
            panic!("plain caption")
        };
        text.clone()
    }

    #[test]
    fn pen_dev_variants_keep_first_rule_request_defaults_and_dormant_overrides() {
        let parsed = crate::load_canonical_with_compatibility(SAMPLE).unwrap();
        assert!(parsed.compatibility.pen_dev_diagnostics.is_empty());
        let mut state = EditorState::from_document(parsed.loaded.value);
        let id = "large-instance";
        let r = reference(&state, id);
        assert_eq!(r.target, "large-fallback");
        assert_eq!(
            reference(&state, "default-instance").target,
            "default-button"
        );
        assert_eq!(
            caption(&state, "large-instance__large-caption"),
            "Keep this override"
        );
        let (_, set) =
            op_editor_core::component_variants::set_for_component(&state.doc, &r.target).unwrap();
        assert!(set.native_order());
        let size = set
            .axes
            .iter()
            .position(|axis| axis.name == "Size")
            .unwrap();
        let tone = set
            .axes
            .iter()
            .position(|axis| axis.name == "Tone")
            .unwrap();
        assert_eq!(set.instance_values(r).unwrap()[tone], 1);
        assert_eq!(set.instance_values(r).unwrap()[size], 1);
        let overrides = r.descendants.clone();
        state.set_single_selection(NodeId::new(id));
        assert!(state.set_instance_variant_axis(tone, 0));
        assert_eq!(reference(&state, id).target, "large-fallback");
        assert!(state.set_instance_variant_axis(size, 0));
        assert_eq!(reference(&state, id).target, "default-button");
        assert_eq!(caption(&state, "large-instance__default-caption"), "Start");
        assert_eq!(reference(&state, id).descendants, overrides);
        assert!(state.undo());
        assert_eq!(
            caption(&state, "large-instance__large-caption"),
            "Keep this override"
        );
        assert!(state.redo());
        let saved = serde_json::to_string(&state.doc).unwrap();
        let mut cold = EditorState::from_document(jian_ops_schema::load_str(&saved).unwrap().value);
        cold.set_single_selection(NodeId::new(id));
        assert!(cold.set_instance_variant_axis(size, 1));
        assert_eq!(
            caption(&cold, "large-instance__large-caption"),
            "Keep this override"
        );
    }

    #[test]
    fn an_unmatched_selector_does_not_duplicate_the_whole_native_set() {
        let no_match = SAMPLE.replace(
            r#""Tone":"Accent","Size":"Large"},"x":248"#,
            r#""Tone":"Accent","Size":"Small"},"x":248"#,
        );
        let parsed = crate::load_canonical_with_compatibility(&no_match).unwrap();
        assert_eq!(parsed.compatibility.pen_dev_diagnostics.len(), 1);
        let state = EditorState::from_document(parsed.loaded.value);
        assert_eq!(reference(&state, "large-instance").target, "buttons");
        let resolved = op_editor_core::ref_resolve::resolve_refs_for_canvas(&state.doc);
        let layers = &resolved.pages.unwrap()[0].children;
        assert!(!layers.iter().any(|node| node.id_str() == "large-instance"));
        assert!(layers.iter().any(|node| node.id_str() == "buttons"));
    }
}
