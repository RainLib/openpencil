use super::*;
use crate::{own_bounds, Tool};
use serde_json::{json, Value};

fn seed(locked: bool) -> EditorState {
    let doc = json!({"version":"1.0.0", "children":[{
        "type":"frame","id":"board","x":100,"y":120,"width":200,"height":150,"layout":"none",
        "children":[
            {"type":"rectangle","id":"box","x":22,"y":24,"width":40,"height":32,
                "cornerRadius":[2,4,6,8],"locked":locked,
                "stroke":{"thickness":8,"align":"inside","dashPattern":[3,6],"dashOffset":2,
                    "fill":[{"type":"solid","color":"#000000"}]}},
            {"type":"text","id":"label","x":36,"y":74,"fontSize":16,"lineHeight":1.4,
                "letterSpacing":1,"content":"R82 text","textGrowth":"auto"}
        ]
    }]});
    let mut state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    state.set_single_selection(NodeId::new("board"));
    state.tool = Tool::Scale;
    state
}

fn fixture_selection(state: &EditorState) -> Option<ScaleSelection> {
    ScaleSelection::capture(state, own_bounds(state.selected_node()?))
}

#[test]
fn scale_preview_is_detached_and_one_undo_restores_the_entire_frame() {
    let mut state = seed(false);
    let original = state.doc.clone();
    let revision = state.document_revision();
    let source = fixture_selection(&state).unwrap();
    let preview = source
        .prepare(&state, 1.5, ScaleAnchor { x: 0.5, y: 0.5 })
        .unwrap();
    let staged = preview.preview_roots(&state).unwrap();
    assert_eq!(state.doc, original);
    assert_eq!(state.document_revision(), revision);
    assert!(!state.history.can_undo());
    assert!(preview.commit(&mut state));
    assert_eq!(state.active_children(), staged.as_slice());
    let v: Value = serde_json::to_value(state.selected_node().unwrap()).unwrap();
    assert_eq!((v["x"].as_f64(), v["y"].as_f64()), (Some(50.0), Some(82.5)));
    assert_eq!(
        (v["width"].as_f64(), v["height"].as_f64()),
        (Some(300.0), Some(225.0))
    );
    let rect = &v["children"][0];
    assert_eq!(
        (rect["x"].as_f64(), rect["y"].as_f64()),
        (Some(33.0), Some(36.0))
    );
    assert_eq!(
        (rect["width"].as_f64(), rect["height"].as_f64()),
        (Some(60.0), Some(48.0))
    );
    assert_eq!(rect["cornerRadius"], json!([3.0, 6.0, 9.0, 12.0]));
    assert_eq!(rect["stroke"]["thickness"], json!(12.0));
    assert_eq!(rect["stroke"]["dashPattern"], json!([4.5, 9.0]));
    assert_eq!(rect["stroke"]["dashOffset"], json!(3.0));
    let text = &v["children"][1];
    assert_eq!(
        (text["x"].as_f64(), text["y"].as_f64()),
        (Some(54.0), Some(111.0))
    );
    assert_eq!(text["fontSize"], json!(24.0));
    assert_eq!(text["lineHeight"], json!(1.4));
    assert_eq!(text["letterSpacing"], json!(1.5));
    assert_eq!(text["textGrowth"], json!("auto"));
    assert!(text.get("width").is_none());
    assert_eq!(state.history.past.len(), 1);
    let reopened = jian_ops_schema::load_str(&serde_json::to_string(&state.doc).unwrap())
        .unwrap()
        .value;
    assert_eq!(reopened, state.doc);
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert_eq!(state.tool, Tool::Scale);
    assert!(!state.history.can_undo());
}

#[test]
fn scale_rejects_uneditable_or_stale_targets_without_a_partial_edit() {
    let mut locked = seed(true);
    assert!(fixture_selection(&locked).is_none());
    assert!(!locked.history.can_undo());
    assert_eq!(locked.document_revision(), 0);
    locked = seed(false);
    let source = fixture_selection(&locked).unwrap();
    let anchor = ScaleAnchor { x: 0.0, y: 0.0 };
    assert!(source.prepare(&locked, 1.0, anchor).is_none());
    assert!(source.prepare(&locked, f64::MAX, anchor).is_none());
    let edit = source.prepare(&locked, 2.0, anchor).unwrap();
    locked.set_single_selection(NodeId::new("box"));
    assert!(edit.preview_roots(&locked).is_none());
    assert!(!edit.commit(&mut locked));
    assert!(!locked.history.can_undo());
}
