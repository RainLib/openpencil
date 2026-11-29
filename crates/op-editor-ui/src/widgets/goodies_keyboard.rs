//! Shared Goodies keyboard ownership. Hosts still handle native text/IME
//! for the legacy search, generator and DESIGN.md fields.

use op_editor_core::{
    editor_ui_state::{AssetCenterFocus as Focus, AssetCenterTab, ShaderCatalogAction as Action},
    pen_shader_catalog, EditorState,
};

use super::goodies_catalog::{control, control_rect, enabled, TILES_PER_FAMILY};
use super::{SceneTemplateHit, SceneTemplatePanel};
use crate::widgets::scene_template_press_flow::{apply_scene_template_hit, focus_gallery_control};
use crate::Rect;

fn tab_order(state: &EditorState, panel: Rect) -> Vec<Focus> {
    let mut controls: Vec<_> = AssetCenterTab::ALL.into_iter().map(Focus::Tab).collect();
    if let Some(view) =
        SceneTemplatePanel::for_editor(state).filter(|view| view.tab() == AssetCenterTab::Shaders)
    {
        let layout = view.shader_layout(panel);
        let count = pen_shader_catalog::families().map_or(0, <[_]>::len) * TILES_PER_FAMILY;
        for entry in 0..count {
            let body = control(entry, None);
            if !control_rect(layout, body)
                .is_some_and(|rect| rect.size.x > 0.0 && rect.size.y > 0.0)
            {
                continue;
            }
            controls.push(Focus::ShaderCatalog(body));
            controls.extend(Action::ALL.into_iter().filter_map(|action| {
                let button = control(entry, Some(action));
                (enabled(state, button) && control_rect(layout, button).is_some())
                    .then_some(Focus::ShaderCatalog(button))
            }));
        }
    }
    controls.push(Focus::Close);
    controls
}

fn cycle_index<T: PartialEq>(items: &[T], current: T, reverse: bool) -> usize {
    match items.iter().position(|i| *i == current) {
        Some(i) if reverse => (i + items.len() - 1) % items.len(),
        Some(i) => (i + 1) % items.len(),
        None if reverse => items.len() - 1,
        None => 0,
    }
}

pub(crate) fn activate(
    state: &mut EditorState,
    focus: Focus,
    viewport: (f32, f32),
    now_ms: u64,
) -> bool {
    let hit = match focus {
        Focus::Close => SceneTemplateHit::Close,
        Focus::Tab(tab) => SceneTemplateHit::SelectTab(tab),
        Focus::ShaderCatalog(c) => SceneTemplateHit::ShaderCatalog(c),
        _ => return false,
    };
    apply_scene_template_hit(state, hit, viewport, now_ms)
}

pub(crate) fn set_focus(state: &mut EditorState, focus: Focus, panel: Rect) -> bool {
    let mut scrolled = false;
    if let Focus::ShaderCatalog(c) = focus {
        let Some(view) = SceneTemplatePanel::for_editor(state)
            .filter(|view| view.tab() == AssetCenterTab::Shaders)
        else {
            return false;
        };
        let layout = view.shader_layout(panel);
        let Some(bounds) = control_rect(layout, c) else {
            return false;
        };
        let offset = layout.scroll_to_reveal(bounds);
        let center = &mut state.editor_ui.scene_template_center;
        scrolled = (offset != center.scroll.offset) | center.hover.take().is_some();
        center.scroll.offset = offset;
    }
    focus_gallery_control(state, focus) | scrolled
}

/// None means the existing editor/platform text route should proceed.
/// Goodies itself owns all non-text keys while the modal is open.
pub(crate) fn route(
    state: &mut EditorState,
    key: &str,
    (modified, shift, alt): (bool, bool, bool),
    width: f32,
    height: f32,
    now_ms: u64,
) -> Option<bool> {
    let panel =
        crate::widgets::host_overlay_geometry::scene_template_panel_rect(state, width, height)?;
    let center = &state.editor_ui.scene_template_center;
    if key == "Escape" && !modified {
        return Some(state.editor_ui.escape_scene_template_center());
    }
    if center.import.open || (center.input_active() && key != "Tab") {
        return None;
    }
    if !modified && !alt {
        if key == "Tab" {
            let targets = tab_order(state, panel);
            let target = targets[cycle_index(&targets, center.chrome_focus, shift)];
            set_focus(state, target, panel);
            return Some(true);
        }
        if let Focus::Tab(tab) = center.chrome_focus {
            if matches!(key, "ArrowLeft" | "ArrowRight") {
                let next =
                    AssetCenterTab::ALL[cycle_index(&AssetCenterTab::ALL, tab, key == "ArrowLeft")];
                activate(state, Focus::Tab(next), (width, height), now_ms);
                return Some(true);
            }
        }
        if matches!(key, "Enter" | " ") {
            let target = center.chrome_focus;
            if target == Focus::Trigger {
                set_focus(state, Focus::Tab(center.tab), panel);
            } else {
                activate(state, target, (width, height), now_ms);
            }
            return Some(true);
        }
    }
    // Key ownership is independent of whether it changed state. In
    // particular Delete, pan and history shortcuts must not hit the canvas.
    Some(true)
}
