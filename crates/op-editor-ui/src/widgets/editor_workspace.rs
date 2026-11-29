//! Shared professional-editor shell. All dimensions are logical pixels;
//! the web and native renderers only scale the completed frame for DPR.

use op_editor_core::{
    editor_ui_state::inspector_presentation::InspectorPresentation, EditorState, EmbedHost,
};

use super::host_canvas_geometry::motion_timeline_height;
use super::{AIChatPlaceholder, TOP_BAR_HEIGHT};
use crate::{Color, Rect, RenderBackend, Theme};

pub const INSET: f32 = 8.0;
pub const PANEL_RADIUS: f32 = 20.0;
pub const INSPECTOR_RADIUS: f32 = 14.0;
const SIDEBAR_TOP_GAP: f32 = 4.0;
const DEFAULT_INSPECTOR_WIDTH: f32 = 221.0;
const BASE_INSPECTOR_PREFERENCE: f32 = 228.0;
// At the measured clamp the tools take 8 + 36 px and leave 12 px trailing.
const MIN_CANVAS_WIDTH: f32 = 56.0;
const COMPACT_REVIEW_CANVAS_WIDTH: f32 = 224.0;
const COMPOSER_MAX_WIDTH: f32 = 639.0;
const COMPOSER_FLOAT_MARGIN: f32 = 20.0;
pub(super) const COMPOSER_MIN_SIDE_HEIGHT: f32 = 91.0;
pub(super) const COMPOSER_REST_HEIGHT: f32 = 44.0;

#[derive(Debug, Clone, Copy)]
pub struct EditorWorkspaceLayout {
    /// Backing stage. The document origin never follows a panel.
    pub stage: Rect,
    /// Unobstructed middle band used for navigation, fit and pointer routing.
    pub canvas: Rect,
    /// Both panel frames are computed even while closed so their entry
    /// points can anchor to the same edges as the visible frames.
    pub sidebar: Rect,
    pub inspector: Rect,
    pub sidebar_open: bool,
    pub inspector_open: bool,
    pub composer: Option<ComposerDock>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComposerDock {
    pub x: f32,
    pub bottom: f32,
    pub width: f32,
    pub in_sidebar: bool,
    sidebar_fraction: f32,
    pub max_height: f32,
}

impl ComposerDock {
    pub fn rect(self, panel: &AIChatPlaceholder<'_>) -> Rect {
        let min = if self.in_sidebar {
            COMPOSER_MIN_SIDE_HEIGHT
        } else {
            0.0
        };
        let height = if panel.floating_draft() {
            super::editor_composer_card::draft_height(panel, self.width)
        } else if panel.workbench_composer_resting() {
            COMPOSER_REST_HEIGHT
                + (COMPOSER_MIN_SIDE_HEIGHT - COMPOSER_REST_HEIGHT) * self.sidebar_fraction
        } else if panel.editor_column {
            panel
                .input_height_for_width(self.width, self.max_height)
                .max(min)
        } else {
            panel.composer_only_height(self.width).max(min)
        }
        .min(self.max_height);
        Rect::xywh(self.x, self.bottom - height, self.width, height)
    }
}

pub fn active(state: &EditorState) -> bool {
    state.editor_ui.professional_canvas_visible()
}

pub fn top_bar_rect(width: f32) -> Rect {
    Rect::xywh(0.0, 0.0, width.max(0.0), TOP_BAR_HEIGHT)
}

pub(super) fn capsule_colors(theme: &Theme) -> (Color, Color) {
    if theme.background.r < 0.5 {
        (Color::rgb_u8(24, 24, 27), Color::rgb_u8(49, 49, 54))
    } else {
        (theme.popover, theme.border)
    }
}

pub(super) fn paint_capsule(backend: &mut dyn RenderBackend, rect: Rect, fill: Color, edge: Color) {
    let radius = rect.size.min_element() / 2.0;
    if radius <= 0.5 {
        return;
    }
    backend.fill_round_rect(rect, radius, fill);
    backend.stroke_round_rect(
        Rect::xywh(
            rect.origin.x + 0.5,
            rect.origin.y + 0.5,
            rect.size.x - 1.0,
            rect.size.y - 1.0,
        ),
        radius - 0.5,
        edge,
        1.0,
    );
}

pub fn canvas_composer_rect(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    if !canvas_composer_visible(state) {
        return None;
    }
    EditorWorkspaceLayout::new(state, w, h)
        .composer
        .map(|dock| dock.rect(&AIChatPlaceholder::from_editor(state)))
}

pub(super) fn canvas_composer_visible(state: &EditorState) -> bool {
    active(state) && sidebar_fraction(state) < 1.0
}

pub fn sidebar_fraction(state: &EditorState) -> f32 {
    let ui = &state.editor_ui;
    ui.editor_chrome_motion.sidebar(ui.sidebar_open)
}

pub fn sidebar_painted(state: &EditorState) -> bool {
    active(state) && sidebar_fraction(state) > 0.0
}

/// The importer already selected and snapshotted the inserted artwork.
/// Center the new selection in the unobstructed workspace without changing
/// the camera or opening a second undo entry.
pub fn place_imported_selection(state: &mut EditorState, w: f32, h: f32) {
    if !active(state) {
        return;
    }
    let canvas = super::missing_fonts_notice::fit_canvas_rect(state, w, h);
    if canvas.size.x <= 0.0 || canvas.size.y <= 0.0 {
        return;
    }
    let Some(bounds) = state.selection_bounds() else {
        return;
    };
    let center = state
        .viewport
        .to_document(canvas.origin + canvas.size * 0.5);
    let dx = f64::from(center.x) - (bounds.x + bounds.w * 0.5);
    let dy = f64::from(center.y) - (bounds.y + bounds.h * 0.5);
    // An unnamed SVG insertion is an unbounded group. Its root items own
    // the offset. Named SVG files are fixed frames and move at the frame.
    use jian_ops_schema::node::PenNode;
    use op_editor_core::walkers::{find_node_mut, translate_subtree};
    let id = state.selection.anchor.clone();
    if let Some(PenNode::Group(group)) = find_node_mut(state.active_children_mut(), &id) {
        for child in group.children.iter_mut().flatten() {
            translate_subtree(child, dx, dy);
        }
        state.mark_document_changed();
    } else {
        state.translate_selected(dx, dy);
    }
}

impl EditorWorkspaceLayout {
    pub fn stage(state: &EditorState, w: f32, h: f32) -> Rect {
        let h = h.max(0.0);
        Rect::xywh(
            0.0,
            0.0,
            w.max(0.0),
            h - motion_timeline_height(state, (h - TOP_BAR_HEIGHT).max(0.0)),
        )
    }

    fn column_edges(state: &EditorState, w: f32) -> (f32, f32, f32) {
        let ui = &state.editor_ui;
        let w = w.max(0.0);
        let width_limit = if ui.compact_inspector_workspace(w) && !ui.sidebar_open {
            // The compact header and its disclosed body use the same
            // intrinsic width whenever there is only one side column.
            (w * 0.36)
                .max(DEFAULT_INSPECTOR_WIDTH)
                .min((w - INSET * 2.0).max(0.0))
        } else {
            w * 0.36
        };
        let inspector_w = (ui.property_panel_width - BASE_INSPECTOR_PREFERENCE
            + DEFAULT_INSPECTOR_WIDTH)
            .max(176.0)
            .min(width_limit);
        let comments = super::comment_sidebar::active(state);
        let right = if comments {
            (w - super::comment_sidebar::width(w) - INSET).max(0.0)
        } else if state.inspector_presentation_at(w) == InspectorPresentation::Full {
            (w - inspector_w - INSET).max(0.0)
        } else {
            w
        };
        // Clamp the painted edge, not the user's width. If a full Inspector
        // is present its existing reserve still limits the working band.
        let reserve = if comments {
            // The two docks share smaller windows. Keep more than the tool
            // rail's own width available to the artwork and zoom controls.
            (right * 0.5)
                .min(COMPACT_REVIEW_CANVAS_WIDTH)
                .max(MIN_CANVAS_WIDTH)
        } else {
            MIN_CANVAS_WIDTH
        };
        let mut sidebar_right =
            (INSET + ui.editor_sidebar_width.max(0.0)).min((right - reserve).max(0.0));
        if chat_expanded(state) {
            // Widen the actual dock and leave a canvas band on its right.
            // Stage geometry and the user's ordinary sidebar width stay fixed.
            let available = (right - INSET * 2.0 - sidebar_right).max(0.0);
            let zoom_reserve = super::status_bar::status_bar_width(state) + INSET * 2.0 + 1.0;
            let growth = (right - sidebar_right - zoom_reserve).max(0.0);
            sidebar_right += (available * 0.75).floor().min(growth);
        }
        (sidebar_right, inspector_w, right)
    }

    /// Move's Inspector reserves a right column. The short Scale card
    /// floats over the top of that column without reserving the floor.
    pub(super) fn bottom_right(state: &EditorState, w: f32) -> f32 {
        if !super::comment_sidebar::active(state)
            && state.tool == op_editor_core::Tool::Scale
            && state.ui.scale_inspector.source(state).is_some()
        {
            w.max(0.0)
        } else {
            Self::column_edges(state, w).2
        }
    }

    pub fn canvas(state: &EditorState, w: f32, h: f32) -> Rect {
        let (sidebar_right, _, right) = Self::column_edges(state, w);
        let left = sidebar_right * sidebar_fraction(state);
        let top = TOP_BAR_HEIGHT.min(h.max(0.0));
        Rect::xywh(
            left,
            top,
            right - left,
            (Self::stage(state, w, h).size.y - top).max(0.0),
        )
    }

    pub fn inspector(state: &EditorState, w: f32, h: f32) -> Rect {
        let (_, inspector_w, _) = Self::column_edges(state, w);
        let mut rect = Rect::xywh(
            (w - inspector_w - INSET).max(0.0),
            TOP_BAR_HEIGHT,
            inspector_w,
            (h - TOP_BAR_HEIGHT - INSET).max(0.0),
        );
        if state.inspector_presentation_at(w) == InspectorPresentation::Full
            && matches!(
                state.editor_ui.effective_property_tab(),
                op_editor_core::PropertyTab::Design
            )
            && (matches!(
                state.selected_node(),
                Some(
                    jian_ops_schema::node::PenNode::Rectangle(_)
                        | jian_ops_schema::node::PenNode::Frame(_)
                )
            ) || state.focused_ascii_motion_effect().is_some()
                || (state.tool == op_editor_core::Tool::Scale
                    && state.ui.scale_inspector.source(state).is_some()))
        {
            if let Some(panel) =
                super::PropertyPanel::for_selection(state).filter(|panel| panel.content_sized())
            {
                rect.size.y = rect.size.y.min(panel.content_height(rect));
            }
        }
        rect
    }

    pub fn new(state: &EditorState, w: f32, h: f32) -> Self {
        let ui = &state.editor_ui;
        let w = w.max(0.0);
        let h = h.max(0.0);
        let top = TOP_BAR_HEIGHT.min(h);
        let bottom = (h - INSET).max(top);
        let sidebar_top = (top + SIDEBAR_TOP_GAP).min(bottom);
        let stage = Self::stage(state, w, h);
        let stage_h = stage.size.y;
        let frac = sidebar_fraction(state);
        let sidebar_open = ui.sidebar_open;
        let inspector_open = state.inspector_presentation_at(w) == InspectorPresentation::Full;

        // Give the inspector its measured intrinsic width when possible,
        // then constrain the side column by the space left for editing.
        // The narrowest views keep a usable centre before either rail can
        // take more of the window. Preferences survive window resizing.
        let (sidebar_right, _, _) = Self::column_edges(state, w);
        let sidebar_w = (sidebar_right - INSET).max(0.0);
        let canvas = Self::canvas(state, w, h);

        let mut sidebar_bottom = bottom;
        let composer = if ui.embed != EmbedHost::VsCode && !ui.host_owns_chat {
            let right = Self::bottom_right(state, w);
            let floating_w = (right - COMPOSER_FLOAT_MARGIN * 2.0).clamp(0.0, COMPOSER_MAX_WIDTH);
            let floating_bottom = stage_h - INSET * 1.5;
            let side = ComposerDock {
                x: INSET,
                bottom,
                width: sidebar_w,
                in_sidebar: true,
                sidebar_fraction: 1.0,
                max_height: ((bottom - top) * 0.55).max(1.0),
            };
            if frac > 0.0 && sidebar_w >= 144.0 {
                sidebar_bottom = side.rect(&AIChatPlaceholder::from_editor(state)).origin.y - INSET;
            }
            let blend = |a: f32, b: f32| a + (b - a) * frac;
            let width = blend(floating_w, sidebar_w);
            let composer_bottom = blend(floating_bottom, bottom);
            (width >= 144.0 && composer_bottom > top).then_some(ComposerDock {
                x: blend((right - floating_w) * 0.5, INSET),
                bottom: composer_bottom,
                width,
                in_sidebar: frac >= 1.0,
                sidebar_fraction: frac,
                max_height: ((composer_bottom - top) * 0.55).max(1.0),
            })
        } else {
            None
        };
        Self {
            stage,
            canvas,
            sidebar: Rect::xywh(
                canvas.origin.x - sidebar_w,
                sidebar_top,
                sidebar_w,
                (sidebar_bottom - sidebar_top).max(0.0),
            ),
            inspector: Self::inspector(state, w, h),
            sidebar_open,
            inspector_open,
            composer,
        }
    }
}

pub fn chat_expanded(state: &EditorState) -> bool {
    active(state) && state.editor_ui.chat_pinned() && state.editor_ui.pinned_chat_header.expanded
}

#[cfg(test)]
#[path = "editor_workspace_tests.rs"]
mod tests;
