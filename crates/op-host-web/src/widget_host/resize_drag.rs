use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_ui::widgets::selection_rotation::RotationDrag;
use op_editor_ui::widgets::{
    canvas_snapping, rotation_corner_at_point, selection_handle_at_point,
    selection_resize_cursor_handle, SelectionHandle,
};
use op_editor_ui::{Point2D, Rect};

use super::WidgetHost;

#[derive(Debug, Clone, Copy)]
pub(in crate::widget_host) struct HandleDragState {
    pub(in crate::widget_host) handle: SelectionHandle,
    pub(in crate::widget_host) start_screen_x: f32,
    pub(in crate::widget_host) start_screen_y: f32,
    pub(in crate::widget_host) start_bounds: Rect,
    pub(in crate::widget_host) start_authored_x: Option<f64>,
    pub(in crate::widget_host) start_authored_y: Option<f64>,
}

impl WidgetHost {
    pub(in crate::widget_host) fn try_rotation_press(
        &mut self,
        canvas: Rect,
        point: Point2D,
    ) -> bool {
        self.rotate_drag =
            RotationDrag::capture(&self.editor_state, &self.layout_scene, canvas, point);
        if self.rotate_drag.is_some() {
            self.editor_state.editor_ui.last_canvas_click = None;
            self.editor_state.editor_ui.canvas_hover_node = None;
            self.mark_dirty();
            return true;
        }
        false
    }

    pub(crate) fn update_rotation_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = self.rotate_drag.as_mut() else {
            return false;
        };
        if drag
            .apply(&mut self.editor_state, Point2D::new(x, y), self.shift_held)
            .is_some()
        {
            self.mark_dirty();
        }
        true
    }

    pub(crate) fn finish_rotation_drag(&mut self) -> bool {
        if self.rotate_drag.take().is_none() {
            return false;
        }
        self.mark_dirty();
        true
    }

    pub(crate) fn selection_transform_cursor_css(
        &self,
        x: f32,
        y: f32,
        gradient_hover: Option<(f32, f32)>,
    ) -> &'static str {
        let view = (self.last_viewport_w, self.last_viewport_h);
        let (px, py) = gradient_hover.unwrap_or((x, y));
        if let Some(cursor) = self.prototype_link_cursor(Point2D::new(px, py), view) {
            return match cursor {
                jian_core::CursorHint::Grab => "grab",
                jian_core::CursorHint::Grabbing => "grabbing",
                _ => "default",
            };
        }
        if self.editor_state.ui.gradient_inspector.is_some()
            && !self.over_topmost_panel(x, y, view.0, view.1)
        {
            use op_editor_ui::widgets::primary_gradient::canvas::EndpointCursor;
            let (gx, gy) = gradient_hover.unwrap_or((x, y));
            match self.gradient_endpoint_cursor(gx, gy, view) {
                Some(EndpointCursor::Grab) => return "grab",
                Some(EndpointCursor::Grabbing) => return "grabbing",
                Some(EndpointCursor::Default) => return "default",
                _ => (),
            }
        }
        if self.rotate_drag.is_some() {
            return "crosshair";
        }
        let mut handle = self
            .scale_gesture
            .as_ref()
            .map(|drag| drag.handle)
            .or(self.handle_drag.map(|drag| drag.handle))
            .or_else(|| self.move_selection_handle_hint(x, y, view));
        if handle.is_none() && self.editor_state.tool.is_selection() {
            let (w, h) = view;
            if !self.over_canvas(x, y, w, h)
                || self.editor_state.editor_ui.editor_menus.move_tools_open
                || !self.move_layout_is_stable()
                || self.space_pan
            {
                return "";
            }
            let (left, top, width, height) = self.canvas_region(w, h);
            let canvas = Rect::xywh(left, top, width, height);
            let point = Point2D::new(x, y);
            if let Some(cursor) = op_editor_ui::widgets::browser_canvas::canvas_cursor(
                &self.editor_state,
                &self.layout_scene,
                w,
                h,
                point,
            ) {
                return match cursor {
                    jian_core::CursorHint::Grab => "grab",
                    jian_core::CursorHint::Text => "text",
                    jian_core::CursorHint::Pointer => "pointer",
                    _ => "",
                };
            }
            handle =
                selection_handle_at_point(canvas, &self.layout_scene, &self.editor_state, point);
            if handle.is_none()
                && rotation_corner_at_point(canvas, &self.layout_scene, &self.editor_state, point)
                    .is_some()
            {
                return "crosshair";
            }
        }
        use SelectionHandle::*;
        match handle
            .map(|h| selection_resize_cursor_handle(&self.layout_scene, &self.editor_state, h))
        {
            Some(TopLeft | BottomRight) => "nwse-resize",
            Some(TopRight | BottomLeft) => "nesw-resize",
            Some(Top | Bottom) => "ns-resize",
            Some(Left | Right) => "ew-resize",
            None => "",
        }
    }

    pub(in crate::widget_host) fn try_selection_handle_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if self.editor_state.is_bundled_library() {
            return false;
        }
        let (cx0, cy0, cw, ch) = self.canvas_region(viewport_w, viewport_h);
        let canvas_rect = Rect {
            origin: Point2D::new(cx0, cy0),
            size: Point2D::new(cw, ch),
        };
        if self.editor_state.tool == op_editor_core::Tool::Scale {
            return self.start_scale_gesture(canvas_rect, x, y);
        }
        let Some(handle) = selection_handle_at_point(
            canvas_rect,
            &self.layout_scene,
            &self.editor_state,
            Point2D::new(x, y),
        ) else {
            return false;
        };
        let selected_anchor = self.editor_state.selection.anchor.as_str().to_string();
        let Some(node) = self
            .layout_scene
            .active_page()
            .and_then(|page| page.find(&selected_anchor))
        else {
            return false;
        };
        let (start_authored_x, start_authored_y) = self
            .editor_state
            .selected_node()
            .map(|node| (node.base().x, node.base().y))
            .unwrap_or((None, None));
        let raw = node.bounds;
        if raw.size.x <= 0.0 && raw.size.y <= 0.0 {
            return false;
        }
        self.canvas_snap =
            canvas_snapping::CanvasSnap::capture(&self.editor_state, &self.layout_scene);
        self.editor_state.commit_history();
        self.handle_drag = Some(HandleDragState {
            handle,
            start_screen_x: x,
            start_screen_y: y,
            start_bounds: raw,
            start_authored_x,
            start_authored_y,
        });
        true
    }

    pub(in crate::widget_host) fn apply_selection_handle_drag_move(
        &mut self,
        x: f32,
        y: f32,
    ) -> bool {
        let Some(drag) = self.handle_drag else {
            return false;
        };
        let zoom = self.editor_state.viewport.zoom.max(0.0001);
        let dx = (x - drag.start_screen_x) / zoom;
        let dy = (y - drag.start_screen_y) / zoom;
        canvas_snapping::resize(
            &mut self.editor_state,
            self.canvas_snap.as_ref(),
            drag.start_bounds,
            drag.handle,
            (dx, dy),
            (drag.start_authored_x, drag.start_authored_y),
        );
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn release_selection_handle_drag(&mut self) -> bool {
        if self.finish_rotation_drag() {
            return true;
        }
        if self.handle_drag.take().is_none() {
            return false;
        }
        self.canvas_snap = None;
        self.editor_state.editor_ui.active_guides.clear();
        self.mark_dirty();
        true
    }
}
