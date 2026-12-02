use super::*;
use serde_json::json;

fn design() -> EditorState {
    let mut state = EditorState::new();
    *state.active_children_mut() = vec![serde_json::from_value(json!({
        "id": "board", "type": "frame", "name": "Library",
        "width": 390, "height": 844, "layout": "vertical", "gap": 12,
        "fill": [{"type":"solid","color":"#123456"}],
        "children": [
            {"id": "title", "type": "text", "content": "An inherited title", "fontSize": 24},
            {"id": "detail", "type": "text", "content": "An inherited detail", "fontSize": 16}
        ]
    }))
    .unwrap()];
    state
}

#[test]
fn layout_applies_a_real_edit_to_a_copy_without_restyling_the_board() {
    let seed = design();
    let changed = apply_edit(&seed, r#"U("board", {gap: 36});"#, IterationMode::Layout).unwrap();
    let old = serde_json::to_value(&seed.active_children()[0]).unwrap();
    let new = serde_json::to_value(&changed.active_children()[0]).unwrap();
    assert_eq!(old["gap"], 12.0);
    assert_eq!(new["gap"], 36.0);
    assert_eq!(old["fill"], new["fill"]);
    assert_eq!(old["children"], new["children"]);
    assert!(matches!(
        apply_edit(
            &seed,
            r##"U("board", {gap: 36, fill: "#ff6699"});"##,
            IterationMode::Layout
        ),
        Err(IterationError::WrongMode(IterationMode::Layout))
    ));
    let reordered = apply_edit(
        &seed,
        "```text\nM(\"detail\", \"board\", 0)\nU(\"board\", {\"gap\": 36})\n```",
        IterationMode::Layout,
    )
    .unwrap();
    let root = &reordered.active_children()[0];
    assert_eq!(root.children().unwrap()[0].id_str(), "detail");
    assert!(matches!(
        apply_edit(&seed, r#"D("title")"#, IterationMode::Layout),
        Err(IterationError::WrongMode(IterationMode::Layout))
    ));
}

#[test]
fn style_and_creative_have_different_success_contracts() {
    let seed = design();
    let styled = apply_edit(
        &seed,
        r##"U("board", {fill: "#ff6699"});"##,
        IterationMode::Style,
    )
    .unwrap();
    assert_ne!(styled.active_children()[0], seed.active_children()[0]);
    assert_eq!(
        styled.active_children()[0].children(),
        seed.active_children()[0].children()
    );
    assert!(matches!(
        apply_edit(&seed, r#"U("board", {gap: 36});"#, IterationMode::Style),
        Err(IterationError::WrongMode(IterationMode::Style))
    ));
    let changed = apply_edit(
        &seed,
        r#"U("title", {content: "Exhibit · Browse the shelves"});"#,
        IterationMode::Creative,
    )
    .unwrap();
    assert!(context(changed.active_children())
        .unwrap()
        .contains("Exhibit"));
    assert!(parse_plan(
        r#"{"summary":"Rearrange the content"}"#,
        IterationMode::Creative
    )
    .is_err());
    assert!(parse_plan(
        r#"{"summary":"Try an exhibit","inspiration":"museum exhibition design"}"#,
        IterationMode::Creative
    )
    .is_ok());
}

#[test]
fn a_rename_or_an_unrelated_replacement_cannot_masquerade_as_an_iteration() {
    let seed = design();
    assert!(matches!(
        apply_edit(
            &seed,
            r#"U("board", {name: "Cosmetic name"});"#,
            IterationMode::Creative
        ),
        Err(IterationError::NoChanges)
    ));
    for script in [
        r#"D("board");"#,
        r#"I(null, {type: "frame", width:390, height:844});"#,
    ] {
        let result = apply_edit(&seed, script, IterationMode::Creative);
        assert!(
            matches!(result, Err(IterationError::ReplacedArtboards)),
            "artboard edit was not caught by the root guard: {:?}",
            result.err()
        );
    }
    assert!(context(seed.active_children())
        .unwrap()
        .contains("An inherited title"));
}

#[test]
fn context_uses_predecessor_ids_and_omits_embedded_asset_payloads() {
    let mut seed = design();
    seed.active_children_mut().push(
        serde_json::from_value(json!({
            "id": "photo", "type": "rectangle", "width": 390, "height": 320,
            "fill": [{"type": "image", "url": "data:image/png;base64,NOT_SENT_TO_MODEL"}]
        }))
        .unwrap(),
    );
    let payload = context(seed.active_children()).unwrap();
    assert!(payload.contains("An inherited title") && payload.contains("\"photo\""));
    assert!(!payload.contains("NOT_SENT_TO_MODEL"));
}
