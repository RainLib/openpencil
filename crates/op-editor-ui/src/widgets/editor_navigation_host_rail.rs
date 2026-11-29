//! Route visible Inspector, then status chrome with the same precedence
//! in Web and desktop. Higher-priority menus run before this tier.

use super::super::host_overlay_geometry::{status_bar_zoom, zoom_to_fit};
use super::super::{press_flow::PropertyOverlayPress, property_panel_inner_shadow as shader};
use super::{nav, NavigationHost, View};
use crate::{Point2D, Rect};

pub(super) fn press(
    host: &mut (impl NavigationHost + ?Sized),
    rect: Option<Rect>,
    point: Point2D,
    size: (f32, f32),
    shader_allowed: bool,
) -> bool {
    let (_, _, now) = host.navigation_metrics();
    if shader_allowed && shader::shader_covers_chrome(host.navigation_state(), size, point, now) {
        if let Some(press) = shader::press(host, size, point) {
            if let PropertyOverlayPress::Action(action) = press {
                host.navigation_property_action(action);
            }
            host.navigation_invalidate();
            return true;
        }
    }
    use op_editor_core::StatusBarButton::*;
    let Some(button) =
        super::super::StatusBar::press_editor(host.navigation_state(), rect, point, size)
    else {
        return false;
    };
    let (w, h) = size;
    match button {
        ZoomMenu if nav::available(host.navigation_state()) => {
            host.toggle_editor_navigation(View::Zoom)
        }
        ZoomMenu => {
            let (state, scene) = host.navigation_scene();
            zoom_to_fit(state, scene, w, h);
        }
        ZoomOut | ZoomIn => status_bar_zoom(host.navigation_state(), button == ZoomIn, w, h),
        Timeline => host.navigation_state().toggle_motion_timeline(),
    }
    host.navigation_invalidate();
    true
}
