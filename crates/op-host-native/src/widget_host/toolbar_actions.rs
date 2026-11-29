//! Toolbar action dispatch for native press/click paths — panel toggles
//! delegate to the shared `EditorUiState` transitions.

use super::WidgetHostNative;
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;

impl WidgetHostNative {
    pub(in crate::widget_host) fn dispatch_toolbar_action(
        &mut self,
        action: op_editor_ui::widgets::ToolbarAction,
    ) -> bool {
        use op_editor_ui::widgets::ToolbarAction;
        match action {
            ToolbarAction::ToggleSidebar => {
                op_editor_ui::widgets::host_canvas_geometry::toggle_editor_sidebar(
                    &mut self.editor_state,
                );
                self.mark_dirty();
                true
            }
            ToolbarAction::FindLayers => {
                self.toggle_editor_navigation(
                    op_editor_core::toolbar_state::EditorNavigationView::Layers,
                );
                true
            }
            ToolbarAction::CommandPalette => {
                self.toggle_editor_navigation(
                    op_editor_core::toolbar_state::EditorNavigationView::Commands,
                );
                true
            }
            ToolbarAction::Undo => self.apply_undo(),
            ToolbarAction::Redo => self.apply_redo(),
            ToolbarAction::ToggleVariablesPanel => {
                self.editor_state.editor_ui.toggle_variables_panel();
                self.mark_dirty();
                true
            }
            ToolbarAction::ToggleDesignPanel => {
                self.editor_state.editor_ui.toggle_design_md_panel();
                self.mark_dirty();
                true
            }
            ToolbarAction::ToggleComments => {
                if !self.editor_state.document_comments_available() {
                    return false;
                }
                op_editor_core::comment_ui::toggle_comment_mode(&mut self.editor_state);
                self.mark_dirty();
                true
            }
        }
    }
}
