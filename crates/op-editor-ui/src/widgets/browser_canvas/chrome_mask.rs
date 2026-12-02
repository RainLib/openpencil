//! Only the painted floating controls interrupt an embedded page. These
//! bounds are in editor points; the webpage keeps its whole layout viewport.
use super::{editor_workspace, geometry, intersection};
use crate::{
    widgets::{editor_panel_chrome, Toolbar},
    Point2D, Rect,
};
use op_editor_core::EditorState;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeCutout {
    pub bounds: Rect,
    pub radius: f32,
}

impl ChromeCutout {
    pub fn contains(self, point: Point2D) -> bool {
        if !self.bounds.contains(point) {
            return false;
        }
        let half = self.bounds.size * 0.5;
        let offset =
            (point - (self.bounds.origin + half)).abs() - (half - Point2D::splat(self.radius));
        offset.max(Point2D::ZERO).length_squared() <= self.radius * self.radius
    }
}

pub fn floating_chrome(state: &EditorState, w: f32, h: f32, panel: Rect) -> Vec<ChromeCutout> {
    if state.editor_ui.product_menu.canvas_only && editor_workspace::active(state) {
        return Vec::new();
    }
    let mut cutouts = Vec::new();
    let mut add = |bounds: Rect, radius: f32| {
        if intersection(bounds, panel).is_some() {
            cutouts.push(ChromeCutout {
                bounds,
                radius: radius.min(bounds.size.min_element() * 0.5),
            });
        }
    };
    if geometry::toolbar_fits(geometry::usable_canvas_rect(state, w, h).size.x) {
        let toolbar = Toolbar::for_editor(state);
        for band in toolbar.surface_rects(geometry::toolbar_rect_for(state, w, h)) {
            add(band, band.size.min_element() * 0.5);
        }
    }
    if let Some(dock) = editor_workspace::canvas_composer_rect(state, w, h) {
        add(dock, 22.0 - 2.0 * editor_workspace::sidebar_fraction(state));
    }
    if let Some(status) = geometry::status_bar_rect(state, w, h) {
        add(status, status.size.y * 0.5);
    }
    if let Some(inspector) = editor_panel_chrome::collapsed_inspector_header(state, w, h) {
        add(inspector, 14.0);
    }
    cutouts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::browser_canvas::{clear_area, placement};

    #[test]
    fn page_reaches_the_stage_edge_above_and_below_the_floating_rail() {
        let doc = jian_ops_schema::load_str(include_str!(
            "../../../../../docs/testing/fixtures/browser-with-fallback.op"
        ))
        .unwrap()
        .value;
        let mut state = EditorState::from_document(doc);
        state.editor_ui.home.hide();
        state.editor_ui.sidebar_open = false;
        let (w, h) = (1298.0, 900.0);
        let stage = geometry::canvas_rect(&state, w, h);
        let area = geometry::usable_canvas_rect(&state, w, h);
        let camera = state.viewport;
        let start =
            (area.origin - stage.origin - Point2D::new(camera.pan_x, camera.pan_y)) / camera.zoom;
        let page = placement(
            &state,
            Rect {
                origin: start,
                size: area.size / camera.zoom,
            },
            w,
            h,
        )
        .unwrap();
        assert_eq!(page.clip, area);
        assert!(clear_area(&state, w, h).origin.x > page.clip.origin.x);
        let holes = floating_chrome(&state, w, h, page.clip);
        let toolbar = Toolbar::for_editor(&state);
        let rail = toolbar
            .surface_rects(geometry::toolbar_rect_for(&state, w, h))
            .max_by(|a, b| a.size.y.total_cmp(&b.size.y))
            .unwrap();
        let x = rail.origin.x + rail.size.x * 0.5;
        let hidden = |p: Point2D| holes.iter().any(|hole| hole.contains(p));
        assert!(!hidden(Point2D::new(x, area.origin.y + 14.0)));
        assert!(hidden(Point2D::new(x, rail.origin.y + rail.size.y * 0.5)));
        assert!(!hidden(rail.origin + Point2D::splat(0.5)));
        assert!(!hidden(Point2D::new(x, area.origin.y + area.size.y - 96.0)));
    }
}
