//! Route visible Inspector, then status chrome with the same precedence
//! in Web and desktop. Higher-priority menus run before this tier.

use super::super::host_overlay_geometry::{status_bar_zoom, zoom_to_fit};
use super::super::{press_flow::PropertyOverlayPress, property_panel_inner_shadow as shader};
use super::{nav, Action, NavigationHost, Outcome, View};
use crate::{Point2D, Rect};

pub(super) fn browser_enter(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    modifiers: (bool, bool, bool),
    now: u64,
) -> bool {
    if key != "Enter" || modifiers != (false, false, false) {
        return false;
    }
    let state = host.navigation_state();
    if super::super::browser_canvas::covered(state) {
        return false;
    }
    if op_editor_core::browser_layer::request_inline_preview(state)
        || state.begin_canvas_browser_entry(now)
    {
        host.navigation_invalidate();
        return true;
    }
    false
}

pub(super) fn finish_file_menu_key(
    host: &mut (impl NavigationHost + ?Sized),
    action: super::FileMenuKey,
) -> bool {
    if let super::FileMenuKey::Run(choice) = action {
        super::file_menu::close(&mut host.navigation_state().editor_ui, false);
        host.navigation_file_choice(choice);
    }
    host.navigation_invalidate();
    true
}

pub(super) fn finish_navigation(
    host: &mut (impl NavigationHost + ?Sized),
    outcome: Outcome,
    w: f32,
    h: f32,
) -> Option<bool> {
    use op_editor_core::browser_layer as browser;
    let (_, _, now) = host.navigation_metrics();
    match outcome {
        Outcome::Ignored => return None,
        Outcome::DeferText => return Some(false),
        Outcome::Handled => {}
        Outcome::Run(action) => match action {
            Action::Toolbar(button) => host.navigation_toolbar(button),
            Action::Tool(tool) => host.navigation_tool(tool),
            Action::Dashboard => {
                super::super::dashboard::open(host.navigation_state(), now);
            }
            Action::Duplicate => host.navigation_duplicate(),
            Action::Delete => host.navigation_delete(),
            Action::MotionTimeline => host.navigation_state().toggle_motion_timeline(),
            Action::PresentBrowser => browser::request_presentation(host.navigation_state()),
            Action::PreviewBrowserInline => {
                host.navigation_blur();
                browser::request_inline_preview(host.navigation_state());
            }
            Action::OpenBrowserSidebar => {
                host.navigation_blur();
                browser::request_sidebar_for_selected(host.navigation_state());
            }
            Action::EditBrowser(field) => {
                host.navigation_blur();
                host.navigation_state().begin_browser_edit(field, now);
            }
            Action::ZoomPercent(percent) => {
                nav::zoom_percent(host.navigation_state(), percent, w, h)
            }
            Action::ZoomStep(increase) => status_bar_zoom(host.navigation_state(), increase, w, h),
            Action::ZoomFit | Action::ZoomSelection | Action::SelectLayer(_) => {
                let (state, scene) = host.navigation_scene();
                match action {
                    Action::ZoomFit => nav::zoom_fit(state, scene, w, h),
                    Action::ZoomSelection => nav::zoom_selection(state, scene, w, h),
                    Action::SelectLayer(id) => nav::select_result(state, scene, id, w, h),
                    _ => unreachable!(),
                }
            }
        },
    }
    host.navigation_invalidate();
    Some(true)
}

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
