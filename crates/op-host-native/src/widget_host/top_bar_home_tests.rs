//! The workspace Home opens Dashboard; File → Studio keeps its own action.

use super::WidgetHostNative;
use op_editor_core::editor_ui_state::FileAction;
use op_editor_core::TopBarButton;
use op_editor_ui::widgets::file_menu::{FileMenu, FileMenuChoice};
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
fn workspace_browser_button_uses_the_same_one_shot_request_as_the_palette() {
    use op_editor_core::{browser_layer, EditorState, NodeId};

    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0.0","children":[{"type":"rectangle","id":"slot","width":280,"height":180}]}"#,
    )
    .unwrap()
    .value;
    let mut host = WidgetHostNative::new();
    host.editor_state = EditorState::from_document(doc);
    host.editor_state.editor_ui.home.hide();
    host.editor_state.set_single_selection(NodeId::new("slot"));
    let source = browser_layer::BrowserSource::parse("https://example.com/").unwrap();
    assert!(host.editor_state.configure_selected_browser(Some(&source)));
    host.editor_state
        .editor_ui
        .editor_navigation
        .browser_presentation
        .available = true;

    let before = host.editor_state.document_revision();
    let bar = TopBar::for_editor(host.editor_state());
    let button = bar
        .button_rect(top_bar_rect(), TopBarButton::PresentBrowser)
        .unwrap();
    let p = button.origin + button.size * 0.5;
    assert!(host.apply_press(p.x, p.y, VIEWPORT_W, VIEWPORT_H));
    assert_eq!(
        browser_layer::take_presentation_request(&mut host.editor_state),
        Some(source)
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
    let ui = &host.editor_state.editor_ui;
    assert!(ui.file_menu_open);
    let menu = FileMenu::from_editor_ui(ui, 0);
    let panel = menu.rect_at(anchor);
    let studio = panel.origin + Point2D::new(20.0, 18.0);
    assert_eq!(menu.hit_test(panel, studio), Some(FileMenuChoice::Home));
    assert!(host.apply_press(studio.x, studio.y, VIEWPORT_W, VIEWPORT_H));
    assert!(!host.editor_state.editor_ui.home.dashboard.interactive());
    assert_eq!(
        host.editor_state.editor_ui.pending_file_action,
        Some(FileAction::Home)
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "top_bar_document_tab_tests.rs"]
mod document_tabs;
