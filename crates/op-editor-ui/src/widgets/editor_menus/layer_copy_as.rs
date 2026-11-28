//! The Layers-row Copy as popup. One projection owns paint, hit and a11y.

use super::super::layer_context_menu::{LayerContextAction, LayerContextMenu};
use super::super::{PaintCx, Widget};
use super::layer_submenu_geometry::LayerSubmenuGeometry;
use super::{higher_surface, layer_open, layer_tools, Effect};
use crate::{Point2D, Rect, RenderBackend};
use op_editor_core::editor_ui_state::editor_menus::{
    self as motion, CopyAsFormat, CopyAsPointer, MenuKind,
};
use op_editor_core::{EditorState, NodeId};

#[derive(Clone, Copy)]
pub(super) struct CopyAsPopup {
    geometry: LayerSubmenuGeometry,
    formats: &'static [CopyAsFormat],
}

impl CopyAsPopup {
    pub(super) fn resolve(
        state: &EditorState,
        parent: &LayerContextMenu,
        size: (f32, f32),
        now: u64,
    ) -> Option<Self> {
        let ui = &state.editor_ui;
        let child = &ui.editor_menus.copy_as;
        child.shown().then_some(())?;
        let formats = formats(state);
        let geometry = LayerSubmenuGeometry::new(
            parent.rect(),
            parent.row_rect(parent.copy_opener()?),
            size,
            child.amount(now, ui.reduced_motion),
            formats.len(),
        )?;
        Some(Self { geometry, formats })
    }

    pub(super) fn bounds(&self) -> Rect {
        self.geometry.bounds()
    }

    pub(super) fn items(&self) -> impl Iterator<Item = (CopyAsFormat, Rect)> + '_ {
        self.formats
            .iter()
            .copied()
            .enumerate()
            .map(|(i, format)| (format, self.geometry.frame.project(self.geometry.row(i))))
    }

    fn item_at(&self, point: Point2D) -> Option<CopyAsFormat> {
        self.geometry.item_at(point).map(|i| self.formats[i])
    }

    fn paint(self, backend: &mut dyn RenderBackend, state: &EditorState) {
        let ui = &state.editor_ui;
        let theme =
            super::super::editor_menu_popup::palette(super::super::editor_state_ext::theme_for(ui));
        let rect = self.geometry.frame.rect;
        self.geometry.frame.paint(backend, |backend| {
            backend.fill_round_rect(rect, 8.0, theme.popover);
            backend.stroke_round_rect(rect, 8.0, theme.border, 1.0);
            for (i, &format) in self.formats.iter().enumerate() {
                let row = self.geometry.row(i);
                let ink = if ui.editor_menus.copy_as.item_focused == Some(format) {
                    backend.fill_round_rect(row, 6.0, theme.primary);
                    theme.primary_foreground
                } else {
                    theme.foreground
                };
                let label = op_i18n::translate(ui.effective_locale(), label_key(format));
                let (size, max_width) = if format == CopyAsFormat::Tailwind {
                    // Keep the full format name at the reference width
                    // without moving the shared hit, gap or flip geometry.
                    let max_width = row.size.x - 12.0;
                    let full = super::super::text_metrics::measure_chrome(backend, label, 12.0);
                    let size = (12.0 * (max_width - 1.0) / full.max(1.0)).clamp(11.0, 12.0);
                    (size, max_width)
                } else {
                    (12.0, row.size.x - 16.0)
                };
                let label = super::super::ai_chat_panel_footer::fit_footer_label(
                    backend, label, size, max_width,
                );
                super::super::ai_chat_panel_controls::draw_label(
                    &mut PaintCx { backend },
                    &label,
                    size,
                    ink,
                    row.origin.x + 8.0,
                    row.origin.y + 18.0,
                );
            }
        });
    }
}

pub(super) fn label_key(format: CopyAsFormat) -> &'static str {
    match format {
        CopyAsFormat::Html => "layerMenu.copyAsHtml",
        CopyAsFormat::Tailwind => "layerMenu.copyAsTailwind",
        CopyAsFormat::Json => "layerMenu.copyAsJson",
        CopyAsFormat::Png => "layerMenu.copyAsPng",
        CopyAsFormat::Svg => "layerMenu.copyAsSvg",
    }
}

pub(super) fn formats(state: &EditorState) -> &'static [CopyAsFormat] {
    let menus = &state.editor_ui.editor_menus;
    use CopyAsFormat::{Html, Json, Png, Svg, Tailwind};
    if state.active_text_input().is_some() {
        return &[Svg];
    }
    match (menus.copy_as.html_available, menus.layer_png_copy_available) {
        (true, true) => &[Html, Tailwind, Json, Png, Svg],
        (true, false) => &[Html, Tailwind, Json, Svg],
        (false, true) => &[Json, Png, Svg],
        (false, false) => &[Json, Svg],
    }
}

pub(super) fn open(state: &mut EditorState, row: usize, focus_item: bool, now: u64) {
    let focus = focus_item.then(|| formats(state)[0]);
    let ui = &mut state.editor_ui;
    ui.editor_menus
        .context_settings
        .close(now, ui.reduced_motion);
    ui.editor_menus.layer_tools.close(now, ui.reduced_motion);
    ui.editor_menus.row_focus = Some(row);
    ui.editor_menus.copy_as.open(now, ui.reduced_motion, focus);
}

pub fn can_copy_layer_svg(state: &EditorState, id: &NodeId) -> bool {
    state.selection_count() == 1
        && state.is_selected(id)
        && op_editor_core::walkers::find_node(state.active_children(), id).is_some()
}

pub(super) fn effect(state: &EditorState, format: CopyAsFormat) -> Option<Effect> {
    let id = state.editor_ui.editor_menus.layer_row.clone()?;
    (formats(state).contains(&format) && can_copy_layer_svg(state, &id)).then_some(match format {
        CopyAsFormat::Png => Effect::CopyAsPng(id),
        _ => Effect::CopyAsText(format, id),
    })
}

fn can_deliver(state: &EditorState, id: &NodeId, now: u64) -> bool {
    let menus = &state.editor_ui.editor_menus;
    !higher_surface(state, now)
        && layer_open(state)
        && !menus.closing(MenuKind::Layer)
        && menus.copy_as.open
        && menus.layer_row.as_ref() == Some(id)
        && can_copy_layer_svg(state, id)
}

pub fn finish_layer_png_copy(state: &mut EditorState, id: &NodeId, now: u64) -> bool {
    if !can_deliver(state, id, now) || !formats(state).contains(&CopyAsFormat::Png) {
        return false;
    }
    motion::dismiss(&mut state.editor_ui, MenuKind::Layer, true, now);
    true
}

pub fn copy_layer_text(
    state: &mut EditorState,
    id: &NodeId,
    format: CopyAsFormat,
    now: u64,
) -> Option<String> {
    if !can_deliver(state, id, now) || !formats(state).contains(&format) {
        return None;
    }
    let text = match format {
        CopyAsFormat::Png => return None,
        CopyAsFormat::Json => state.selected_layer_json(id),
        CopyAsFormat::Html | CopyAsFormat::Tailwind => {
            let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(state);
            super::layer_copy_html::serialize(&scene, id, format == CopyAsFormat::Tailwind)
        }
        CopyAsFormat::Svg => {
            let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(state);
            crate::svg_export::serialize_node_svg(&scene, id.as_str()).ok()
        }
    };
    motion::dismiss(&mut state.editor_ui, MenuKind::Layer, true, now);
    if text.is_none() {
        state.editor_ui.show_toast(
            "dialog.exportErrorTitle",
            Vec::new(),
            op_editor_core::editor_toast::EditorToastLevel::Warn,
            now,
        );
    }
    text
}

pub fn paint_layer_menu(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    size: (f32, f32),
    now: u64,
) {
    if let Some(menu) = state.editor_ui.layer_context_menu.clone() {
        let parent = LayerContextMenu::for_state_at(state, menu, Some(now));
        parent.paint(&mut PaintCx { backend }, parent.rect());
        if !higher_surface(state, now) {
            if let Some(child) = CopyAsPopup::resolve(state, &parent, size, now) {
                child.paint(backend, state);
            }
            if let Some(child) = layer_tools::resolve(state, &parent, size, now) {
                layer_tools::paint(child, backend, state);
            }
            if let Some(child) = super::context_settings::resolve(state, &parent, size, now) {
                super::context_settings::paint(child, backend, state);
            }
        }
    }
}

/// Use the same geometry on both hosts while keeping the older canvas/page
/// menu hover identical when there's no Layers-row disclosure.
pub fn hover_layer_menu(
    state: &mut EditorState,
    point: Point2D,
    size: (f32, f32),
    now: u64,
) -> Option<(bool, bool)> {
    let menu = state.editor_ui.layer_context_menu.clone()?;
    let parent = LayerContextMenu::for_state_at(state, menu.clone(), Some(now));
    let parent_hover = parent.hovered_row_at(point);
    let over = parent.painted_rect().contains(point);
    let popup = CopyAsPopup::resolve(state, &parent, size, now);
    let opener = parent.copy_opener();
    let layer = layer_open(state) && !higher_surface(state, now);
    let settings = if layer {
        super::context_settings::hover(state, &parent, point, size, now)
    } else {
        (false, false)
    };
    let tools = if layer && !settings.0 {
        layer_tools::hover(state, &parent, point, size, now)
    } else {
        (false, false)
    };
    let ui = &mut state.editor_ui;
    let mut changed = tools.1 || settings.1;
    let pointer = if layer && !settings.0 && !ui.editor_menus.closing(MenuKind::Layer) {
        let pointer = if let Some(child) = popup.filter(|c| c.bounds().contains(point)) {
            child
                .item_at(point)
                .map_or(CopyAsPointer::Child, CopyAsPointer::Item)
        } else if popup.is_some_and(|child| child.geometry.cross.contains(point)) {
            CopyAsPointer::Crossing
        } else if opener.is_some() && parent_hover == opener {
            CopyAsPointer::Opener
        } else {
            CopyAsPointer::Outside
        };
        changed |= ui.editor_menus.copy_as.pointer(pointer, now);
        if let Some(row) = parent_hover.filter(|_| !tools.0 || pointer == CopyAsPointer::Opener) {
            let focused = parent
                .rows()
                .nth(row)
                .and_then(|(_, _, enabled)| enabled.then_some(row));
            if ui.editor_menus.row_focus != focused {
                ui.editor_menus.row_focus = focused;
                changed = true;
            }
        }
        pointer
    } else {
        CopyAsPointer::Outside
    };
    if let Some(current) = ui.layer_context_menu.as_mut() {
        if current.menu.hover != parent_hover {
            current.menu.hover = parent_hover;
            changed = true;
        }
    }
    Some((
        over || settings.0 || tools.0 || pointer != CopyAsPointer::Outside,
        changed,
    ))
}

pub fn press_copy_as(
    state: &mut EditorState,
    point: Point2D,
    size: (f32, f32),
    now: u64,
) -> Option<Effect> {
    if !layer_open(state)
        || higher_surface(state, now)
        || state.editor_ui.editor_menus.closing(MenuKind::Layer)
    {
        return None;
    }
    let menu = state.editor_ui.layer_context_menu.clone()?;
    let parent = LayerContextMenu::for_state_at(state, menu, Some(now));
    if let Some(effect) = super::context_settings::press(state, &parent, point, size, now) {
        return Some(effect);
    }
    if let Some(effect) = layer_tools::press(state, &parent, point, size, now) {
        return Some(effect);
    }
    if let Some(child) = CopyAsPopup::resolve(state, &parent, size, now) {
        if child.bounds().contains(point) {
            let action = child.item_at(point);
            return Some(if state.editor_ui.editor_menus.copy_as.open {
                action
                    .and_then(|format| effect(state, format))
                    .unwrap_or(Effect::Handled)
            } else {
                Effect::Handled
            });
        }
    }
    if parent.hit_test(point) == Some(LayerContextAction::CopyAs) {
        open(state, parent.copy_opener()?, false, now);
        return Some(Effect::Handled);
    }
    None
}
