use super::editor_navigation::{self as nav, Action, Outcome};
use super::host_canvas_geometry::{canvas_doc_point_unclamped, toggle_editor_sidebar};
use op_editor_core::{toolbar_state::EditorNavigationView as View, EditorState, NodeId};

const H: f32 = 1029.0;
const W: f32 = 1298.0;
const UNMODIFIED: (bool, bool, bool) = (false, false, false);

fn sample() -> EditorState {
    let mut state = EditorState::new();
    state.doc = serde_json::from_str(include_str!(
        "../../../../docs/testing/fixtures/editor-ux-pair.op"
    ))
    .unwrap();
    state.editor_ui.home.hide();
    state
}

fn key(state: &mut EditorState, value: &str) -> Outcome {
    nav::key(state, value, None, UNMODIFIED, false, (W, H), 0)
}

#[test]
fn finds_nested_layers_by_case_insensitive_name_id_and_document_text() {
    for (query, expected) in [
        ("RecTangle", "square-card"),
        ("SQUARE-CARD", "square-card"),
        ("画布样本", "caption"),
    ] {
        let mut state = sample();
        nav::toggle(&mut state, View::Layers, 0);
        assert!(nav::text(&mut state, query, 0));
        assert_eq!(
            key(&mut state, "Enter"),
            Outcome::Run(Action::SelectLayer(NodeId::new(expected)))
        );
        assert_eq!(state.editor_ui.editor_navigation.view, None);
    }
}

#[test]
fn find_cancel_leaves_no_selection_and_palette_preserves_the_document() {
    let mut state = sample();
    let original = state.doc.clone();
    let selection = NodeId::new("board-1");
    state.set_single_selection(selection.clone());
    nav::toggle(&mut state, View::Layers, 0);
    assert!(state.selection.is_empty() && !state.property_panel_visible());
    assert!(nav::text(&mut state, "does not exist", 0));
    assert_eq!(key(&mut state, "Enter"), Outcome::Handled);
    assert_eq!(key(&mut state, "Escape"), Outcome::Handled);
    assert!(state.selection.is_empty() && !state.property_panel_visible());
    assert_eq!(key(&mut state, "Escape"), Outcome::Ignored);
    state.set_single_selection(selection.clone());
    nav::toggle(&mut state, View::Commands, 0);
    assert_eq!(
        nav::press(&mut state, crate::Point2D::new(400.0, 790.0), W, H, 0),
        Outcome::Handled
    );
    assert_eq!(state.selection.anchor, selection);
    assert_eq!(state.doc, original);
}

#[test]
fn sidebar_does_not_move_the_document_point_when_it_discloses_or_collapses() {
    let mut state = sample();
    state.viewport.pan(41.0, -11.0);
    state.viewport.zoom = 1.6;
    let reference = canvas_doc_point_unclamped(&state, 520.0, 330.0);
    for _ in 0..2 {
        toggle_editor_sidebar(&mut state);
        let actual = canvas_doc_point_unclamped(&state, 520.0, 330.0);
        assert!((actual - reference).length() < 0.01);
    }
}

#[test]
fn zoom_menu_exposes_presets_and_disables_selection_without_an_anchor() {
    let mut state = sample();
    nav::toggle(&mut state, View::Zoom, 0);
    assert_eq!(key(&mut state, "Enter"), Outcome::Handled);
    assert_eq!(key(&mut state, "ArrowUp"), Outcome::Handled);
    assert_eq!(
        key(&mut state, "Enter"),
        Outcome::Run(Action::ZoomPercent(200))
    );
    nav::toggle(&mut state, View::Zoom, 0);
    for _ in 0..5 {
        assert_eq!(key(&mut state, "ArrowDown"), Outcome::Handled);
    }
    assert_eq!(
        key(&mut state, "Enter"),
        Outcome::Run(Action::ZoomPercent(100))
    );
    assert_eq!(
        nav::zoom_shortcut("!", "", false, true, false),
        Some(Action::ZoomFit)
    );
    assert_eq!(
        nav::zoom_shortcut("@", "", false, true, false),
        Some(Action::ZoomSelection)
    );
}
