//! Shared Goodies keyboard ownership. Hosts still handle native text/IME
//! for the legacy search, generator and DESIGN.md fields.

use op_editor_core::{
    editor_ui_state::{AssetCenterFocus as Focus, AssetCenterTab},
    EditorState,
};

use super::{goodies_shader_effect as ascii, goodies_shaders, SceneTemplateHit, SceneTemplatePanel};
use crate::widgets::scene_template_press_flow::{apply_scene_template_hit, focus_gallery_control};
use crate::Rect;

impl SceneTemplatePanel<'_> {
    pub(crate) fn goodies_controls(&self, panel: Rect) -> Vec<(Focus, Rect)> {
        let mut controls: Vec<_> = self
            .tab_chip_rects(panel)
            .into_iter()
            .map(|(rect, tab)| (Focus::Tab(tab), rect))
            .collect();
        if self.tab() == AssetCenterTab::Shaders {
            let gallery = self.shader_layout(panel);
            controls.extend(
                gallery
                    .categories
                    .iter()
                    .map(|&(rect, kind)| (Focus::Category(kind), rect)),
            );
            if goodies_shaders::action_for(self.state).is_some() {
                controls.extend(
                    gallery
                        .cards
                        .iter()
                        .filter(|card| card.index != goodies_shaders::ASCII)
                        .map(|card| (Focus::AddShader(card.index), card.action())),
                );
            }
            if let Some(preview) = gallery.ascii_preview() {
                let menu = ascii::Menu::new(self.state, preview, panel.size.x);
                if menu.controls().next().is_some() {
                    controls.push((Focus::AsciiPreview, preview));
                    controls.extend(menu.controls());
                }
            }
        }
        controls.push((Focus::Close, self.close_rect_for(panel)));
        controls
    }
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
        Focus::Category(category) => SceneTemplateHit::SelectShaderCategory(category),
        Focus::AddShader(index) => SceneTemplateHit::ActivateShader(index),
        Focus::AsciiPreview => SceneTemplateHit::FocusAsciiPreview,
        Focus::AsciiExample => SceneTemplateHit::InsertAsciiExample,
        Focus::AsciiEffect => SceneTemplateHit::ApplyAsciiEffect,
        _ => return false,
    };
    apply_scene_template_hit(state, hit, viewport, now_ms)
}

pub(crate) fn set_focus(state: &mut EditorState, focus: Focus, panel: Rect) -> bool {
    let mut scrolled = false;
    if matches!(focus, Focus::AddShader(_)) || ascii::is_focus(focus) {
        if let Some(view) = SceneTemplatePanel::for_editor(state) {
            let layout = view.shader_layout(panel);
            let bounds = if let Focus::AddShader(index) = focus {
                layout
                    .cards
                    .iter()
                    .find(|c| c.index == index)
                    .map(|card| card.action())
            } else {
                layout.ascii_preview()
            };
            if let Some(action) = bounds {
                let top = layout.viewport.origin.y;
                let visible_bottom = top + layout.viewport.size.y;
                let bottom = action.origin.y + action.size.y;
                let shift = if action.origin.y < top {
                    action.origin.y - top
                } else {
                    (bottom - visible_bottom).max(0.0)
                };
                let offset = (layout.offset + shift).clamp(0.0, layout.max_scroll);
                let scroll = &mut state.editor_ui.scene_template_center.scroll.offset;
                scrolled = offset != *scroll;
                *scroll = offset;
            }
        }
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
            let view = SceneTemplatePanel::for_editor(state)?;
            let targets: Vec<_> = view
                .goodies_controls(panel)
                .into_iter()
                .map(|(target, _)| target)
                .collect();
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
