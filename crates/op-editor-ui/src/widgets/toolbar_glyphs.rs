//! Rail-local optical sizes and glyphs. Do not change the named icon
//! catalog used by documents, the mobile dock, or other editor panels.

use super::{icon_for_shape, ToolbarAction, ToolbarHit};
use crate::widgets::icons::{draw_icon, Icon};
use crate::{Color, Point2D, Rect, RenderBackend};
use op_editor_core::Tool as CanvasTool;

// Compact thumb and finger contours observed in the 16px light rail.
const LIGHT_HAND: &str = concat!(
    "M6.45 12.3C6.15 10.1 5.55 7.5 5.55 5.5C5.55 4.2 6.15 3.45 7.13 3.53",
    "C8.03 3.6 8.4 4.43 8.55 5.63L9.75 11.25H10.43V3.53",
    "C10.35 2.3 10.88 1.5 12 1.5C13 1.5 13.5 2.3 13.5 3.53V11.25L14.78 5.33",
    "C15 4.05 15.45 3.54 16.43 3.63C17.46 3.69 17.99 4.58 17.85 5.7L17.25 12.75",
    "L18.68 9.15C19.43 7.8 20.15 7.62 20.93 8.58C21.66 9.56 21.63 10.43 21 11.78",
    "C20.73 13.05 20.21 14.96 19.7 16.35C18.77 19.65 16.8 22.5 11.85 22.5",
    "C8.33 22.5 6.45 21.45 5.15 19.5C3.65 17.73 2.63 15.75 1.98 13.77",
    "C1.4 12.3 2.3 11.28 3.38 11.48C4.56 11.48 5.1 12.75 7 15.68",
);

pub(super) fn paint(
    backend: &mut dyn RenderBackend,
    hit: ToolbarHit,
    rect: Rect,
    ink: Color,
    light: bool,
) {
    use ToolbarAction::*;
    use ToolbarHit::*;

    let disclosure = matches!(hit, ToggleShapePicker | ToggleMoveTools);
    let nominal: f32 = if disclosure { 12.0 } else { 16.0 };
    let size = nominal.min(rect.size.min_element());
    if size <= 0.0 {
        return;
    }
    let at = rect.origin + (rect.size - Point2D::splat(size)) * 0.5;
    let stroke = size / nominal * if light && disclosure { 0.75 } else { 1.0 };
    let path = match hit {
        Tool(CanvasTool::Select) if light => "M3.75 3.75 21.75 9.75 12.75 12.75 9.75 21.75Z",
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
        Tool(CanvasTool::Frame) if light => {
            // Independent rectangles keep the junctions filled on both
            // backends; the compound SVG used even-odd at intersections.
            let u = size / 16.0;
            for (x, y, w, h) in [
                (3.5, 2.0, 1.0, 12.0), (11.5, 2.0, 1.0, 12.0),
                (2.0, 3.5, 12.0, 1.0), (2.0, 11.5, 12.0, 1.0),
            ] {
                backend.fill_rect(Rect::xywh(at.x + x * u, at.y + y * u, w * u, h * u), ink);
            }
            return;
        }
        Tool(CanvasTool::Note) => "M4 4h16v10l-6 6H4z M14 20v-6h6 M7 8h9 M7 11h5",
        Tool(CanvasTool::Frame) => "M6 4v16 M18 4v16 M4 6h16 M4 18h16",
        Tool(CanvasTool::Hand) if light => LIGHT_HAND,
        Tool(CanvasTool::Text) if light => "M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2 M12 4v16 M9 20h6",
        Tool(CanvasTool::Text) => "M4 7V4H20V7 M12 4V20 M10 20H14",
        Tool(CanvasTool::Scale) => "M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7 M14 15H9v-5 M16 3h5v5 M21 3 9 15",
        Action(ToggleVariablesPanel) if light => {
            "M12 1.5 22.5 12 12 22.5 1.5 12Z M7.5 7.5 16.5 16.5 M16.5 7.5 7.5 16.5"
        }
        Action(ToggleVariablesPanel) => {
            "M12 1.5 22.5 12 12 22.5 1.5 12Z M6.75 6.75 17.25 17.25 M17.25 6.75 6.75 17.25"
        }
        _ => {
            let icon = match hit {
                Tool(CanvasTool::Select) => Icon::Cursor,
                Tool(CanvasTool::Hand) => Icon::Hand,
                Tool(CanvasTool::Browser) => Icon::Globe,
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
