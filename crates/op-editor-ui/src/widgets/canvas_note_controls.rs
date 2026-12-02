//! Screen-space button above the selected note. Draw, pointer and accessibility
//! use the same transformed document bounds and font metrics at every zoom.

use super::canvas_viewport_overlay::SELECTION_ACCENT;
use super::editor_navigation_host::NavigationHost;
use super::{host_canvas_geometry as geometry, AIChatHit, PaintCx};
use crate::layout_scene::{LayoutScene, SceneNode};
use crate::{Color, Point2D, Rect, TextLayout};
use op_editor_core::{canvas_note, EditorState, Tool, Viewport};

pub(crate) const ID: u64 = 90_002;
const H: f32 = 19.0;
const GAP: f32 = 6.0;

fn world_bounds(nodes: &[SceneNode], id: &str, parent: glam::Affine2) -> Option<Rect> {
    nodes.iter().filter(|node| !node.hidden).find_map(|node| {
        let world = parent * crate::scene_bounds::node_transform(node);
        if node.id != id {
            return world_bounds(node.visible_children(), id, world);
        }
        let rect = node.bounds;
        let corners = [
            rect.origin,
            rect.origin + Point2D::new(rect.size.x, 0.0),
            rect.origin + rect.size,
            rect.origin + Point2D::new(0.0, rect.size.y),
        ];
        let mut min = Point2D::splat(f32::INFINITY);
        let mut max = Point2D::splat(f32::NEG_INFINITY);
        for corner in corners {
            let p = world.transform_point2(corner);
            min = min.min(p);
            max = max.max(p);
        }
        (max.x > min.x && max.y > min.y).then_some(Rect {
            origin: min,
            size: max - min,
        })
    })
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Badge {
    layer: Rect,
    label: &'static str,
    width: f32,
}

impl Badge {
    pub(super) fn from_editor(state: &EditorState, scene: &LayoutScene) -> Option<Self> {
        if state.selection_count() != 1
            || state.tool != Tool::Select
            || state.editor_ui.preview.mode
            || state.editor_ui.scene_template_center.open
            || !state.editor_ui.professional_canvas_visible()
            || state.editor_ui.host_owns_chat
            || !state.editor_ui.chat_tab_available()
        {
            return None;
        }
        canvas_note::body(state.selected_node()?)?;
        let layer = world_bounds(
            &scene.active_page()?.children,
            state.selection.anchor.as_str(),
            glam::Affine2::IDENTITY,
        )?;
        let label =
            op_i18n::translate(state.editor_ui.effective_locale(), "canvasNote.sendToAgent");
        let width = if label.is_ascii() {
            89.0
        } else {
            8.0 + 12.0 * label.chars().count() as f32
        };
        Some(Self {
            layer,
            label,
            width,
        })
    }

    fn projected_layer(self, canvas: Rect, view: &Viewport) -> Rect {
        Rect {
            origin: canvas.origin
                + Point2D::new(view.pan_x, view.pan_y)
                + self.layer.origin * view.zoom,
            size: self.layer.size * view.zoom,
        }
    }

    fn rect(self, canvas: Rect, view: &Viewport) -> Rect {
        let layer = self.projected_layer(canvas, view);
        let top_right = layer.origin + Point2D::new(layer.size.x, 0.);
        Rect::xywh(
            top_right.x - self.width,
            top_right.y - H - GAP,
            self.width,
            H,
        )
    }

    pub(super) fn paint(
        self,
        cx: &mut PaintCx<'_>,
        canvas: Rect,
        camera: &Viewport,
        size_label: Option<&str>,
    ) {
        let layer = self.projected_layer(canvas, camera);
        if let Some(label) =
            size_label.filter(|_| super::canvas_viewport::selection_grips_visible(layer))
        {
            super::canvas_selection_overlay::paint_selection_label(
                cx,
                canvas,
                layer,
                label,
                SELECTION_ACCENT,
            );
        }
        let rect = self.rect(canvas, camera);
        cx.backend.fill_round_rect(rect, 4.0, SELECTION_ACCENT);
        let label = TextLayout::single_run(
            self.label,
            "system-ui",
            12.0,
            Color::WHITE.to_jian(),
            Point2D::ZERO,
        )
        .with_font_weight(500);
        cx.backend
            .draw_text(&label, rect.origin + Point2D::new(4.0, 13.8));
    }
}

fn visible(
    state: &EditorState,
    scene: &LayoutScene,
    (w, h): (f32, f32),
) -> Option<(Rect, &'static str)> {
    let badge = Badge::from_editor(state, scene)?;
    let rect = badge.rect(geometry::canvas_rect(state, w, h), &state.viewport);
    let working = geometry::usable_canvas_rect(state, w, h);
    (working.contains(rect.origin) && working.contains(rect.origin + rect.size))
        .then_some((rect, badge.label))
}

fn activate(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    state.text_edit_commit_composition(now);
    state.text_edit_commit();
    if let Some(submit) = state.stage_selected_canvas_note(now) {
        if submit {
            host.navigation_chat_hit(AIChatHit::Send);
        }
    }
    host.navigation_invalidate();
    true
}

pub fn press(host: &mut (impl NavigationHost + ?Sized), point: Point2D, view: (f32, f32)) -> bool {
    let (state, scene) = host.navigation_cached_scene();
    visible(state, scene, view).is_some_and(|(rect, _)| rect.contains(point)) && activate(host)
}

pub(crate) fn action(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    let (w, h, _) = host.navigation_metrics();
    let (state, scene) = host.navigation_scene();
    visible(state, scene, (w, h)).is_some() && activate(host)
}

pub(crate) fn extend(
    tree: &mut accesskit::TreeUpdate,
    state: &EditorState,
    scene: &LayoutScene,
    view: (f32, f32),
) {
    if let Some((rect, label)) = visible(state, scene, view) {
        super::canvas_variant_controls::extend_button(tree, ID, label, rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_scene::NodeKind;

    #[test]
    fn canvas_note_badge_uses_the_rotated_parent_and_never_scales_its_hit_target() {
        let mut parent = SceneNode::leaf("board", NodeKind::Frame);
        parent.bounds = Rect::xywh(0., 0., 400., 200.);
        parent.rotation = std::f32::consts::FRAC_PI_2;
        let mut note = SceneNode::leaf("note", NodeKind::Frame);
        note.bounds = Rect::xywh(30., 40., 100., 50.);
        parent.children.push(note);
        let layer = world_bounds(&[parent], "note", glam::Affine2::IDENTITY).unwrap();
        // Rotate around the board's (200, 100) centre. The note now spans
        // x=210..260 and y=-70..30 in the board's world coordinate system.
        assert!((layer.origin - Point2D::new(210., -70.)).length() < 0.001);
        assert!((layer.size - Point2D::new(50., 100.)).length() < 0.001);
        let badge = Badge {
            layer,
            label: "Send to Agent",
            width: 89.,
        };
        let canvas = Rect::xywh(6., 10., 900., 600.);
        for zoom in [0.23, 1.45] {
            let v = Viewport {
                pan_x: 100.,
                pan_y: 150.,
                zoom,
            };
            let projected = badge.projected_layer(canvas, &v);
            let r = badge.rect(canvas, &v);
            assert_eq!(r.size, Point2D::new(89., 19.));
            assert!((r.origin.x + r.size.x - projected.origin.x - projected.size.x).abs() < 0.001);
            assert!((projected.origin.y - r.origin.y - r.size.y - GAP).abs() < 0.001);
        }
    }
}
