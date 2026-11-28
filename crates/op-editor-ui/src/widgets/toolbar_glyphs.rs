//! Rail-local optical sizes and glyphs. Do not change the named icon
//! catalog used by documents, the mobile dock, or other editor panels.

use super::{icon_for_shape, ToolbarAction, ToolbarHit};
use crate::widgets::icons::{draw_icon, Icon};
use crate::{Color, Point2D, Rect, RenderBackend};
use op_editor_core::Tool as CanvasTool;

pub(super) fn paint(backend: &mut dyn RenderBackend, hit: ToolbarHit, rect: Rect, ink: Color) {
    use ToolbarAction::*;
    use ToolbarHit::*;

    let nominal: f32 = if matches!(hit, ToggleShapePicker | ToggleMoveTools) {
        12.0
    } else {
        16.0
    };
    let size = nominal.min(rect.size.min_element());
    if size <= 0.0 {
        return;
    }
    let at = rect.origin + (rect.size - Point2D::splat(size)) * 0.5;
    let stroke = size / nominal;
    let path = match hit {
        Tool(CanvasTool::Rect) => {
            // The empty rectangle tool uses square corners, unlike the
            // rounded document/library icon of the same name.
            let inset = size / 8.0;
            backend.stroke_rect(
                Rect::xywh(
                    at.x + inset,
                    at.y + inset,
                    size - 2.0 * inset,
                    size - 2.0 * inset,
                ),
                ink,
                stroke,
            );
            return;
        }
        Tool(CanvasTool::Frame) => "M6 4v16 M18 4v16 M4 6h16 M4 18h16",
        Tool(CanvasTool::Text) => "M4 7V4H20V7 M12 4V20 M10 20H14",
        Tool(CanvasTool::Scale) => "M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7 M14 15H9v-5 M16 3h5v5 M21 3 9 15",
        Action(ToggleVariablesPanel) => {
            "M12 1.5 22.5 12 12 22.5 1.5 12Z M6.75 6.75 17.25 17.25 M17.25 6.75 6.75 17.25"
        }
        _ => {
            let icon = match hit {
                Tool(CanvasTool::Select) => Icon::Cursor,
                Tool(CanvasTool::Hand) => Icon::Hand,
                Tool(tool) => icon_for_shape(tool),
                ToggleShapePicker | ToggleMoveTools => Icon::ChevronDown,
                // This slot remains a real comment tool, not a sticky note.
                Action(ToggleComments) => Icon::MessageSquare,
                Action(ToggleSidebar) => Icon::PanelLeft,
                Action(FindLayers) => Icon::Search,
                Action(CommandPalette) => Icon::MoreHorizontal,
                _ => return,
            };
            draw_icon(backend, icon, at, size, ink, stroke);
            return;
        }
    };
    backend.stroke_svg_path(path, at, size, ink, stroke);
}
