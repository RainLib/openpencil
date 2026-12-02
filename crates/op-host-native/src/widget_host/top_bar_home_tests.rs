//! The workspace Home opens Dashboard; File → Studio keeps its own action.

use super::WidgetHostNative;
use op_editor_core::editor_ui_state::FileAction;
use op_editor_core::TopBarButton;
use op_editor_ui::widgets::file_menu::{FileMenu, FileMenuChoice, ProductMenuAction};
use op_editor_ui::widgets::{TopBar, TOP_BAR_HEIGHT};
use op_editor_ui::{Point2D, Rect};

const VIEWPORT_W: f32 = 1400.0;
const VIEWPORT_H: f32 = 900.0;

fn top_bar_rect() -> Rect {
    Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(VIEWPORT_W, TOP_BAR_HEIGHT),
    }
}

#[test]
fn pressing_workspace_home_opens_dashboard_without_leaving_editor() {
    let mut host = WidgetHostNative::new();
    // Stay on the canvas so the Home surface does not swallow the press.
    host.editor_state.editor_ui.home.hide();

    let bar = TopBar::for_editor_ui(&host.editor_state.editor_ui);
    let home = bar.home_button_rect(top_bar_rect());
    let point = Point2D::new(
        home.origin.x + home.size.x / 2.0,
        home.origin.y + home.size.y / 2.0,
    );

    assert!(host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H));
    assert!(host.editor_state.editor_ui.home.dashboard.interactive());
    assert!(host.editor_state.editor_ui.pending_file_action.is_none());
}

#[cfg(feature = "gl-host")]
#[test]
fn dashboard_tree_replaces_the_live_layers_and_restores_them_when_closed() {
    use accesskit::{Role, TreeUpdate};
    use std::collections::{HashMap, HashSet};

    fn assert_rooted(update: &TreeUpdate) {
        let nodes: HashMap<_, _> = update.nodes.iter().map(|(id, node)| (*id, node)).collect();
        assert_eq!(nodes.len(), update.nodes.len());
        let mut seen = HashSet::new();
        let mut remaining = vec![update.tree.as_ref().unwrap().root];
        while let Some(id) = remaining.pop() {
            assert!(seen.insert(id), "{id:?} has more than one parent");
            remaining.extend_from_slice(nodes[&id].children());
        }
        assert!(seen.contains(&update.focus));
        assert_eq!(
            seen.len(),
            update.nodes.len(),
            "detached accessibility nodes"
        );
    }

    let mut host = WidgetHostNative::new();
    let fixture = jian_ops_schema::load_str(include_str!(
        "../../../../docs/testing/fixtures/editor-ux-pair.op"
    ))
    .unwrap()
    .value;
    host.editor_state = op_editor_core::EditorState::from_document(fixture);
    let ui = &mut host.editor_state.editor_ui;
    ui.home.hide();
    ui.sidebar_open = true;
    ui.reduced_motion = true;
    host.mark_dirty();

    let before = host.accessibility_tree_update(VIEWPORT_W, VIEWPORT_H);
    assert!(before
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::TreeItem));
    assert_rooted(&before);

    let home = TopBar::for_editor(&host.editor_state).home_button_rect(top_bar_rect());
    let at = home.origin + home.size / 2.0;
    assert!(host.apply_press(at.x, at.y, VIEWPORT_W, VIEWPORT_H));
    let modal = host.accessibility_tree_update(VIEWPORT_W, VIEWPORT_H);
    assert!(modal
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Dialog && node.label() == Some("Dashboard")));
    assert_rooted(&modal);
    assert!(!modal
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::TreeItem));

    assert!(host.apply_a11y_action(
        op_editor_ui::accessibility_regions::DASHBOARD_TRIGGER_ID,
        false
    ));
    let after = host.accessibility_tree_update(VIEWPORT_W, VIEWPORT_H);
    assert_rooted(&after);
    assert!(after
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::TreeItem));
    assert!(!after
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Dialog));
}

#[test]
fn workspace_new_file_pointer_and_focus_paths_use_the_existing_host_action() {
    use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
    use op_editor_ui::workspace_accessibility::TOP_BAR_NEW_FILE_ID;

    let mut host = WidgetHostNative::new();
    host.editor_state.editor_ui.home.hide();
    let bar = TopBar::for_editor(host.editor_state());
    let button = bar
        .button_rect(top_bar_rect(), TopBarButton::NewFile)
        .unwrap();
    let p = button.origin + button.size * 0.5;
    assert!(host.apply_press(p.x, p.y, VIEWPORT_W, VIEWPORT_H));
    assert_eq!(
        host.editor_state.editor_ui.pending_file_action.take(),
        Some(FileAction::New)
    );

    assert!(host.apply_a11y_action(TOP_BAR_NEW_FILE_ID, true));
    assert_eq!(
        host.editor_state
            .editor_ui
            .editor_chrome_motion
            .keyboard_focus,
        Some(ChromeControl::TopBar(TopBarButton::NewFile)),
    );
    assert!(host.editor_state.editor_ui.pending_file_action.is_none());
    assert!(host.apply_a11y_action(TOP_BAR_NEW_FILE_ID, false));
    assert_eq!(
        host.editor_state.editor_ui.pending_file_action.take(),
        Some(FileAction::New)
    );
}

#[test]
fn workspace_browser_globe_toggles_without_selecting_or_presenting_a_layer() {
    use op_editor_core::browser_layer::{self, BrowserSidebarRequest};
    let mut host = WidgetHostNative::new();
    host.editor_state.editor_ui.home.hide();
    assert!(host.editor_state.selection.is_empty());
    browser_layer::set_sidebar_capability(&mut host.editor_state, true, false);

    let before = host.editor_state.document_revision();
    let bar = TopBar::for_editor(host.editor_state());
    let button = bar
        .button_rect(top_bar_rect(), TopBarButton::BrowserSidebar)
        .unwrap();
    let p = button.origin + button.size * 0.5;
    assert!(host.apply_press(p.x, p.y, VIEWPORT_W, VIEWPORT_H));
    assert_eq!(
        browser_layer::take_sidebar_request(&mut host.editor_state),
        Some(BrowserSidebarRequest::Toggle)
    );
    assert_eq!(
        browser_layer::take_presentation_request(&mut host.editor_state),
        None
    );
    assert_eq!(host.editor_state.document_revision(), before);
}

#[test]
fn file_menu_studio_still_queues_file_action_home() {
    let mut host = WidgetHostNative::new();
    host.editor_state.editor_ui.home.hide();
    let ui = &host.editor_state.editor_ui;
    let anchor = TopBar::for_editor_ui(ui).file_menu_rect_for(top_bar_rect());
    let button = anchor.origin + anchor.size * 0.5;
    assert!(host.apply_press(button.x, button.y, VIEWPORT_W, VIEWPORT_H));
    for choice in [
        FileMenuChoice::Product(ProductMenuAction::Files),
        FileMenuChoice::Home,
    ] {
        let ui = &host.editor_state.editor_ui;
        assert!(ui.file_menu_open);
        let menu = FileMenu::from_editor_ui(ui, 0);
        let panel = menu.rect_in(anchor, VIEWPORT_W, VIEWPORT_H);
        let entry = (0..)
            .map_while(|i| menu.choice_for_row(i).map(|item| (i, item)))
            .find(|(_, item)| *item == choice)
            .and_then(|(i, _)| menu.visible_row_rect(panel, i))
            .expect("visible menu choice");
        let center = entry.origin + entry.size * 0.5;
        assert_eq!(menu.hit_test(panel, center), Some(choice));
        assert!(host.apply_press(center.x, center.y, VIEWPORT_W, VIEWPORT_H));
        host.apply_release_with_viewport(VIEWPORT_W, VIEWPORT_H);
    }
    assert!(!host.editor_state.editor_ui.home.dashboard.interactive());
    assert_eq!(
        host.editor_state.editor_ui.pending_file_action,
        Some(FileAction::Home)
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "top_bar_document_tab_tests.rs"]
mod document_tabs;
