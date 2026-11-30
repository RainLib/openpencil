//! On-screen rects for the floating overlays — dropdowns anchored to
//! the TopBar / toolbar, and the three draggable floating panels — plus
//! the StatusBar's two zoom actions.
//!
//! Both hosts carried byte-identical copies in
//! `widget_host/overlay_rects.rs` (native) and
//! `widget_host/{overlay_rects,geometry}.rs` (web). Every entry here is
//! pure over `EditorState` (plus the layout scene, for zoom-to-fit), so
//! it lives here; the hosts keep only the `mark_dirty` / scene-refresh
//! glue and the genuinely platform-shaped rects (the native Git panel,
//! the File menu's traffic-light-aware anchor).
//!
//! Paint and event-time hit-testing MUST read the same answer from these
//! — a dropdown whose painted rect and hit rect disagree eats clicks on
//! its own edge.

use op_editor_core::{viewport::ZoomRange, EditorState};

use crate::layout_scene::LayoutScene;
use crate::widgets::host_canvas_geometry::{canvas_origin, usable_canvas_rect};
use crate::widgets::{
    ExportQuickMenu, ImportMenu, LocalePicker, ShapePicker, Toolbar, TopBar,
    COMPONENT_BROWSER_PANEL_H, COMPONENT_BROWSER_PANEL_W, DESIGN_MD_PANEL_H, DESIGN_MD_PANEL_W,
    ICON_PICKER_PANEL_H, ICON_PICKER_PANEL_W, IMPORT_MENU_WIDTH, LOCALE_PICKER_WIDTH,
    PROMPT_CENTER_MIN_H, PROMPT_CENTER_MIN_W, PROMPT_CENTER_VIEWPORT_H_RATIO,
    PROMPT_CENTER_VIEWPORT_W_RATIO, SCENE_TEMPLATE_GALLERY_INSET, SHAPE_PICKER_WIDTH,
    TOP_BAR_HEIGHT,
};
use crate::{Point2D, Rect};

/// The full-width TopBar rect — the anchor frame every TopBar-hosted
/// dropdown measures its button from.
pub fn top_bar_rect(viewport_w: f32) -> Rect {
    super::editor_workspace::top_bar_rect(viewport_w)
}

/// Step the professional camera to a fixed stop around its working centre.
/// Other surfaces keep their existing proportional step.
pub fn status_bar_zoom(state: &mut EditorState, zoom_in: bool, viewport_w: f32, viewport_h: f32) {
    let center = super::editor_camera::centre(state, viewport_w, viewport_h);
    if state.canvas_zoom_range() == ZoomRange::PROFESSIONAL {
        let next = state.viewport.professional_zoom_stop(zoom_in);
        state.editor_ui.slide_camera = None;
        state
            .viewport
            .zoom_to_at(center, next, ZoomRange::PROFESSIONAL);
    } else {
        const STEP: f32 = 120.0;
        state
            .viewport
            .zoom_at(center, if zoom_in { STEP } else { -STEP });
    }
}

/// Zoom + pan so the active page's content is framed within the canvas
/// region (the StatusBar's search action). No-op for an empty page.
/// Callers refresh the scene first and `mark_dirty` after.
pub fn zoom_to_fit(state: &mut EditorState, scene: &LayoutScene, viewport_w: f32, viewport_h: f32) {
    if let Some(content) = scene.content_bounds() {
        let fit = super::missing_fonts_notice::fit_canvas_rect(state, viewport_w, viewport_h);
        state
            .viewport
            .fit_to_with_max_zoom(content, fit.size.x, fit.size.y, 64.0, 1.0);
        let (x, y) = canvas_origin(state);
        state.viewport.pan(fit.origin.x - x, fit.origin.y - y);
    }
}

/// Zoom + pan so ONE node fills the canvas region — the slides rail's
/// click-to-navigate. Returns whether the camera moved.
///
/// Same `fit_to_with_max_zoom` the StatusBar's search action uses, so a
/// slide is framed by exactly the math a whole page is; only the content
/// rect differs. Camera-only: nothing here touches the document, so
/// navigating a deck never lands on the undo stack.
pub fn zoom_to_fit_node(
    state: &mut EditorState,
    scene: &LayoutScene,
    node_id: &str,
    viewport_w: f32,
    viewport_h: f32,
) -> bool {
    let Some(bounds) = scene
        .active_page()
        .and_then(|page| page.find(node_id))
        .map(|node| node.aggregate_bounds())
    else {
        return false;
    };
    let fit = super::missing_fonts_notice::fit_canvas_rect(state, viewport_w, viewport_h);
    let before = state.viewport;
    state
        .viewport
        .fit_to_with_max_zoom(bounds, fit.size.x, fit.size.y, 48.0, 1.0);
    let (x, y) = canvas_origin(state);
    state.viewport.pan(fit.origin.x - x, fit.origin.y - y);
    state.viewport != before
}

/// Shape-picker dropdown rect — anchored to the right of the toolbar's
/// shape slot, clamped so it never overhangs the canvas right edge.
pub fn shape_picker_rect(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Rect {
    // Mobile: anchored above the dock's Shape slot, centered.
    if state.editor_ui.touch_chrome() {
        let dock = super::host_canvas_geometry::touch_dock_rect(state, viewport_w, viewport_h);
        if state.editor_ui.native_touch_dock {
            let height = ShapePicker::panel_height();
            let top = super::host_canvas_geometry::touch_app_bar_height(state);
            return Rect::xywh(
                (viewport_w - SHAPE_PICKER_WIDTH - 12.0).max(4.0),
                ((viewport_h - height) * 0.5).max(top),
                SHAPE_PICKER_WIDTH,
                height,
            );
        }
        let x = ((viewport_w - SHAPE_PICKER_WIDTH) / 2.0).max(4.0);
        return Rect {
            origin: Point2D::new(x, dock.origin.y - ShapePicker::panel_height() - 8.0),
            size: Point2D::new(SHAPE_PICKER_WIDTH, ShapePicker::panel_height()),
        };
    }
    rail_popup(state, viewport_w, viewport_h).0
}

fn rail_popup(state: &EditorState, w: f32, h: f32) -> (Rect, Point2D) {
    use super::shape_picker::PRIMITIVES_WIDTH;
    let rail = super::host_canvas_geometry::toolbar_rect_for(state, w, h);
    let chevron = Toolbar::for_editor(state).primitives_disclosure_rect(rail);
    rail_popup_from_disclosure(
        rail,
        chevron,
        w,
        h,
        PRIMITIVES_WIDTH,
        ShapePicker::rail_height(),
    )
}

pub(super) fn rail_popup_from_disclosure(
    rail: Rect,
    chevron: Rect,
    w: f32,
    h: f32,
    width: f32,
    height: f32,
) -> (Rect, Point2D) {
    let width = width.min((w - 8.0).max(1.0));
    let height = height.min((h - 12.0).max(1.0));
    let right = rail.origin.x + rail.size.x + 6.0;
    let left = rail.origin.x - width - 6.0;
    let flip = right + width > w - 4.0 && left >= 4.0;
    let x = if flip { left } else { right }.clamp(4.0, (w - width - 4.0).max(4.0));
    let y = chevron.origin.y.clamp(4.0, (h - height - 8.0).max(4.0));
    let pivot_x = chevron.origin.x + if flip { 0.0 } else { chevron.size.x };
    (Rect::xywh(x, y, width, height), Point2D::new(pivot_x, y))
}

pub fn shape_picker_frame(
    state: &EditorState,
    w: f32,
    h: f32,
    now: u64,
) -> super::editor_menu_popup::MenuFrame {
    use op_editor_core::editor_ui_state::editor_menus::MenuKind;
    let ui = &state.editor_ui;
    let (rect, pivot) = if ui.touch_chrome() {
        let rect = shape_picker_rect(state, w, h);
        (rect, rect.origin)
    } else {
        rail_popup(state, w, h)
    };
    super::editor_menu_popup::MenuFrame {
        rect,
        pivot,
        alpha: ui
            .editor_menus
            .amount(MenuKind::Primitives, now, ui.reduced_motion),
    }
}

/// `(anchor, viewport)` for the top-bar import dropdown, so both chromes
/// clamp the popup identically.
pub fn import_menu_anchor(state: &EditorState, viewport_w: f32, viewport_h: f32) -> (Rect, Rect) {
    let button = TopBar::for_editor(state).import_button_rect(top_bar_rect(viewport_w));
    let anchor = Rect {
        origin: button.origin,
        size: Point2D::new(IMPORT_MENU_WIDTH, button.size.y),
    };
    let viewport = Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(viewport_w, viewport_h),
    };
    (anchor, viewport)
}

/// Painted bounds of the import dropdown. The overlay predicates need
/// the popup rect, not just its anchor — otherwise the part of the menu
/// hanging over the layer panel is treated as panel chrome, which
/// swallowed hover on the menu's left edge.
pub fn import_menu_rect(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Rect {
    let (anchor, viewport) = import_menu_anchor(state, viewport_w, viewport_h);
    ImportMenu::for_editor_ui(&state.editor_ui).popup_rect(anchor, viewport)
}

/// Close the import dropdown and clear its hover row (both the legacy
/// `import_menu_open` flag and the panel's own `open`, which must not
/// disagree).
pub fn close_import_menu(state: &mut EditorState) {
    state.editor_ui.import_menu_open = false;
    state.editor_ui.import_menu.open = false;
    state.editor_ui.import_menu.hover = None;
}

/// Locale-picker dropdown rect, centred under the visible globe button.
pub fn locale_picker_rect(state: &EditorState, viewport_w: f32) -> Rect {
    let ui = &state.editor_ui;
    let globe = if ui.home.visible {
        super::home_surface::layout::language_button_rect(viewport_w, ui.compact_layout())
    } else if super::top_bar_commands::desktop_style(ui) {
        super::touch_overlay_geometry::account_anchor(state, viewport_w)
    } else {
        TopBar::for_editor(state).globe_rect(top_bar_rect(viewport_w))
    };
    let max_x = (viewport_w - LOCALE_PICKER_WIDTH - 8.0).max(8.0);
    let x = (globe.origin.x + globe.size.x / 2.0 - LOCALE_PICKER_WIDTH / 2.0).clamp(8.0, max_x);
    Rect {
        origin: Point2D::new(x, globe.origin.y + globe.size.y + 6.0),
        size: Point2D::new(LOCALE_PICKER_WIDTH, LocalePicker::panel_height()),
    }
}

/// Export options hang from the desktop account trigger or the legacy
/// download button, right-aligned and clamped to the viewport.
pub fn export_quick_menu_rect(state: &EditorState, viewport_w: f32) -> Rect {
    let anchor = if super::top_bar_commands::desktop_style(&state.editor_ui) {
        super::touch_overlay_geometry::account_anchor(state, viewport_w)
    } else {
        TopBar::for_editor(state).export_button_rect(top_bar_rect(viewport_w))
    };
    ExportQuickMenu::for_editor_ui(&state.editor_ui).rect_at(anchor, viewport_w)
}

/// Placement shared by all three draggable floating panels: centred on
/// first open, then the stored top-left clamped so at least the header
/// bar (80 × 40 px of it) stays reachable after a viewport resize.
pub fn floating_panel_rect(
    pos: Option<(f32, f32)>,
    panel_w: f32,
    panel_h: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> Rect {
    let (px, py) = pos.unwrap_or_else(|| {
        (
            ((viewport_w - panel_w) / 2.0).max(0.0),
            ((viewport_h - panel_h) / 2.0).max(0.0),
        )
    });
    Rect {
        origin: Point2D::new(
            px.clamp(0.0, (viewport_w - 80.0).max(0.0)),
            py.clamp(0.0, (viewport_h - 40.0).max(0.0)),
        ),
        size: Point2D::new(panel_w, panel_h),
    }
}

/// Floating Design-MD panel rect — `None` when the panel is closed.
pub fn design_md_panel_rect(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
    let ui = &state.editor_ui;
    if !ui.design_md_panel.open {
        return None;
    }
    Some(floating_panel_rect(
        ui.design_md_panel.pos,
        DESIGN_MD_PANEL_W,
        DESIGN_MD_PANEL_H,
        viewport_w,
        viewport_h,
    ))
}

/// Floating Component-Browser panel rect — `None` when closed.
pub fn component_browser_panel_rect(
    state: &EditorState,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<Rect> {
    let ui = &state.editor_ui;
    if !ui.component_browser_open {
        return None;
    }
    Some(floating_panel_rect(
        ui.component_browser_pos,
        COMPONENT_BROWSER_PANEL_W,
        COMPONENT_BROWSER_PANEL_H,
        viewport_w,
        viewport_h,
    ))
}

/// Prompt Center rect — a fraction of the viewport, centred horizontally
/// within the live canvas region so open side rails do not visually displace
/// it, and vertically within the band below the top bar.
///
/// It has no intrinsic size. Like the Asset Center it is a gallery: the
/// bigger the window, the bigger the previews, because everything inside it
/// derives from this rect. It used to be a 720x520 box, which on a 1800 px
/// window left a fifth of the screen showing under two rows of cards.
///
/// The ratios ([`PROMPT_CENTER_VIEWPORT_W_RATIO`] /
/// [`PROMPT_CENTER_VIEWPORT_H_RATIO`]) supply the margin, and the floors
/// ([`PROMPT_CENTER_MIN_W`] / [`PROMPT_CENTER_MIN_H`]) keep a small window
/// usable — each floor is itself clamped to what the viewport has, so a
/// window smaller than the floor yields a full-bleed panel rather than one
/// hanging off the edge. Height is measured against the space below the top
/// bar rather than the whole viewport, so the panel is centred in the room it
/// actually has instead of being clamped up under the chrome.
pub fn prompt_center_panel_rect(
    state: &EditorState,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<Rect> {
    if !state.editor_ui.prompt_center.open {
        return None;
    }
    let canvas = usable_canvas_rect(state, viewport_w, viewport_h);
    let viewport_w = viewport_w.max(0.0);
    let viewport_h = viewport_h.max(0.0);
    let available_h = (viewport_h - TOP_BAR_HEIGHT).max(0.0);
    let panel_w =
        (viewport_w * PROMPT_CENTER_VIEWPORT_W_RATIO).max(PROMPT_CENTER_MIN_W.min(viewport_w));
    let panel_h =
        (available_h * PROMPT_CENTER_VIEWPORT_H_RATIO).max(PROMPT_CENTER_MIN_H.min(available_h));
    let x = canvas.origin.x + (canvas.size.x - panel_w) / 2.0;
    let y = viewport_h - available_h + (available_h - panel_h) / 2.0;
    Some(Rect {
        origin: Point2D::new(
            x.clamp(0.0, (viewport_w - panel_w).max(0.0)),
            y.clamp(0.0, (viewport_h - panel_h).max(0.0)),
        ),
        size: Point2D::new(panel_w, panel_h),
    })
}

/// Asset Center rect — inset by [`SCENE_TEMPLATE_GALLERY_INSET`] from the
/// usable host viewport. Desktop keeps the persistent top bar clear; touch
/// hosts hand the gallery the full safe-area-adjusted viewport because their
/// desktop top bar is not painted.
///
/// Unlike the Prompt Center it has no intrinsic size. It is a gallery: the
/// bigger the window, the bigger the previews, because everything inside
/// derives from this rect rather than from a pair of width/height constants.
///
/// Horizontally it spans the viewport rather than the canvas region — the
/// same span as its scrim. Centring inside the canvas region put the gallery
/// visibly right of centre whenever the left rail was open, because the rail's
/// width came off one side only. It overlaps both rails, which is what a
/// full-window gallery is meant to do; the scrim already swallows every press
/// that reaches them.
///
/// Horizontally the small-window inset caps at an eighth of the shorter
/// axis. The desktop vertical margin caps at one fifth of the height so
/// compact windows and touch hosts keep a usable gallery.
pub fn scene_template_panel_rect(
    state: &EditorState,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<Rect> {
    if !state.editor_ui.scene_template_center.open {
        return None;
    }
    let (w, h) = (viewport_w.max(0.0), viewport_h.max(0.0));
    let inset = SCENE_TEMPLATE_GALLERY_INSET.min(w / 8.0).min(h / 8.0);
    let y = if state.editor_ui.touch_chrome() {
        inset
    } else {
        66.0_f32.min(h / 5.0)
    };
    Some(Rect::xywh(inset, y, w - inset * 2.0, h - y * 2.0))
}

/// The dimming layer painted under the Asset Center gallery — the whole
/// viewport, chrome included.
///
/// It covers more than the panel's own canvas region on purpose: dimming only
/// the canvas would leave the top bar and rails at full brightness around a
/// darkened middle, which reads as a popup on a lit page rather than as an
/// editor that stepped back. A press anywhere on it dismisses the gallery.
pub fn scene_template_scrim_rect(
    state: &EditorState,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<Rect> {
    if !state.editor_ui.scene_template_center.open {
        return None;
    }
    Some(Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(viewport_w.max(0.0), viewport_h.max(0.0)),
    })
}

/// Floating Icon-picker panel rect — `None` when closed.
pub fn icon_picker_panel_rect(
    state: &EditorState,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<Rect> {
    let ui = &state.editor_ui;
    if !ui.icon_picker.open {
        return None;
    }
    Some(floating_panel_rect(
        ui.icon_picker_panel_pos,
        ICON_PICKER_PANEL_W,
        ICON_PICKER_PANEL_H,
        viewport_w,
        viewport_h,
    ))
}

#[cfg(test)]
#[path = "host_overlay_geometry_tests.rs"]
mod host_overlay_geometry_tests;
