//! The variant dimension chip and its single-click Add Variant control.

use super::editor_navigation_host::NavigationHost;
use super::{host_canvas_geometry as geometry, PaintCx};
use crate::layout_scene::{LayoutScene, SceneNode};
use crate::{Color, Point2D, Rect, TextLayout};
use op_editor_core::{EditorState, Tool};

pub(crate) const ID: u64 = 90_001;
pub(super) const ACCENT: Color = Color::rgb_u8(212, 128, 255);
const HEIGHT: f32 = 19.0;
const SPACING: f32 = 4.0;

pub(super) fn selection(state: &EditorState) -> Option<bool> {
    if state.tool != Tool::Select
        || state.editor_ui.preview.mode
        || state.editor_ui.scene_template_center.open
        || !state.editor_ui.professional_canvas_visible()
    {
        return None;
    }
    state.canvas_variant_selection()
}

/// Paint, pointer and accessibility use the same screen-space boxes at
/// every zoom. Use the width of the numeric glyphs and the ` × ` separator.
fn boxes(selection: Rect, label: &str, add: bool) -> (Rect, Rect) {
    let text = 7.0 * label.chars().count().saturating_sub(3) as f32 + 21.0;
    let width = text + if add { SPACING + HEIGHT } else { 0.0 };
    let x = selection.origin.x + (selection.size.x - width) * 0.5;
    let y = selection.origin.y + selection.size.y + 6.0;
    (
        Rect::xywh(x, y, text, HEIGHT),
        Rect::xywh(x + text + SPACING, y, HEIGHT, HEIGHT),
    )
}

pub(super) fn paint(cx: &mut PaintCx<'_>, selection: Rect, label: &str, add: bool) {
    let (size, button) = boxes(selection, label, add);
    cx.backend.fill_round_rect(size, 4.0, ACCENT);
    let text = TextLayout::single_run(
        label,
        "system-ui",
        12.0,
        Color::WHITE.to_jian(),
        Point2D::ZERO,
    )
    .with_font_weight(500);
    cx.backend
        .draw_text(&text, size.origin + Point2D::new(4.0, 14.0));
    if add {
        cx.backend.fill_round_rect(button, 4.0, ACCENT);
        let center = button.origin + button.size * 0.5;
        for delta in [Point2D::new(3.5, 0.0), Point2D::new(0.0, 3.5)] {
            cx.backend
                .stroke_line(center - delta, center + delta, Color::WHITE, 1.0);
        }
    }
}

fn untransformed_bounds(roots: &[SceneNode], id: &str) -> Option<Rect> {
    roots.iter().find_map(|node| {
        if node.rotation.abs() > f32::EPSILON || node.flip_x || node.flip_y || node.hidden {
            None
        } else if node.id == id {
            Some(node.aggregate_bounds())
        } else {
            untransformed_bounds(&node.children, id)
        }
    })
}

fn visible_button(state: &EditorState, scene: &LayoutScene, (w, h): (f32, f32)) -> Option<Rect> {
    if !selection(state)? {
        return None;
    }
    let b = untransformed_bounds(
        &scene.active_page()?.children,
        state.selection.anchor.as_str(),
    )?;
    if b.size.x <= 0.0 || b.size.y <= 0.0 {
        return None;
    }
    let canvas = geometry::canvas_rect(state, w, h);
    let working = geometry::usable_canvas_rect(state, w, h);
    let v = &state.viewport;
    let label = super::canvas_viewport::builders::format_dimension_label(b.size.x, b.size.y, false);
    let selection = Rect {
        origin: canvas.origin + Point2D::new(v.pan_x, v.pan_y) + b.origin * v.zoom,
        size: b.size * v.zoom,
    };
    let (_, button) = boxes(selection, &label, true);
    (working.contains(button.origin) && working.contains(button.origin + button.size))
        .then_some(button)
}

pub fn hit(state: &EditorState, scene: &LayoutScene, point: Point2D, view: (f32, f32)) -> bool {
    visible_button(state, scene, view).is_some_and(|button| button.contains(point))
}

fn activate(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    if host.navigation_state().append_component_variant().is_none() {
        return false;
    }
    host.navigation_invalidate();
    true
}

pub fn press(host: &mut (impl NavigationHost + ?Sized), point: Point2D, view: (f32, f32)) -> bool {
    let (state, scene) = host.navigation_cached_scene();
    hit(state, scene, point, view) && activate(host)
}

pub(crate) fn action(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    let (w, h, _) = host.navigation_metrics();
    let (state, scene) = host.navigation_scene();
    if visible_button(state, scene, (w, h)).is_none() {
        return false;
    }
    host.navigation_blur();
    activate(host)
}

pub(crate) fn extend(
    tree: &mut accesskit::TreeUpdate,
    state: &EditorState,
    scene: &LayoutScene,
    view: (f32, f32),
) {
    let Some(rect) = visible_button(state, scene, view) else {
        return;
    };
    extend_button(tree, ID, "Add variant", rect);
}

pub(super) fn extend_button(tree: &mut accesskit::TreeUpdate, id: u64, label: &str, rect: Rect) {
    let Some((_, canvas)) = tree
        .nodes
        .iter_mut()
        .find(|(id, _)| id.0 == crate::accessibility_regions::CANVAS_WIDGET_ID)
    else {
        return;
    };
    let id = accesskit::NodeId(id);
    let mut children = canvas.children().to_vec();
    children.push(id);
    canvas.set_children(children);
    let mut button = accesskit::Node::new(accesskit::Role::Button);
    button.set_label(label);
    button.set_bounds(accesskit::Rect {
        x0: f64::from(rect.origin.x),
        y0: f64::from(rect.origin.y),
        x1: f64::from(rect.origin.x + rect.size.x),
        y1: f64::from(rect.origin.y + rect.size.y),
    });
    button.add_action(accesskit::Action::Click);
    tree.nodes.push((id, button));
}
