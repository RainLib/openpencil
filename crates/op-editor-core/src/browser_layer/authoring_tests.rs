use super::*;

const FIRST: &str = "https://example.org/first";
const SECOND: &str = "https://example.org/second";

fn edit(state: &mut EditorState, field: BrowserField, value: &str) {
    assert!(state.begin_browser_edit(field, 1));
    let draft = state.browser_draft_mut().unwrap();
    assert!(draft.input.is_select_all() || draft.input.text().is_empty());
    draft.insert(value, 2);
    assert!(state.commit_browser_draft());
}

fn create(state: &mut EditorState, address: &str) -> NodeId {
    state.tool = Tool::Browser;
    assert!(state.begin_browser_creation(Point2D::new(29.0, 57.0), 0));
    state.browser_draft_mut().unwrap().insert(address, 1);
    assert!(state.commit_browser_draft());
    state.selection.anchor.clone()
}

#[test]
fn tool_inserts_an_empty_selected_slot_at_the_cursor_and_escape_keeps_it() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.tool = Tool::Browser;
    let cursor = Point2D::new(29.0, 57.0);
    assert!(state.begin_browser_creation(cursor, 0));
    assert_eq!(state.tool, Tool::Select);
    let bounds = creation_bounds(cursor);
    let slot = selected_slot(&state).unwrap();
    assert_eq!(slot.base.x, Some(f64::from(bounds.origin.x)));
    assert_eq!(slot.base.y, Some(f64::from(bounds.origin.y)));
    assert_eq!(bounds.origin + bounds.size * 0.5, cursor);
    assert!(draft(&state).unwrap().canvas_entry);
    assert!(!has_source(slot));
    assert_eq!(state.history_push_count, 1);
    assert!(state.cancel_browser_draft());
    assert_eq!(state.active_children().len(), 1);
    assert!(state.undo());
    assert!(state.active_children().is_empty());
}

#[test]
fn browser_tool_prompt_and_updates_are_independent_single_undo_steps() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();

    let id = create(&mut state, FIRST);
    assert_eq!(state.history_push_count, 2);
    let selected = selected_browser(&state).unwrap();
    assert!(is_authored(selected));
    assert_eq!(selected.base.name.as_deref(), Some("Browser"));
    assert_eq!(source(selected).unwrap().url(), FIRST);
    assert_eq!(selected_slot(&state).unwrap().base.id, id.as_str());
    assert!(state.undo());
    assert!(!has_source(selected_browser(&state).unwrap()));
    assert!(state.undo());
    assert!(state.active_children().is_empty());
    assert!(state.redo());
    assert!(state.redo());
    edit(&mut state, BrowserField::Url, SECOND);
    assert_eq!(state.history_push_count, 3);
    edit(&mut state, BrowserField::Url, SECOND);
    assert_eq!(state.history_push_count, 3, "same URL is a no-op");

    assert!(state.begin_browser_edit(BrowserField::Device, 3));
    state.browser_draft_mut().unwrap().device_row = 1;
    assert!(state.commit_browser_draft());
    assert_eq!(state.history_push_count, 4);
    let size = |s: &EditorState| {
        let frame = crate::own_bounds(s.selected_node().unwrap());
        [frame.w, frame.h]
    };
    assert_eq!(size(&state), [390.0, 844.0]);
    edit(&mut state, BrowserField::Zoom, "125%");
    assert_eq!(state.history_push_count, 5);
    assert_eq!(size(&state), [487.5, 1055.0]);
    assert!(state.undo());
    let props = |s: &EditorState| properties(selected_browser(s).unwrap()).unwrap();
    assert_eq!(props(&state).page_zoom(), 1.0);
    assert_eq!(size(&state), [390.0, 844.0]);
    assert_eq!(props(&state).device_id.as_deref(), Some("phone"));
    assert!(state.redo());
    assert_eq!(props(&state).page_zoom(), 1.25);
    let doc = serde_json::to_string(&state.doc).unwrap();
    let mut reopened = EditorState::from_document(serde_json::from_str(&doc).unwrap());
    reopened.set_single_selection(id);
    assert_eq!(props(&state), props(&reopened));
    assert!(reopened.set_selected_browser_device(None));
    assert_eq!(size(&reopened), [1200.0, 1200.0]);
    assert!(reopened.undo());
    assert_eq!(size(&reopened), [487.5, 1055.0]);
    assert!(draft(&reopened).is_none());
}

#[test]
fn blank_toggle_and_layer_sidebar_requests_never_retarget_or_present() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    set_sidebar_capability(&mut state, true, false);
    request_sidebar_toggle(&mut state);
    assert_eq!(
        take_sidebar_request(&mut state),
        Some(BrowserSidebarRequest::Toggle)
    );
    assert_eq!(take_sidebar_request(&mut state), None);
    assert_eq!(take_presentation_request(&mut state), None);

    let a = create(&mut state, FIRST);
    let b = create(&mut state, SECOND);
    let revision = state.document_revision();
    request_sidebar_for_selected(&mut state);
    assert_eq!(
        take_sidebar_request(&mut state),
        Some(BrowserSidebarRequest::Show(
            BrowserSource::parse(SECOND).unwrap()
        ))
    );
    assert_eq!(state.document_revision(), revision);

    request_sidebar_for_selected(&mut state);
    state.set_single_selection(a);
    state.set_single_selection(b.clone());
    assert_eq!(
        take_sidebar_request(&mut state),
        None,
        "even a temporary selection change revokes"
    );
    request_sidebar_for_selected(&mut state);
    edit(&mut state, BrowserField::Url, FIRST);
    assert_eq!(take_sidebar_request(&mut state), None);
    request_sidebar_for_selected(&mut state);
    state.replace_document(state.doc.clone());
    state.set_single_selection(b);
    assert_eq!(
        take_sidebar_request(&mut state),
        None,
        "same id in a different document is stale"
    );

    request_sidebar_toggle(&mut state);
    set_sidebar_capability(&mut state, false, true);
    assert!(
        !state
            .editor_ui
            .editor_navigation
            .browser_presentation
            .sidebar_open
    );
    assert_eq!(take_sidebar_request(&mut state), None);
}

#[test]
fn authored_address_denials_and_selection_switch_do_not_write_into_the_document() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    let auth_origin = BrowserSource::parse(FIRST).unwrap().origin();
    set_authoring_denied_origins(&mut state, &[auth_origin]);
    state.tool = Tool::Browser;
    assert!(state.begin_browser_creation(Point2D::ZERO, 0));
    state.browser_draft_mut().unwrap().insert(FIRST, 1);
    assert!(!state.commit_browser_draft());
    assert!(draft(&state).unwrap().error.unwrap().contains("editor"));
    assert!(!has_source(selected_slot(&state).unwrap()));
    assert_eq!(
        state.history_push_count, 1,
        "only the empty layer was inserted"
    );

    set_authoring_denied_origins(&mut state, &[]);
    let first = create(&mut state, FIRST);
    let second = create(&mut state, SECOND);
    assert!(state.begin_browser_edit(BrowserField::Url, 0));
    state
        .browser_draft_mut()
        .unwrap()
        .insert("https://example.net/", 1);
    state.set_single_selection(first);
    assert!(!state.commit_browser_draft());
    assert_eq!(
        source(selected_browser(&state).unwrap()).unwrap().url(),
        FIRST
    );
    state.set_single_selection(second);
    assert_eq!(
        source(selected_browser(&state).unwrap()).unwrap().url(),
        SECOND
    );
}

#[test]
fn canvas_url_commit_activates_bare_host_but_does_not_accept_unsafe_source() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    set_inline_capability(&mut state, true);
    state.tool = Tool::Browser;
    assert!(state.begin_browser_creation(Point2D::ZERO, 0));
    state
        .browser_draft_mut()
        .unwrap()
        .insert("file:///tmp/a.html", 1);
    assert!(!state.commit_browser_draft());
    assert!(take_inline_preview_activation(&mut state).is_none());
    let draft = state.browser_draft_mut().unwrap();
    draft.input.select_all();
    draft.insert("example.org/path", 2);
    assert!(state.commit_browser_draft());
    let activation = take_inline_preview_activation(&mut state).unwrap();
    assert_eq!(activation.source.url(), "https://example.org/path");
    assert!(activation.fit);
    let id = state.selection.anchor.clone();
    let point = Point2D::new(100.0, 100.0);
    arm_canvas_body_press(&mut state, &id, point, 90);
    set_canvas_pointer(&mut state, point + Point2D::splat(8.0));
    assert!(!release_canvas_body_press(&mut state, 100));
    assert!(take_inline_preview_activation(&mut state).is_none());
    arm_canvas_body_press(&mut state, &id, point, 190);
    assert!(!release_canvas_body_press(&mut state, 200));
    arm_canvas_body_press(&mut state, &id, point, 990);
    assert!(!release_canvas_body_press(&mut state, 1_000));
    arm_canvas_body_press(&mut state, &id, point, 1_130);
    assert!(release_canvas_body_press(&mut state, 1_140));
    assert!(!take_inline_preview_activation(&mut state).unwrap().fit);
}

#[test]
fn stationary_click_browses_only_the_same_document_and_double_click_presents() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    let id = create(&mut state, FIRST);
    set_inline_capability(&mut state, true);
    browser_ui_mut(&mut state).available = true;
    let point = Point2D::new(20.0, 50.0);
    arm_canvas_body_press(&mut state, &id, point, 990);
    assert!(!release_canvas_body_press(&mut state, 1000));
    assert_eq!(canvas_body_click_deadline(&state), Some(1300));
    settle_canvas_body_click(&mut state, 1299);
    assert!(take_inline_preview_activation(&mut state).is_none());
    settle_canvas_body_click(&mut state, 1300);
    let single = take_inline_preview_activation(&mut state).unwrap();
    assert_eq!(single.source.url(), FIRST);
    assert!(!single.fit);
    assert!(take_presentation_request(&mut state).is_none());
    arm_canvas_body_press(&mut state, &id, point, 1900);
    assert!(!release_canvas_body_press(&mut state, 2000));
    let edge = point + Point2D::new(4.0, 0.0);
    arm_canvas_body_press(&mut state, &id, edge, 2299);
    settle_canvas_body_click(&mut state, 2301);
    assert!(take_inline_preview_activation(&mut state).is_none());
    assert!(release_canvas_body_press(&mut state, 2600));
    assert_eq!(take_presentation_request(&mut state).unwrap().url(), FIRST);
    assert!(canvas_body_click_deadline(&state).is_none());
    assert!(take_inline_preview_activation(&mut state).is_none());
    arm_canvas_body_press(&mut state, &id, point, 2990);
    assert!(!release_canvas_body_press(&mut state, 3000));
    state.set_single_selection(NodeId::new("elsewhere"));
    state.set_single_selection(id);
    settle_canvas_body_click(&mut state, 3500);
    assert!(take_inline_preview_activation(&mut state).is_none());
}

#[test]
fn expired_presses_stay_separate_and_native_can_take_the_single_click_on_release() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    let id = create(&mut state, FIRST);
    set_inline_capability(&mut state, true);
    browser_ui_mut(&mut state).available = true;
    let point = Point2D::new(20.0, 50.0);
    arm_canvas_body_press(&mut state, &id, point, 990);
    assert!(!release_canvas_body_press(&mut state, 1000));
    assert_eq!(hand_off_canvas_body_click(&mut state), Some((point, 1300)));
    let browse = take_inline_preview_activation(&mut state).unwrap();
    assert_eq!(browse.source.url(), FIRST);
    assert!(!browse.fit);
    assert!(canvas_body_click_deadline(&state).is_none());
    // A delayed editor frame may see the next down before its scheduled wake.
    // Even then two releases separated by an expired interval cannot present.
    for (at, point) in [
        (2000, point),
        (2300, point),
        (2601, point),
        (2700, point + Point2D::new(4.1, 0.0)),
    ] {
        arm_canvas_body_press(&mut state, &id, point, at);
        assert!(!release_canvas_body_press(&mut state, at));
        assert!(take_presentation_request(&mut state).is_none());
    }
    settle_canvas_body_click(&mut state, 3000);
    assert_eq!(
        take_inline_preview_activation(&mut state)
            .unwrap()
            .source
            .url(),
        FIRST
    );
}

#[test]
fn inline_intent_uses_one_real_browser_and_keeps_page_order_selection_and_pose() {
    let doc = serde_json::from_str(r#"{ "version":"1.0.0", "pages":[
        {"id":"p1","name":"First","children":[{"type":"rectangle","id":"shape","width":140,"height":140}]},
        {"id":"p2","name":"Second","children":[]}
    ]}"#).unwrap();
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    let id = create(&mut state, FIRST);
    let document = state.doc.clone();
    let selection = state.selection.clone();
    let pose = state.viewport;
    let history = state.history_push_count;
    assert!(!request_inline_preview(&mut state), "unavailable host");
    set_inline_capability(&mut state, true);
    assert!(!request_inline_for_canvas_hit(
        &mut state,
        &NodeId::new("shape")
    ));
    assert!(!request_inline_for_canvas_hit(&mut state, &id));
    assert!(request_inline_preview(&mut state));
    assert_eq!(
        take_inline_preview_request(&mut state),
        BrowserSource::parse(FIRST)
    );
    assert_eq!(take_inline_preview_request(&mut state), None);
    assert_eq!(take_sidebar_request(&mut state), None);
    assert_eq!(take_presentation_request(&mut state), None);
    assert_eq!(state.doc, document);
    assert_eq!(state.selection, selection);
    assert_eq!(state.viewport, pose);
    assert_eq!(state.history_push_count, history);

    assert!(request_inline_preview(&mut state));
    state.set_single_selection(NodeId::new("shape"));
    state.set_single_selection(id.clone());
    assert_eq!(take_inline_preview_request(&mut state), None);
    assert!(request_inline_preview(&mut state));
    state.replace_document(document);
    state.set_single_selection(id);
    assert_eq!(take_inline_preview_request(&mut state), None);
}
