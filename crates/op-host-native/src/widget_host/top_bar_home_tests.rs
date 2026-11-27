//! The toolbar grid opens Dashboard; File → Studio keeps its original action.

use super::WidgetHostNative;
use op_editor_core::editor_ui_state::FileAction;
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
fn pressing_toolbar_grid_opens_dashboard_without_leaving_editor() {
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
