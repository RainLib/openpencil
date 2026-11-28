//! Active-page background resolution for the editor canvas.

use crate::util::parse_hex_color;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, Theme};
use op_editor_core::{EditorState, ThemeMode};

/// Resolve the active page's background and whether to paint decorative dots.
pub(super) fn resolve(state: &EditorState, theme: &Theme) -> (Color, bool) {
    match authored_background(state) {
        Some(color) => (color, false),
        None => editor_fallback(state, theme),
    }
}

fn authored_background(state: &EditorState) -> Option<Color> {
    state
        .active_page_background_color()
        .and_then(parse_hex_color)
}

/// Shared by the canvas and platform-owned margins. Keep the measured editor
/// surface local to editing so the viewer, Studio and Play keep their palette.
fn editor_fallback(state: &EditorState, theme: &Theme) -> (Color, bool) {
    let ui = &state.editor_ui;
    // A parked workspace stays active even when its document is being edited
    // in the professional canvas. Visibility also covers the touch reader.
    if ui.workspace.visible || ui.preview.mode {
        let surface = if ui.workspace.active {
            super::home_surface::StudioPalette::for_mode(ui.effective_theme_mode()).canvas
        } else {
            theme.canvas_surface
        };
        return (surface, true);
    }
    let surface = match ui.effective_theme_mode() {
        ThemeMode::Dark => Color::rgb_u8(0x18, 0x18, 0x1b),
        ThemeMode::Light => Color::rgb_u8(0xf6, 0xf6, 0xf6),
    };
    (surface, false)
}

/// Paint only the canvas surface and grid into a platform-owned side band.
pub fn paint_canvas_background_extension(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    rect: Rect,
    canvas_origin: Point2D,
) {
    let theme = super::editor_state_ext::theme_for(&state.editor_ui);
    let (surface, show_grid) = editor_fallback(state, &theme);
    // An authored page color can conflict with system glyphs. Keep the
    // theme surface in system-owned space and match the grid's visibility.
    cx.backend.fill_rect(rect, surface);
    if show_grid && !state.editor_ui.preview.mode && authored_background(state).is_none() {
        cx.backend.save();
        cx.backend.clip_rect(rect);
        super::canvas_viewport_grid::paint_grid_from(
            cx,
            rect,
            canvas_origin,
            &state.viewport,
            &theme,
        );
        cx.backend.restore();
    } else if super::canvas_pixel_grid::editor_pixel_grid_active(state) {
        cx.backend.save();
        cx.backend.clip_rect(rect);
        super::canvas_pixel_grid::paint(cx, rect, canvas_origin, &state.viewport);
        cx.backend.restore();
    }
}
