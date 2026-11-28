use super::*;
use crate::{NodeId, SelectionState};
use serde_json::{json, Value};

fn fixture(value: Value) -> EditorState {
    EditorState::from_document(serde_json::from_value(value).unwrap())
}

fn select(state: &mut EditorState, ids: &[&str]) {
    state.selection = SelectionState::from_ids(ids.iter().map(|id| NodeId::new(*id)).collect());
}

#[test]
fn registering_pages_out_of_order_preserves_the_document_entry_and_undo() {
    let mut state = fixture(json!({
        "version":"1.1","children":[],
        "pages":[
            {"id":"a","name":"First","children":[{
                "type":"frame","id":"home","name":"Start",
                "children":[{"type":"rectangle","id":"cta","events":{"onTap":[{"push":"'/detail'"}]}}]
            }]},
            {"id":"b","name":"Second","children":[{"type":"frame","id":"detail","name":"Detail"}]}
        ]
    }));
    let before = state.doc.clone();
    assert!(!has_authored_screens(&before));
    assert!(state.set_active_page(1));
    select(&mut state, &["detail"]);
    assert!(state.mark_selected_frame_as_screen());
    assert_eq!(state.selected_node().and_then(screen_path), Some("/detail"));
    state.undo();
    assert_eq!(state.doc, before);
    state.redo();
    assert_eq!(
        screen_path(&state.doc.pages.as_ref().unwrap()[1].children[0]),
        Some("/detail")
    );

    assert!(state.set_active_page(0));
    select(&mut state, &["home"]);
    assert!(state.mark_selected_frame_as_screen());
    assert_eq!(state.selected_node().and_then(screen_path), Some("/"));
    let pages = state.doc.pages.as_ref().unwrap();
    assert_eq!(
        pages[0].children[0].children().unwrap(),
        before.pages.unwrap()[0].children[0].children().unwrap(),
    );
    let (projected, _) = jian_ops_schema::screen_projection::project_screens(&state.doc);
    let routes = projected.unwrap().0.routes.unwrap();
    assert_eq!(routes.entry, "/");
    assert!(routes.routes.contains_key("/detail"));
    assert!(!state.mark_selected_frame_as_screen());
}

#[test]
fn route_suffixes_are_unique_across_pages_and_unusable_markers_can_be_repaired() {
    let mut state = fixture(json!({
        "version":"1.1",
        "children":[{"type":"frame","id":"ignored","screen":"/settings-2"}],
        "pages":[
            {"id":"first","name":"First","children":[
                {"type":"frame","id":"entry","screen":"/"},
                {"type":"frame","id":"existing","screen":"/settings"}
            ]},
            {"id":"second","name":"Second","children":[
                {"type":"frame","id":"repair","screen":"not-a-path","name":"Settings"},
                {"type":"frame","id":"nonlatin","name":"设置"}
            ]}
        ]
    }));
    state.set_active_page(1);
    select(&mut state, &["repair"]);
    assert!(state.mark_selected_frame_as_screen());
    assert_eq!(
        state.selected_node().and_then(screen_path),
        Some("/settings-2")
    );
    select(&mut state, &["nonlatin"]);
    assert!(state.mark_selected_frame_as_screen());
    assert_eq!(
        state.selected_node().and_then(screen_path),
        Some("/screen-3")
    );
}

#[test]
fn refuses_nonframes_hidden_locked_nested_and_multiple_selection() {
    let mut state = fixture(json!({
        "version":"1.1","children":[
            {"type":"frame","id":"frame","children":[{"type":"frame","id":"nested","screen":"/ignored"}]},
            {"type":"rectangle","id":"rect"},
            {"type":"frame","id":"locked","locked":true},
            {"type":"frame","id":"hidden","visible":false}
        ]
    }));
    assert!(!has_authored_screens(&state.doc));
    let before = state.doc.clone();
    for ids in [
        vec!["frame", "rect"],
        vec!["nested"],
        vec!["rect"],
        vec!["locked"],
        vec!["hidden"],
    ] {
        select(&mut state, &ids);
        assert!(!state.mark_selected_frame_as_screen(), "{ids:?}");
        assert_eq!(state.doc, before);
    }
}
