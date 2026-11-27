//! The Layers-row Copy as popup. One projection owns paint, hit and a11y.

use super::super::layer_context_menu::{LayerContextAction, LayerContextMenu};
use super::super::{editor_menu_popup::MenuFrame, PaintCx, Widget};
use super::{higher_surface, layer_open, Effect};
use crate::{Point2D, Rect, RenderBackend};
use op_editor_core::editor_ui_state::editor_menus::{
    self as motion, CopyAsFormat, CopyAsPointer, MenuKind,
};
use op_editor_core::{EditorState, NodeId};

const WIDTH: f32 = 160.445;
const PAD: f32 = 4.0;
const ROW: f32 = 28.0;
const EDGE: f32 = 8.0;
const OFFSET: f32 = 4.0;
const PIVOT_OUTSET: f32 = 8.0;

#[derive(Clone, Copy)]
pub(super) struct CopyAsPopup {
    frame: MenuFrame,
    // The stationary gap belongs to the pointer path between both roots.
    cross: Rect,
    formats: &'static [CopyAsFormat],
}

impl CopyAsPopup {
    fn new(
        parent: &LayerContextMenu,
        opener: usize,
        size: (f32, f32),
        alpha: f32,
        formats: &'static [CopyAsFormat],
    ) -> Option<Self> {
        let (w, h) = size;
        let root = parent.rect();
        let opener = parent.row_rect(opener);
        let height = ROW * formats.len() as f32 + 2.0 * PAD;
        if h < height {
            return None;
        }
        let right = root.origin.x + root.size.x;
        let left_space = root.origin.x - OFFSET - EDGE;
        let right_space = w - EDGE - right - OFFSET;
        let flip = right_space < WIDTH && left_space > right_space;
        let width = WIDTH.min(if flip { left_space } else { right_space });
        if width <= 2.0 * PAD {
            return None;
        }
        let x = if flip {
            root.origin.x - OFFSET - width
        } else {
            right + OFFSET
        };
        let y = opener.origin.y.clamp(0.0, (h - EDGE - height).max(0.0));
        let rect = Rect::xywh(x, y, width, height);
        let (lo, hi) = if flip {
            (x + width, root.origin.x)
        } else {
            (right, x)
        };
        let top = y.min(opener.origin.y);
        let bottom = (y + height).max(opener.origin.y + opener.size.y);
        Some(Self {
            frame: MenuFrame {
                rect,
                pivot: Point2D::new(
                    if flip {
                        x + width + PIVOT_OUTSET
                    } else {
                        x - PIVOT_OUTSET
                    },
                    y,
                ),
                alpha,
            },
            cross: Rect::xywh(lo, top, (hi - lo).max(0.0), bottom - top),
            formats,
        })
    }

    pub(super) fn resolve(
        state: &EditorState,
        parent: &LayerContextMenu,
        size: (f32, f32),
        now: u64,
    ) -> Option<Self> {
        let ui = &state.editor_ui;
        let child = &ui.editor_menus.copy_as;
        (child.shown() && size.0 > 2.0 * EDGE).then_some(())?;
        Self::new(
            parent,
            parent.copy_opener()?,
            size,
            child.amount(now, ui.reduced_motion),
            formats(state),
        )
    }

    fn row(&self, index: usize) -> Rect {
        let rect = self.frame.rect;
        Rect::xywh(
            rect.origin.x + PAD,
            rect.origin.y + PAD + ROW * index as f32,
            rect.size.x - 2.0 * PAD,
            ROW,
        )
    }

    pub(super) fn bounds(&self) -> Rect {
        self.frame.project(self.frame.rect)
    }

    pub(super) fn items(&self) -> impl Iterator<Item = (CopyAsFormat, Rect)> + '_ {
        self.formats
            .iter()
            .copied()
            .enumerate()
            .map(|(i, format)| (format, self.frame.project(self.row(i))))
    }

    fn item_at(&self, point: Point2D) -> Option<CopyAsFormat> {
        self.items()
            .find_map(|(format, rect)| rect.contains(point).then_some(format))
    }

    fn paint(self, backend: &mut dyn RenderBackend, state: &EditorState) {
        let ui = &state.editor_ui;
        let theme =
            super::super::editor_menu_popup::palette(super::super::editor_state_ext::theme_for(ui));
        let rect = self.frame.rect;
        self.frame.paint(backend, |backend| {
            backend.fill_round_rect(rect, 8.0, theme.popover);
            backend.stroke_round_rect(rect, 8.0, theme.border, 1.0);
            for (i, &format) in self.formats.iter().enumerate() {
                let row = self.row(i);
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

pub(super) fn opener(state: &EditorState) -> Option<usize> {
    let menu = state.editor_ui.layer_context_menu.clone()?;
    LayerContextMenu::for_state(state, menu).copy_opener()
}

pub(super) fn open(state: &mut EditorState, row: usize, focus_item: bool, now: u64) {
    let focus = focus_item.then(|| formats(state)[0]);
    let ui = &mut state.editor_ui;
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
    let ui = &mut state.editor_ui;
    let mut changed = false;
    let pointer = if layer && !ui.editor_menus.closing(MenuKind::Layer) {
        let pointer = if let Some(child) = popup.filter(|c| c.bounds().contains(point)) {
            child
                .item_at(point)
                .map_or(CopyAsPointer::Child, CopyAsPointer::Item)
        } else if popup.is_some_and(|child| child.cross.contains(point)) {
            CopyAsPointer::Crossing
        } else if opener.is_some() && parent_hover == opener {
            CopyAsPointer::Opener
        } else {
            CopyAsPointer::Outside
        };
        changed |= ui.editor_menus.copy_as.pointer(pointer, now);
        if pointer == CopyAsPointer::Opener && ui.editor_menus.row_focus != opener {
            ui.editor_menus.row_focus = opener;
            changed = true;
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
    Some((over || pointer != CopyAsPointer::Outside, changed))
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
