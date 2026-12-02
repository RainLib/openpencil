//! Professional editing overlay. Each line marks an integer document pixel.

use crate::widgets::PaintCx;
use crate::{Color, ImageBlendMode, Point2D, Rect};
use op_editor_core::{EditorState, EditorUiState, Viewport};

const START_ZOOM: f32 = 4.0;
const OPACITY_PER_ZOOM: f32 = 0.10;
const MAX_OPACITY: f32 = 0.15;

// Points are local to the painted rect in both backends. Use a one-device-
// pixel triangular coverage ramp. Taking the nearer axis gives one dose
// of tint at intersections, including under fractional pans and zoom.
const MASK: &str = r#"
uniform float2 phase;
uniform float pitch;
uniform float physicalScale;
half4 main(float2 p) {
    float2 offset = p - phase;
    float2 dist = abs(offset - pitch * floor(offset / pitch + 0.5));
    half coverage = half(clamp(1.0 - min(dist.x, dist.y) * physicalScale, 0.0, 1.0));
    return half4(coverage);
}
"#;

pub(super) fn editor_grid_enabled(ui: &EditorUiState) -> bool {
    ui.agent_settings.show_pixel_grid
        && !ui.home.visible
        && !ui.workspace.visible
        && !ui.preview.mode
}

fn opacity_at_zoom(zoom: f32) -> f32 {
    if !zoom.is_finite() {
        return 0.0;
    }
    ((zoom - START_ZOOM) * OPACITY_PER_ZOOM).clamp(0.0, MAX_OPACITY)
}

/// Native caches must not bake or rescale a live one-device-pixel overlay.
pub fn editor_pixel_grid_active(state: &EditorState) -> bool {
    editor_grid_enabled(&state.editor_ui) && opacity_at_zoom(state.viewport.zoom) > 0.0
}

fn phase(rect: Rect, canvas_origin: Point2D, viewport: &Viewport) -> [f32; 2] {
    [
        (canvas_origin.x - rect.origin.x + viewport.pan_x).rem_euclid(viewport.zoom),
        (canvas_origin.y - rect.origin.y + viewport.pan_y).rem_euclid(viewport.zoom),
    ]
}

pub(super) fn paint(cx: &mut PaintCx<'_>, rect: Rect, canvas_origin: Point2D, viewport: &Viewport) {
    let opacity = opacity_at_zoom(viewport.zoom);
    if opacity == 0.0 || rect.size.x <= 0.0 || rect.size.y <= 0.0 {
        return;
    }
    let phase = phase(rect, canvas_origin, viewport);
    let pitch = [viewport.zoom];
    let physical_scale = [cx.backend.dpi_scale().max(0.001)];
    let uniforms: [(&str, &[f32]); 3] = [
        ("phase", &phase),
        ("pitch", &pitch),
        ("physicalScale", &physical_scale),
    ];
    if cx
        .backend
        .try_fill_adaptive_contrast_mask(rect, MASK, &uniforms, opacity)
    {
        return;
    }
    // Preserve the previous approximation on non-participating painters.
    cx.backend
        .push_composite_layer(rect, opacity, ImageBlendMode::Difference);
    cx.backend
        .fill_round_rect_shader(rect, 0.0, MASK, &uniforms, 1.0, Color::TRANSPARENT);
    cx.backend.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_grid_starts_above_400_and_fades_in() {
        for zoom in [1.0, 2.0, 3.999, 4.0, f32::NAN, f32::INFINITY] {
            assert_eq!(opacity_at_zoom(zoom), 0.0);
        }
        assert!(opacity_at_zoom(4.001) > 0.0);
        assert!((opacity_at_zoom(4.5) - 0.05).abs() < 1.0e-6);
        assert_eq!(opacity_at_zoom(5.5), MAX_OPACITY);
        assert_eq!(opacity_at_zoom(8.0), MAX_OPACITY);
    }

    #[test]
    fn pixel_grid_phase_tracks_signed_fractional_pan_and_the_same_document_in_a_side_band() {
        let rect = Rect::xywh(80.0, 52.0, 200.0, 180.0);
        let mut view = Viewport {
            zoom: 8.0,
            pan_x: -9.25,
            pan_y: 7.5,
        };
        assert_eq!(phase(rect, rect.origin, &view), [6.75, 7.5]);
        view.pan_x += 19.0;
        view.pan_y += 11.0;
        assert_eq!(phase(rect, rect.origin, &view), [1.75, 2.5]);
        let band = Rect::xywh(283.0, 52.0, 20.0, 180.0);
        assert_eq!(phase(band, rect.origin, &view), [6.75, 2.5]);
    }
}
