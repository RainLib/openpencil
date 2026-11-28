use super::*;
use jian_ops_schema::{node::PenNode, page::PenPage};

const ART: &str = r##"<svg viewBox="0 0 48 48">
  <g><path d="M2 2L10 20H2Z" fill="#ff5522"/><circle cx="30" cy="20" r="6"/></g>
</svg>"##;

fn ready() -> EditorState {
    let mut state = EditorState::new();
    state.svg_generation.quiver_available = true;
    state.chat.set_input_text("  Two flat vector marks  ");
    state
}

fn launch(state: &mut EditorState) -> SvgGenerationRequest {
    assert_eq!(state.request_quiver_svg(), Ok(true));
    assert_eq!(state.request_quiver_svg(), Err(SvgGenerationFailure::Busy));
    let request = state.svg_generation.take_request().unwrap();
    assert!(state.svg_generation.take_request().is_none());
    assert_eq!(request.prompt, "Two flat vector marks");
    request
}

#[test]
fn exact_draft_inserts_editable_geometry_as_one_undo_without_sending_chat() {
    let mut state = ready();
    let request = launch(&mut state);
    state
        .chat
        .set_input_text("Start a new draft while it loads");
    assert_eq!(
        state.finish_quiver_svg(request.id, Point2D::new(100.0, 200.0), Ok(ART.into())),
        Ok(true)
    );
    let PenNode::Group(group) = &state.active_children()[0] else {
        panic!("editable SVG group")
    };
    let PenNode::Group(inner) = &group.children.as_ref().unwrap()[0] else {
        panic!("SVG group structure")
    };
    let children = inner.children.as_ref().unwrap();
    assert!(matches!(
        children.as_slice(),
        [PenNode::Ellipse(_), PenNode::Path(_)]
    ));
    assert!(!state.svg_generation.is_busy());
    assert_eq!(state.chat.input.text(), "Start a new draft while it loads");
    assert!(state.chat.messages.is_empty());
    assert!(state.is_dirty());
    assert!(state.undo());
    assert!(state.active_children().is_empty());
    assert!(!state.history.can_undo());
    assert!(!state.is_dirty());
}

#[test]
fn failure_and_late_reply_do_not_change_revision_or_clear_new_job() {
    let mut state = ready();
    let old = launch(&mut state);
    state.replace_document(EditorState::new().doc);
    let new = launch(&mut state);
    assert_ne!(old.id, new.id);
    assert_eq!(
        state.finish_quiver_svg(old.id, Point2D::ZERO, Ok(ART.into())),
        Ok(false)
    );
    assert!(state.svg_generation.is_busy());
    assert_eq!(
        state.finish_quiver_svg(new.id, Point2D::ZERO, Ok("<svg>not a drawing</svg>".into())),
        Err(SvgGenerationFailure::EmptyVector)
    );
    assert!(!state.svg_generation.is_busy());
    assert!(!state.is_dirty());
    assert!(state.active_children().is_empty());
}

fn page(id: &str) -> PenPage {
    PenPage {
        id: id.into(),
        name: id.into(),
        children: Vec::new(),
        background_color: None,
        state: None,
        lifecycle: None,
    }
}

#[test]
fn delivers_to_original_page_but_not_a_deleted_page_even_with_numeric_id() {
    let mut state = ready();
    state.doc.pages = Some(vec![page("0"), page("main")]);
    let request = launch(&mut state);
    state.ui.active_page_index = 1;
    assert_eq!(
        state.finish_quiver_svg(request.id, Point2D::ZERO, Ok(ART.into())),
        Ok(true)
    );
    assert_eq!(state.ui.active_page_index, 1);
    assert!(state.active_children().is_empty());
    assert_eq!(state.doc.pages.as_ref().unwrap()[0].children.len(), 1);
    state.ui.active_page_index = 0;
    let next = launch(&mut state);
    state.doc.pages.as_mut().unwrap().remove(0);
    assert_eq!(
        state.finish_quiver_svg(next.id, Point2D::ZERO, Ok(ART.into())),
        Err(SvgGenerationFailure::TargetChanged)
    );
    assert!(state.active_children().is_empty());
}

#[test]
fn rejects_unconfigured_empty_oversized_and_excessively_nested_output() {
    let mut state = ready();
    state.svg_generation.quiver_available = false;
    assert_eq!(
        state.request_quiver_svg(),
        Err(SvgGenerationFailure::Unavailable)
    );
    state.svg_generation.quiver_available = true;
    state.chat.set_input_text("  ");
    assert_eq!(state.request_quiver_svg(), Ok(false));
    state
        .chat
        .set_input_text("画".repeat(MAX_SVG_PROMPT_CHARS + 1));
    assert_eq!(
        state.request_quiver_svg(),
        Err(SvgGenerationFailure::PromptTooLong)
    );
    state.chat.set_input_text("  Two flat vector marks  ");
    let request = launch(&mut state);
    let nested = format!(
        "<svg>{}{}{}{}</svg>",
        "<g>".repeat(80),
        r#"<circle r="2"/>"#,
        "</g>".repeat(80),
        r#"<circle r="2"/>"#
    );
    assert_eq!(
        state.finish_quiver_svg(request.id, Point2D::ZERO, Ok(nested)),
        Err(SvgGenerationFailure::EmptyVector)
    );
    assert!(state.active_children().is_empty());
    assert!(!state.history.can_undo());
}
