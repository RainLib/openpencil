//! End-to-end comment flow through the native host's real input ladders.

use super::WidgetHostNative;
use op_editor_core::comment_ui::CommentPopover;
use op_editor_core::comments::CommentStatus;
use op_editor_core::EditorState;
use op_editor_ui::widgets::comment_pins::doc_to_screen;
use op_editor_ui::Point2D;

const VW: f32 = 1440.0;
const VH: f32 = 900.0;
const DOC: &str = r#"{"version":"1.0.0","children":[
  {"type":"rectangle","id":"n1","name":"One","x":10,"y":20,"width":100,"height":50}
]}"#;

fn host() -> WidgetHostNative {
    let document = jian_ops_schema::load_str(DOC).expect("fixture").value;
    let mut host = WidgetHostNative::new();
    *host.editor_state_mut() = EditorState::from_document(document);
    host.editor_state_mut().editor_ui.home.visible = false;
    let view = op_editor_ui::widgets::host_canvas_geometry::usable_canvas_rect(
        host.editor_state(),
        VW,
        VH,
    );
    host.editor_state_mut()
        .viewport
        .pan(view.origin.x, view.origin.y);
    host
}

fn assert_empty_review_pixels(host: &mut WidgetHostNative, (w, h): (f32, f32)) {
    const DPR: f32 = 2.0;
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((w * DPR) as i32, (h * DPR) as i32)).unwrap();
    let mut backend = crate::backend::NativeBackend::with_dpi(DPR);
    {
        let canvas = surface.canvas();
        canvas.scale((DPR, DPR));
        let mut frame = crate::backend::NativeFrameBackend::new(&mut backend, canvas);
        host.paint(&mut frame, w, h);
    }
    let view = surface.peek_pixels().unwrap();
    let ink = skia_safe::Color::from_rgb(45, 45, 48);
    let mut bounds = [i32::MAX, i32::MAX, 0, 0];
    let mut exact = 0;
    for y in 312..418 {
        for x in 2222..2306 {
            if view.get_color((x, y)) == ink {
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].min(y);
                bounds[2] = bounds[2].max(x + 1);
                bounds[3] = bounds[3].max(y + 1);
                exact += 1;
            }
        }
    }
    assert!(exact > 2400, "full empty-state circle, got {exact} pixels");
    // The solid-color raster may lose one antialiased device pixel at an
    // edge, but the center and the authored radius must not move.
    assert_eq!([bounds[0] + bounds[2], bounds[1] + bounds[3]], [4528, 746]);
    assert!(bounds
        .into_iter()
        .zip([2228, 337, 2300, 409])
        .all(|(actual, reference)| (actual - reference).abs() <= 1));
    if let Some(output) = std::env::var_os("OPENPENCIL_EMPTY_REVIEW_NATIVE_PNG") {
        let png = surface
            .image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(output, png.as_bytes()).unwrap();
    }
}

#[test]
fn comment_mode_press_type_enter_posts_a_thread_on_the_node() {
    let mut host = host();
    assert!(host.apply_toggle_comment_mode());
    let _ = host.layout_scene();
    let at = doc_to_screen(host.editor_state_mut(), Point2D::new(60.0, 45.0));
    assert!(host.apply_press(at.x, at.y, VW, VH));
    assert!(
        host.input_active_pub(),
        "the popover input owns the keyboard"
    );
    for c in "Rounder".chars() {
        assert!(host.apply_text(c));
    }
    // Backspace edits the draft, never the selected node.
    assert!(host.apply_backspace());
    assert!(host.apply_send());

    let state = host.editor_state_mut();
    let thread = state.comments()[0].clone();
    assert_eq!(thread.anchor.node_id.as_deref(), Some("n1"));
    assert_eq!(thread.messages[0].text, "Rounde");
    assert_eq!(thread.status, CommentStatus::Pending);
    assert_eq!(
        state.editor_ui.comments.open,
        Some(CommentPopover::Thread { id: thread.id })
    );
    assert_eq!(state.doc.children.len(), 1);

    assert!(host.apply_escape(), "closes the popover");
    assert!(host.editor_state_mut().editor_ui.comments.mode);
    assert!(host.apply_escape(), "leaves comment mode");
    assert!(!host.editor_state_mut().editor_ui.comments.mode);
}

#[test]
fn picking_a_tool_leaves_comment_mode() {
    let mut host = host();
    host.apply_toggle_comment_mode();
    host.apply_set_tool(op_editor_core::Tool::Rect);
    assert!(!host.editor_state_mut().editor_ui.comments.mode);
}

#[test]
fn comment_dock_replaces_the_inspector_and_owns_native_input() {
    use op_editor_core::comment_ui::CommentListFilter;
    use op_editor_ui::accessibility_regions::PROPERTY_PANEL_WIDGET_ID;

    let mut host = host();
    host.editor_state_mut().editor_ui.locale = op_editor_core::Locale::EnUs;
    assert!(host
        .editor_state_mut()
        .apply(op_editor_core::EditorCommand::SetSelection {
            node_id: op_editor_core::NodeId::new("n1"),
        }));
    host.mark_editor_state_dirty();
    let selection = host.editor_state().selection.anchor.clone();
    assert_eq!(selection.as_str(), "n1");
    let inspector = |tree: &accesskit::TreeUpdate| {
        tree.nodes
            .iter()
            .any(|(id, _)| id.0 == PROPERTY_PANEL_WIDGET_ID)
    };
    assert!(inspector(&host.accessibility_tree_update(VW, VH)));
    assert!(host.apply_toggle_comment_mode());
    let tree = host.accessibility_tree_update(VW, VH);
    assert!(!inspector(&tree));
    let dock = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Comments"))
        .and_then(|(_, node)| node.bounds())
        .unwrap();
    assert_eq!(
        [dock.x0, dock.y0, dock.x1, dock.y1],
        [1152.0, 56.0, 1432.0, 892.0]
    );
    let (_, tab) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Resolved"))
        .unwrap();
    let tab = tab.bounds().unwrap();
    assert!(host.apply_press((tab.x0 + 30.0) as f32, (tab.y0 + 10.0) as f32, VW, VH));
    assert_eq!(
        host.editor_state().editor_ui.comments.list_filter,
        CommentListFilter::Resolved
    );
    let camera = host.editor_state().viewport;
    assert!(host.apply_press(1260.0, 410.0, VW, VH));
    assert!(host.apply_wheel(1260.0, 410.0, -200.0, VW, VH));
    assert_eq!(host.editor_state().viewport, camera);
    assert!(!host.editor_state().editor_ui.comments.owns_keyboard());
    assert!(host.editor_state().comments().is_empty());
    let (open, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Open"))
        .unwrap();
    assert!(host.apply_a11y_action(open.0, false));
    assert_eq!(
        host.editor_state().editor_ui.comments.list_filter,
        CommentListFilter::Open
    );
    assert!(host.apply_escape());
    assert!(!host.editor_state().editor_ui.comments.mode);
    assert_eq!(host.editor_state().selection.anchor, selection);
    assert!(inspector(&host.accessibility_tree_update(VW, VH)));
}

#[test]
fn bundled_comment_rail_pins_and_threads_share_the_editor_with_real_chat() {
    use op_editor_core::{comment_ui, BundledLibraryId, PinnedChatControl, Tool};
    use op_editor_ui::widgets::comment_pins::comment_pins;
    use op_editor_ui::widgets::host_canvas_geometry::toolbar_rect_for;
    use op_editor_ui::widgets::{AIChatHit, AIChatPlaceholder, Toolbar, ToolbarAction, ToolbarHit};

    const W: f32 = 1280.0;
    const H: f32 = 1130.0;
    let mut host = host();
    let mut state = host.editor_state().clone().into_bundled_library();
    state
        .install_bundled_comments(BundledLibraryId::Starter, Vec::new())
        .unwrap();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.editor_ui.theme_mode = op_editor_core::ThemeMode::Dark;
    state.editor_ui.sidebar_open = true;
    state.editor_ui.reduced_motion = true;
    state.editor_ui.enter_chat_tab();
    state.viewport.zoom = 0.4;
    state.viewport.pan_x = 500.0;
    state.viewport.pan_y = 150.0;
    state.chat.set_input_text("Left Chat draft");
    assert!(host.exchange_document_tab_state(Box::new(state)).is_ok());
    let doc = host.editor_state().doc.clone();
    let revision = host.editor_state().document_revision();
    let chat = host.ai_chat_rect(W, H).expect("real left Chat");
    host.apply_set_tool(Tool::Hand);

    let rail = toolbar_rect_for(host.editor_state(), W, H);
    assert_eq!(rail.size, Point2D::new(36.0, 208.0));
    let toggle = rail.origin + Point2D::new(18.0, 82.0);
    assert_eq!(
        Toolbar::for_editor(host.editor_state()).hit_test(rail, toggle),
        Some(ToolbarHit::Action(ToolbarAction::ToggleComments))
    );
    assert!(host.apply_press(toggle.x, toggle.y, W, H));
    assert!(host.editor_state().editor_ui.comments.mode);
    assert_eq!(host.editor_state().tool, Tool::Hand);
    assert_eq!(host.ai_chat_rect(W, H), Some(chat));
    let tree = host.accessibility_tree_update(W, H);
    assert!(tree
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some("Local comments")));
    assert!(tree
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some("Only in this app profile")));
    assert_empty_review_pixels(&mut host, (W, H));

    let chat_sessions = chat.origin + Point2D::new(22.0, 21.5);
    assert_eq!(
        AIChatPlaceholder::from_editor(host.editor_state()).hit_test(chat, chat_sessions),
        Some(AIChatHit::PinnedHeader(PinnedChatControl::Sessions))
    );
    assert!(host.apply_press(chat_sessions.x, chat_sessions.y, W, H));
    assert!(host.editor_state().editor_ui.pinned_chat_header.menu_open);
    assert!(host.apply_press(chat_sessions.x, chat_sessions.y, W, H));
    assert!(!host.editor_state().editor_ui.pinned_chat_header.menu_open);
    assert!(host.editor_state().editor_ui.comments.mode);

    let at = doc_to_screen(host.editor_state(), Point2D::new(60.0, 45.0));
    assert!(host.apply_press(at.x, at.y, W, H));
    assert!(host.editor_state().comment_input_owns_keyboard());
    for c in "Review this".chars() {
        assert!(host.apply_text(c));
    }
    assert!(host.apply_send());
    assert_eq!(
        host.editor_state().review_comments()[0]
            .anchor
            .node_id
            .as_deref(),
        Some("n1")
    );
    assert_eq!(host.editor_state().chat.input.text(), "Left Chat draft");
    assert!(host.editor_state().chat.pending_send.is_none());
    let thread = host.editor_state().review_comments()[0].id.clone();
    assert!(host.apply_escape());
    let pin = {
        let (state, scene) = host.editor_state_mut_and_layout_scene();
        comment_pins(state, scene, W, H)[0].rect
    };
    let point = pin.origin + Point2D::new(8.0, pin.size.y - 5.0);
    assert!(host.apply_press(point.x, point.y, W, H));
    assert_eq!(
        host.editor_state().editor_ui.comments.open,
        Some(CommentPopover::Thread { id: thread.clone() })
    );
    comment_ui::comment_insert_str(host.editor_state_mut(), "Reply from Comments", 2);

    let input = AIChatPlaceholder::from_editor(host.editor_state()).input_text_rect(chat);
    let target = input.origin + input.size * 0.5;
    assert!(host.apply_press(target.x, target.y, W, H));
    assert!(host.editor_state().chat.focused);
    assert!(!host.editor_state().comment_input_owns_keyboard());
    assert!(host.apply_text('!'));
    assert!(host.editor_state().chat.input.text().contains('!'));
    assert_eq!(
        host.editor_state().editor_ui.comments.input.text(),
        "Reply from Comments"
    );
    assert!(!host.apply_send(), "Chat still needs a real eligible model");
    assert!(host.editor_state().chat.pending_send.is_none());

    assert!(host.apply_press(point.x, point.y, W, H));
    assert!(host.editor_state().comment_input_owns_keyboard());
    assert!(host.apply_send());
    let state = host.editor_state_mut();
    assert_eq!(
        state.review_comment(&thread).unwrap().messages[1].text,
        "Reply from Comments"
    );
    assert_eq!(
        comment_ui::set_open_comment_status(state, CommentStatus::Addressed, 3),
        Ok(true)
    );
    assert!(host.apply_escape());
    let tree = host.accessibility_tree_update(W, H);
    let (resolved, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Resolved"))
        .unwrap();
    assert!(host.apply_a11y_action(resolved.0, false));
    let tree = host.accessibility_tree_update(W, H);
    let (row, row_entry) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Review this"))
        .unwrap();
    assert_eq!(row_entry.bounds().unwrap().y0, 167.0);
    assert!(host.apply_a11y_action(row.0, false));
    let state = host.editor_state();
    assert_eq!(
        state.editor_ui.comments.open,
        Some(CommentPopover::Thread { id: thread })
    );
    assert!(state.comments().is_empty());
    assert!(state.read_only_canvas());
    assert_eq!(state.tool, Tool::Hand);
    assert_eq!(state.doc, doc);
    assert_eq!(state.document_revision(), revision);
}
