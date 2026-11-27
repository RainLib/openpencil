//! Read-only hit-test seam for collaboration-aware undo/redo dispatch.
//!
//! `WidgetHostNative` intentionally does not own a collaboration runtime.
//! Mobile embedders ask this seam before the ordinary press ladder so active
//! sessions can route history to the runtime without teaching widgets about
//! transport actors.

use op_editor_ui::widgets::{editor_navigation, MobileAppBar, MobileAppBarHit, ToolbarAction};
use op_editor_ui::Point2D;

use super::WidgetHostNative;

/// Collaboration-aware history action hit by mobile/embedded chrome.
///
/// The concrete collaboration runtime stays outside this crate. Embedders use
/// this result to route undo/redo to selective collaboration history before
/// allowing the ordinary host press ladder to invoke standalone history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollabHistoryAction {
    Undo,
    Redo,
}

impl WidgetHostNative {
    /// Resolve an undo/redo button at `point`, using the exact app-bar/toolbar
    /// geometry and hit-test routines used by the press ladder.
    pub fn collab_history_action_at(
        &self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Option<CollabHistoryAction> {
        if self.preview_slideshow_active() {
            return None;
        }
        // The Home and works-reader takeovers replace the canvas chrome on
        // screen; the ghost app-bar rect must not claim taps aimed at their
        // top bars (the reader's 普通 / 专业 switch sits right there).
        if self.editor_state.editor_ui.home.visible || self.works_reader_visible() {
            return None;
        }
        let point = Point2D::new(x, y);
        if self.editor_state.editor_ui.touch_chrome() {
            let bar = MobileAppBar::for_editor(&self.editor_state);
            let rect = op_editor_ui::widgets::host_canvas_geometry::touch_app_bar_rect(
                &self.editor_state,
                viewport_width,
            );
            return match bar.hit_test(rect, point) {
                Some(MobileAppBarHit::Undo) => Some(CollabHistoryAction::Undo),
                Some(MobileAppBarHit::Redo) => Some(CollabHistoryAction::Redo),
                _ => None,
            };
        }

        match editor_navigation::action_at(
            &self.editor_state,
            point,
            viewport_width,
            viewport_height,
            self.now_ms,
        ) {
            Some(editor_navigation::Action::Toolbar(ToolbarAction::Undo)) => {
                Some(CollabHistoryAction::Undo)
            }
            Some(editor_navigation::Action::Toolbar(ToolbarAction::Redo)) => {
                Some(CollabHistoryAction::Redo)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find_action(
        host: &WidgetHostNative,
        viewport_width: f32,
        viewport_height: f32,
        expected: CollabHistoryAction,
    ) -> Option<(f32, f32)> {
        for y in 0..viewport_height as usize {
            for x in 0..viewport_width as usize {
                if host.collab_history_action_at(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    viewport_width,
                    viewport_height,
                ) == Some(expected)
                {
                    return Some((x as f32 + 0.5, y as f32 + 0.5));
                }
            }
        }
        None
    }

    #[test]
    fn compact_app_bar_exposes_both_history_actions() {
        let mut host = WidgetHostNative::new();
        let ui = &mut host.editor_state_mut().editor_ui;
        ui.touch = true;
        ui.size_class = op_editor_core::size_class::EditorSizeClass::Compact;
        assert!(find_action(&host, 390.0, 844.0, CollabHistoryAction::Undo).is_some());
        assert!(find_action(&host, 390.0, 844.0, CollabHistoryAction::Redo).is_some());
    }

    #[test]
    fn desktop_palette_does_not_route_disabled_history() {
        let mut host = WidgetHostNative::new();
        host.editor_state_mut().editor_ui.home.hide();
        editor_navigation::toggle(
            host.editor_state_mut(),
            op_editor_core::toolbar_state::EditorNavigationView::Commands,
            0,
        );
        assert_eq!(
            host.collab_history_action_at(400.0, 271.0, 1200.0, 800.0),
            None
        );
    }
}
