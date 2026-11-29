//! A press on a component origin owns the pointer until release or cancellation.

use op_editor_core::editor_ui_state::left_assets::{ComponentOrigin, LeftAssetPress};
use op_editor_core::editor_ui_state::slides_panel_state::SlidesReorderScope;
use op_editor_core::{
    CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabUnsupportedFeature,
    EditorState, LeftPanelTab,
};

use super::{available, host_canvas_geometry, Panel};
use crate::widgets::{
    draw_icon, editor_navigation_host::NavigationHost, editor_state_ext, AlignToolbar, Icon,
};
use crate::{Point2D, Rect, RenderBackend};

const SLOP_PX: f32 = 4.0;

fn current(state: &EditorState, scope: SlidesReorderScope, now: u64) -> bool {
    scope == SlidesReorderScope::current(state)
        && state.editor_ui.slides_panel.tab == LeftPanelTab::Components
        && !state.editor_ui.figma_import_in_progress
        && available(state, now)
}

/// `Some` consumes this move even in chrome or outside the canvas. Neither the
/// gesture nor its cue needs a document revision, a scene rebuild or a camera update.
pub fn track_component_placement(
    host: &mut (impl NavigationHost + ?Sized),
    point: Point2D,
) -> Option<bool> {
    let (_, _, now) = host.navigation_metrics();
    let epoch = host.navigation_document_epoch();
    let state = host.navigation_state();
    let press = state.editor_ui.left_assets.pressed.as_ref()?;
    let drag = press.component.as_ref()?;
    if drag.document_epoch != epoch || !current(state, press.scope, now) {
        return Some(state.editor_ui.left_assets.cancel_component_placement());
    }
    let drag = state
        .editor_ui
        .left_assets
        .pressed
        .as_mut()?
        .component
        .as_mut()?;
    let previous = std::mem::replace(&mut drag.point, point);
    drag.dragging |= (point - drag.press_point).length_squared() > SLOP_PX * SLOP_PX;
    Some(drag.dragging && point != previous)
}

#[inline(never)]
fn drop_center(
    host: &(impl NavigationHost + ?Sized),
    origin: &ComponentOrigin,
    point: Point2D,
    (w, h): (f32, f32),
) -> Option<Point2D> {
    let (state, _) = host.navigation_cached_scene();
    let center = host_canvas_geometry::canvas_doc_point(state, point.x, point.y, w, h)?;
    if !center.x.is_finite()
        || !center.y.is_finite()
        || !origin.is_available(state)
        || host.navigation_component_drop_covered(point, w, h)
        || AlignToolbar::for_canvas_region(
            host_canvas_geometry::usable_canvas_rect(state, w, h),
            state,
        )
        .is_some_and(|toolbar| toolbar.rect().contains(point))
        || state
            .gate_document_action(
                CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                    CollabUnsupportedFeature::Components,
                )),
                CollabEditSource::User,
            )
            .is_err()
    {
        return None;
    }
    Some(center)
}

/// A tap on an on-page set places its default member just to the right of
/// the authored variants. Cross-page and off-screen insertions stay on screen.
pub(super) fn tap(
    host: &mut (impl NavigationHost + ?Sized),
    origin: &ComponentOrigin,
    w: f32,
    h: f32,
) {
    let (state, scene) = host.navigation_cached_scene();
    let next_to_set = || {
        let ComponentOrigin::VariantSet(id) = origin else {
            return None;
        };
        let page = scene.active_page()?;
        let group = page.find(id.as_str())?.visual_bounds();
        let target = ComponentOrigin::variant_target(state, id)?;
        let size = page.find(target.as_str())?.bounds.size;
        let point = group.origin + Point2D::new(group.size.x + 60.0, -20.0) + size * 0.5;
        let screen = super::super::comment_pins::doc_to_screen(state, point);
        host_canvas_geometry::over_canvas(state, screen.x, screen.y, w, h).then_some(point)
    };
    let center =
        next_to_set().unwrap_or_else(|| host_canvas_geometry::canvas_centre_doc_point(state, w, h));
    host.navigation_insert_component_ref(origin, center);
}

/// The only write is the existing linked insertion, whether a tap or a drop.
pub(super) fn finish_component_placement(
    host: &mut (impl NavigationHost + ?Sized),
    press: LeftAssetPress,
    (w, h): (f32, f32),
) -> bool {
    let Some(drag) = press.component else {
        return false;
    };
    let (_, _, now) = host.navigation_metrics();
    let epoch = host.navigation_document_epoch();
    let state = host.navigation_state();
    if drag.document_epoch != epoch || !current(state, press.scope, now) {
        state.editor_ui.left_assets.hover = None;
        return false;
    }
    if !drag.dragging && !host.navigation_component_drop_covered(drag.point, w, h) {
        let state = host.navigation_state();
        if Panel::resolve(state, w, h).is_some_and(|panel| panel.hit(drag.point) == Some(press.row))
        {
            tap(host, &drag.origin, w, h);
            return true;
        }
    }
    host.navigation_state().editor_ui.left_assets.hover = None;
    if drag.dragging {
        if let Some(center) = drop_center(host, &drag.origin, drag.point, (w, h)) {
            host.navigation_insert_component_ref(&drag.origin, center);
            return true;
        }
    }
    false
}

/// A screen-space aim marker, not a fake document node or an estimate of an
/// auto-sized instance's bounds. It only appears where release can place a Ref.
pub fn paint_drop_target(
    host: &(impl NavigationHost + ?Sized),
    backend: &mut dyn RenderBackend,
    w: f32,
    h: f32,
) {
    let (_, _, now) = host.navigation_metrics();
    let (state, _) = host.navigation_cached_scene();
    let Some(press) = state.editor_ui.left_assets.pressed.as_ref() else {
        return;
    };
    let Some(drag) = press.component.as_ref().filter(|drag| drag.dragging) else {
        return;
    };
    if drag.document_epoch != host.navigation_document_epoch()
        || !current(state, press.scope, now)
        || drop_center(host, &drag.origin, drag.point, (w, h)).is_none()
    {
        return;
    }
    let theme = editor_state_ext::theme_for(&state.editor_ui);
    let target = Rect::xywh(drag.point.x - 11.0, drag.point.y - 11.0, 22.0, 22.0);
    backend.save();
    backend.clip_rect(host_canvas_geometry::usable_canvas_rect(state, w, h));
    backend.fill_round_rect(target, 5.0, theme.card);
    backend.stroke_round_rect(target, 5.0, theme.primary, 1.5);
    draw_icon(
        backend,
        Icon::Plus,
        drag.point - Point2D::splat(6.0),
        12.0,
        theme.primary,
        1.5,
    );
    backend.restore();
}
