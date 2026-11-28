use super::document_clipboard::{member, open};
use super::*;
use op_editor_core::{NodeId, Viewport};
use op_editor_ui::Rect as SceneRect;

const FLEX: &str = include_str!("../../../../docs/testing/r125-shell-focus/flex-source.op");
const ADD: u64 = 71_257;

fn scratch(page: usize) -> WidgetHostNative {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(FLEX).unwrap().value);
    assert!(state.set_active_page(page));
    state.viewport = Viewport {
        zoom: 1.0,
        pan_x: 720.0,
        pan_y: 370.0,
    };
    let mut host = WidgetHostNative::new();
    assert!(host.install_imported_state(state));
    let state = host.editor_state_mut();
    state.editor_ui.home.hide();
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    host
}

#[test]
fn add_flex_dispatches_real_layer_hit_and_builds_the_hugging_scene() {
    let size = (1298.0, 1029.0);
    let mut host = scratch(0);
    let mut now = 50_000;
    let before = host.editor_state().doc.clone();
    frame(&mut host, size, now, "flex-before");
    let source = open(&mut host, size, "Rectangle", &mut now);
    let menu = tree(&mut host, size);
    let (id, add) = item(&menu, Role::MenuItem, |name| name == "Add flex layout");
    assert_eq!(id, ADD);
    assert!(!member(&menu, id).is_disabled());
    assert_eq!(member(&menu, id).keyboard_shortcut(), Some("Shift+A"));
    let (_, frame_selection) = item(&menu, Role::MenuItem, |name| name == "Frame selection");
    assert_eq!(frame_selection.y1, add.y0);
    click(&mut host, size, add);
    frame(&mut host, size, now + 151, "flex-wrapper");

    let wrapper = host.editor_state().selection.anchor.clone();
    let (frame_row, _) = item(&tree(&mut host, size), Role::TreeItem, |name| {
        name == "Frame 1"
    });
    assert_eq!(tree(&mut host, size).focus.0, frame_row);
    assert_ne!(source, frame_row);
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(host.editor_state());
    let page = scene.active_page().expect("fixture active page");
    assert_eq!(
        page.find(wrapper.as_str()).unwrap().bounds,
        SceneRect::xywh(55.0, -92.0, 94.0, 67.0)
    );
    assert_eq!(
        page.find("sample-rectangle").unwrap().bounds,
        SceneRect::xywh(65.0, -82.0, 74.0, 47.0)
    );

    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, before);
    assert_eq!(
        host.editor_state().selection.anchor,
        NodeId::new("sample-rectangle")
    );
    assert!(!host.editor_state().history.can_undo());
    assert!(host.apply_redo());
    assert_eq!(host.editor_state().selection.anchor, wrapper);
}

#[test]
fn shift_a_converts_the_existing_frame_and_respects_input_and_modal_priority() {
    let size = (1298.0, 1029.0);
    let mut host = scratch(1);
    let before = host.editor_state().doc.clone();
    frame(&mut host, size, 55_000, "flex-existing-before");
    let (row, bounds) = item(&tree(&mut host, size), Role::TreeItem, |name| {
        name == "Replace Frame"
    });
    click(&mut host, size, bounds);
    assert!(host.apply_a11y_action(row, true));
    let shortcut = |host: &mut WidgetHostNative| {
        host.apply_editor_navigation_key("A", "KeyA", Some("A"), (false, true, false), false)
    };
    host.editor_state_mut().editor_ui.agent_settings_open = true;
    assert_eq!(shortcut(&mut host), Some(true));
    assert_eq!(host.editor_state().doc, before);
    host.editor_state_mut().editor_ui.agent_settings_open = false;
    host.editor_state_mut().chat.focused = true;
    assert_eq!(shortcut(&mut host), None);
    assert_eq!(host.editor_state().doc, before);
    host.editor_state_mut().chat.focused = false;

    assert_eq!(shortcut(&mut host), Some(true));
    assert_eq!(
        host.editor_state().selection.anchor,
        NodeId::new("sample-frame")
    );
    frame(&mut host, size, 55_151, "flex-existing-after");
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(host.editor_state());
    let page = scene.active_page().expect("fixture active page");
    let resolved = page.find("sample-frame").unwrap();
    assert_eq!(
        resolved.bounds,
        SceneRect::xywh(-219.0, -56.0, 249.0, 265.0)
    );
    assert!(resolved.clip_content);
    assert_eq!(
        page.find("source").unwrap().bounds,
        SceneRect::xywh(-201.0, -25.0, 41.0, 33.0)
    );
    assert_eq!(
        page.find("target").unwrap().bounds,
        SceneRect::xywh(-201.0, 41.0, 54.0, 53.0)
    );
    assert_eq!(
        page.find("neighbor").unwrap().bounds,
        SceneRect::xywh(-201.0, 127.0, 35.0, 34.0)
    );

    assert_eq!(shortcut(&mut host), Some(true));
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, before);
    assert!(!host.editor_state().history.can_undo());
}
