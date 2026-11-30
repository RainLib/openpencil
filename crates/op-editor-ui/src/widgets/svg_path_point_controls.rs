//! Shared canvas input and Done chrome for preserved SVG Path point editing.

use glam::{DAffine2, DMat2, DVec2};
use op_editor_core::host_drag_transitions::CanvasPressResolve;
use op_editor_core::svg_path_point_edit::SvgPathControl;
use op_editor_core::{DocRect, EditorState};

use super::editor_navigation_host::NavigationHost;
use crate::layout_scene::{LayoutScene, SceneNode};
use crate::widgets::host_canvas_geometry as canvas;
use crate::{Point2D, Rect, RenderBackend};

pub(super) fn path_rect(node: &SceneNode) -> DocRect {
    let b = node.bounds;
    DocRect {
        x: f64::from(b.origin.x),
        y: f64::from(b.origin.y),
        w: f64::from(b.size.x),
        h: f64::from(b.size.y),
    }
}

struct PathFrame<'a> {
    node: &'a SceneNode,
    world: DAffine2,
    own: DMat2,
}

fn path_frame<'a>(nodes: &'a [SceneNode], id: &str, parent: DAffine2) -> Option<PathFrame<'a>> {
    for node in nodes {
        if node.hidden || node.locked {
            continue;
        }
        let signed = DVec2::new(
            if node.flip_x { -1.0 } else { 1.0 },
            if node.flip_y { -1.0 } else { 1.0 },
        );
        // The painter concatenates flip then rotate about the aggregate
        // center, so document points rotate before they are reflected.
        let own = DMat2::from_diagonal(signed) * DMat2::from_angle(f64::from(node.rotation));
        let b = node.aggregate_bounds();
        let pivot = (b.origin + b.size * 0.5).as_dvec2();
        let world = parent * DAffine2::from_mat2_translation(own, pivot - own * pivot);
        if node.id == id {
            return node
                .svg_path
                .is_some()
                .then_some(PathFrame { node, world, own });
        }
        if let Some(path) = path_frame(node.visible_children(), id, world) {
            return Some(path);
        }
    }
    None
}

pub trait SvgPathPointHost: NavigationHost {
    fn allows_svg_path_point_edit(&mut self) -> bool {
        true
    }
}

fn begin(host: &mut impl SvgPathPointHost) -> bool {
    if !host.navigation_state().has_selected_d_path() {
        return false;
    }
    // A policy rejection owns the intent too so it cannot drill into a
    // container or send a chat message instead.
    if !host.allows_svg_path_point_edit() {
        return true;
    }
    let (state, scene) = host.navigation_scene();
    let editable_in_scene = scene.active_page().is_some_and(|page| {
        path_frame(
            &page.children,
            state.selection.anchor.as_str(),
            DAffine2::IDENTITY,
        )
        .is_some()
    });
    if editable_in_scene && state.begin_svg_path_point_edit() {
        host.navigation_invalidate();
        return true;
    }
    false
}

pub fn keyboard_enter(host: &mut impl SvgPathPointHost, line_break: bool) -> bool {
    !line_break
        && !host.navigation_input_active()
        && (host.navigation_state().svg_path_point_edit().is_some() || begin(host))
}

pub fn double_click(
    press: &CanvasPressResolve,
    blocked: bool,
    host: &mut impl SvgPathPointHost,
) -> bool {
    press.is_double && press.selected_svg_path_is_deepest && !blocked && begin(host)
}

/// Consume canvas presses inside vector edit so misses cannot resize,
/// drag, or drill into some other object. A press without motion selects a
/// point and reveals just its controls (no history step).
pub fn press(host: &mut impl NavigationHost, point: Point2D, viewport: (f32, f32)) -> bool {
    if host.navigation_state().svg_path_point_edit().is_none() {
        return false;
    }
    let (state, scene) = host.navigation_scene();
    if apply_press(state, scene, point, viewport) {
        host.navigation_invalidate();
        return true;
    }
    false
}

fn apply_press(
    state: &mut EditorState,
    scene: &LayoutScene,
    point: Point2D,
    viewport: (f32, f32),
) -> bool {
    let Some(edit) = state.svg_path_point_edit() else {
        return false;
    };
    if done_rect(state, viewport).is_some_and(|rect| rect.contains(point)) {
        state.finish_svg_path_point_edit();
        return true;
    }
    let Some(frame) = scene
        .active_page()
        .and_then(|page| path_frame(&page.children, edit.node_id.as_str(), DAffine2::IDENTITY))
    else {
        return state.finish_svg_path_point_edit();
    };
    let rect = path_rect(frame.node);
    let Some(projection) = edit.projection(rect) else {
        return true;
    };
    let cursor = canvas::canvas_doc_point_unclamped(state, point.x, point.y).as_dvec2();
    let local = frame.world.inverse().transform_point2(cursor);
    let zoom = f64::from(state.viewport.zoom.max(0.0001));
    let radius = 8.0 / zoom;
    let selected = edit
        .selected_anchor
        .and_then(|idx| edit.anchors().get(idx).copied());
    let target = edit
        .anchors()
        .iter()
        .copied()
        .enumerate()
        .map(|(n, pos)| (SvgPathControl::Anchor(n), pos))
        .chain(
            edit.selected_handles()
                .filter(|(_, handle)| Some(*handle) != selected),
        )
        .filter_map(|(target, pos)| {
            let distance = local.distance_squared(projection.point(pos));
            (distance <= radius * radius).then_some((target, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(target, _)| target);
    if let Some(control) = target {
        let _ = state.begin_svg_path_control_drag(
            control,
            cursor,
            rect,
            frame.world.matrix2,
            frame.own,
        );
    } else {
        state.clear_svg_path_point_selection();
    }
    true
}

fn done_rect(state: &EditorState, (w, h): (f32, f32)) -> Option<Rect> {
    state.svg_path_point_edit()?;
    let canvas = canvas::usable_canvas_rect(state, w, h);
    (canvas.size.x >= 120.0 && canvas.size.y >= 64.0).then(|| {
        Rect::xywh(
            canvas.origin.x + 0.5 * (canvas.size.x - 84.0),
            canvas.origin.y + 12.0,
            84.0,
            30.0,
        )
    })
}

pub fn paint_done(backend: &mut dyn RenderBackend, state: &EditorState, viewport: (f32, f32)) {
    let Some(rect) = done_rect(state, viewport) else {
        return;
    };
    let theme = super::editor_state_ext::theme_for(&state.editor_ui);
    super::panel_controls::paint_accent_button(
        &mut super::PaintCx { backend },
        &theme,
        super::panel_controls::ButtonSpec {
            rect,
            radius: 8.0,
            label: super::editor_state_ext::translate(&state.editor_ui, "code.done"),
            label_size: 12.0,
            hovered: false,
            pressed: false,
        },
    );
}
