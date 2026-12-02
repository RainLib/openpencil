//! Infinite-canvas pan + zoom state.
//!
//! Ported from `openpencil-shell-core::document::Viewport`. Pan is in
//! canvas-local px; zoom is a multiplier. `Point2D` is the crate's
//! `glam::Vec2` alias (the same one `render_backend.rs` uses), so the
//! coordinate math stays consistent across the editor-core layer.

use crate::render_backend::{Point2D, Rect};
use crate::{EditorState, EditorUiState};

/// The professional canvas has measured stops from 2% to 25,600%.
/// Studio, readers and presentation cameras retain their own ranges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomRange {
    min: f32,
    max: f32,
}

impl ZoomRange {
    pub const STANDARD: Self = Self {
        min: Viewport::MIN_ZOOM,
        max: Viewport::MAX_ZOOM,
    };
    pub const PROFESSIONAL: Self = Self {
        min: 0.02,
        max: 256.0,
    };

    pub fn clamp(self, zoom: f32) -> f32 {
        zoom.clamp(self.min, self.max)
    }
}

impl EditorUiState {
    pub fn professional_canvas_visible(&self) -> bool {
        !self.touch_chrome()
            && !self.home.visible
            && !self.workspace.visible
            && !self.works_reader_visible()
            && !self.preview.mode
    }
}

impl EditorState {
    pub fn canvas_zoom_range(&self) -> ZoomRange {
        if self.editor_ui.professional_canvas_visible() {
            ZoomRange::PROFESSIONAL
        } else {
            ZoomRange::STANDARD
        }
    }
}

/// Pan + zoom state. Pan = canvas-local px; zoom = multiplier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl Viewport {
    /// Identity viewport — origin pan, 100% zoom.
    pub const IDENTITY: Viewport = Viewport {
        pan_x: 0.0,
        pan_y: 0.0,
        zoom: 1.0,
    };
    pub const MIN_ZOOM: f32 = 0.1;
    pub const MAX_ZOOM: f32 = 8.0;

    /// Wheel zoom anchored at `cursor` (canvas-local).
    pub fn zoom_at(&mut self, cursor: Point2D, delta: f32) {
        self.zoom_at_in_range(cursor, delta, ZoomRange::STANDARD);
    }

    pub fn zoom_at_in_range(&mut self, cursor: Point2D, delta: f32, range: ZoomRange) {
        let factor = (delta * 0.0015).exp();
        self.zoom_to_at(cursor, self.zoom * factor, range);
    }

    /// Set an exact camera scale while keeping the chosen document point
    /// on the same screen pixel. Repeating a saturated step cannot drift.
    pub fn zoom_to_at(&mut self, cursor: Point2D, zoom: f32, range: ZoomRange) {
        let new_zoom = range.clamp(zoom);
        if new_zoom == self.zoom
            || !new_zoom.is_finite()
            || !self.zoom.is_finite()
            || self.zoom <= 0.0
        {
            return;
        }
        let doc = self.to_document(cursor);
        let pan = cursor - doc * new_zoom;
        if !pan.is_finite() {
            return;
        }
        self.zoom = new_zoom;
        self.pan_x = pan.x;
        self.pan_y = pan.y;
    }

    /// Next strict stop, with a 2% floor below the power-of-two ladder.
    pub fn professional_zoom_stop(&self, increase: bool) -> f32 {
        const STOPS: [f32; 15] = [
            ZoomRange::PROFESSIONAL.min,
            1.0 / 32.0,
            1.0 / 16.0,
            1.0 / 8.0,
            1.0 / 4.0,
            1.0 / 2.0,
            1.0,
            2.0,
            4.0,
            8.0,
            16.0,
            32.0,
            64.0,
            128.0,
            ZoomRange::PROFESSIONAL.max,
        ];
        if increase {
            STOPS
                .iter()
                .copied()
                .find(|&z| z > self.zoom)
                .unwrap_or(ZoomRange::PROFESSIONAL.max)
        } else {
            STOPS
                .iter()
                .rev()
                .copied()
                .find(|&z| z < self.zoom)
                .unwrap_or(ZoomRange::PROFESSIONAL.min)
        }
    }

    /// Fit `content` (document-space AABB) centred within a
    /// `canvas_w` × `canvas_h` viewport, leaving `padding` px on each
    /// side. Zoom is clamped to `[MIN_ZOOM, MAX_ZOOM]`; pan re-anchors
    /// the content centre to the canvas centre. No-op for an empty
    /// content rect or a degenerate canvas.
    pub fn fit_to(&mut self, content: Rect, canvas_w: f32, canvas_h: f32, padding: f32) {
        self.fit_to_with_max_zoom(content, canvas_w, canvas_h, padding, Self::MAX_ZOOM);
    }

    pub fn fit_to_with_max_zoom(
        &mut self,
        content: Rect,
        canvas_w: f32,
        canvas_h: f32,
        padding: f32,
        max_zoom: f32,
    ) {
        self.fit_to_in_range(
            content,
            canvas_w,
            canvas_h,
            padding,
            ZoomRange {
                max: ZoomRange::STANDARD.clamp(max_zoom),
                ..ZoomRange::STANDARD
            },
        );
    }

    pub fn fit_to_in_range(
        &mut self,
        content: Rect,
        canvas_w: f32,
        canvas_h: f32,
        padding: f32,
        range: ZoomRange,
    ) {
        if content.size.x <= 0.0 || content.size.y <= 0.0 || canvas_w <= 0.0 || canvas_h <= 0.0 {
            return;
        }
        let avail_w = (canvas_w - 2.0 * padding).max(1.0);
        let avail_h = (canvas_h - 2.0 * padding).max(1.0);
        let zoom = range.clamp((avail_w / content.size.x).min(avail_h / content.size.y));
        let cc_x = content.origin.x + content.size.x / 2.0;
        let cc_y = content.origin.y + content.size.y / 2.0;
        self.zoom = zoom;
        self.pan_x = canvas_w / 2.0 - cc_x * zoom;
        self.pan_y = canvas_h / 2.0 - cc_y * zoom;
    }

    /// Translate the pan origin by `(dx, dy)` canvas-local px.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.pan_x += dx;
        self.pan_y += dy;
    }

    /// Canvas-local → document space.
    pub fn to_document(&self, p: Point2D) -> Point2D {
        Point2D::new(
            (p.x - self.pan_x) / self.zoom,
            (p.y - self.pan_y) / self.zoom,
        )
    }
}

impl Default for Viewport {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_default() {
        assert_eq!(Viewport::default(), Viewport::IDENTITY);
    }

    #[test]
    fn pan_accumulates() {
        let mut v = Viewport::IDENTITY;
        v.pan(10.0, -5.0);
        v.pan(2.0, 3.0);
        assert_eq!(v.pan_x, 12.0);
        assert_eq!(v.pan_y, -2.0);
    }

    #[test]
    fn fit_to_centers_and_scales_content() {
        // 100×50 content at (200,300); 400×400 canvas, 20 px padding.
        // avail = 360×360 → zoom = min(3.6, 7.2) = 3.6. Content centre
        // (250,325) re-anchors to the canvas centre (200,200).
        let mut v = Viewport::IDENTITY;
        let content = Rect {
            origin: Point2D::new(200.0, 300.0),
            size: Point2D::new(100.0, 50.0),
        };
        v.fit_to(content, 400.0, 400.0, 20.0);
        assert!((v.zoom - 3.6).abs() < 1e-3, "zoom {}", v.zoom);
        assert!((v.pan_x + 700.0).abs() < 1e-2, "pan_x {}", v.pan_x);
        assert!((v.pan_y + 970.0).abs() < 1e-2, "pan_y {}", v.pan_y);
        // The content centre maps onto the canvas centre.
        assert!((v.pan_x + 250.0 * v.zoom - 200.0).abs() < 1e-2);
        assert!((v.pan_y + 325.0 * v.zoom - 200.0).abs() < 1e-2);
    }

    #[test]
    fn fit_to_with_max_zoom_caps_content_fit() {
        let mut v = Viewport::IDENTITY;
        let content = Rect {
            origin: Point2D::new(100.0, 50.0),
            size: Point2D::new(200.0, 100.0),
        };

        v.fit_to_with_max_zoom(content, 1000.0, 800.0, 100.0, 2.0);

        assert_eq!(v.zoom, 2.0);
        assert!((v.pan_x - 100.0).abs() < 1e-2, "pan_x {}", v.pan_x);
        assert!((v.pan_y - 200.0).abs() < 1e-2, "pan_y {}", v.pan_y);
    }

    #[test]
    fn fit_to_ignores_empty_content() {
        let mut v = Viewport::IDENTITY;
        v.fit_to(
            Rect {
                origin: Point2D::ZERO,
                size: Point2D::ZERO,
            },
            400.0,
            400.0,
            20.0,
        );
        assert_eq!(v, Viewport::IDENTITY);
    }

    #[test]
    fn zoom_clamps_to_range() {
        let mut v = Viewport::IDENTITY;
        v.zoom_at(Point2D::ZERO, 100_000.0);
        assert!(v.zoom <= Viewport::MAX_ZOOM);
        v.zoom_at(Point2D::ZERO, -100_000.0);
        assert!(v.zoom >= Viewport::MIN_ZOOM);
    }

    #[test]
    fn professional_zoom_steps_snap_from_off_stop_poses() {
        let mut v = Viewport {
            zoom: 1.14,
            ..Viewport::IDENTITY
        };
        assert_eq!(
            (
                v.professional_zoom_stop(true),
                v.professional_zoom_stop(false)
            ),
            (2.0, 1.0)
        );
        v.zoom = 0.86;
        assert_eq!(
            (
                v.professional_zoom_stop(true),
                v.professional_zoom_stop(false)
            ),
            (1.0, 0.5)
        );
        v.zoom = 0.999;
        assert_eq!(v.professional_zoom_stop(true), 1.0);
        v.zoom = 1.001;
        assert_eq!(v.professional_zoom_stop(false), 1.0);
    }

    #[test]
    fn professional_zoom_edges_hold_the_anchor_and_do_not_drift_when_repeated() {
        let mut v = Viewport {
            pan_x: 29.75,
            pan_y: 10.0,
            zoom: 1.0,
        };
        let cursor = Point2D::new(411.5, 298.0);
        let doc = v.to_document(cursor);
        let range = ZoomRange::PROFESSIONAL;
        for goal in [420.0, 256.0, 32.0, 1.0, 0.005, 0.0] {
            v.zoom_to_at(cursor, goal, range);
            assert_eq!(v.zoom, range.clamp(goal));
            assert!((v.to_document(cursor) - doc).length() < 0.01);
            let settled = v;
            v.zoom_to_at(cursor, goal, range);
            assert_eq!(v, settled);
        }
    }
}
