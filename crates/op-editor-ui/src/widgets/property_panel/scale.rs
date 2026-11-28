//! Numeric Scale uses the same resolved bounds and transaction as the handles.

use super::shape::{self, ShapeLayout, COLLAPSED};
use super::shape_paint::{
    self as paint, compact_field, divider, field_value, header_label, surface,
};
use super::{PropertyPanel, PropertyPanelAction as A, ShapeAction};
use crate::widgets::editor_menu_popup::MenuFrame;
use crate::widgets::{
    editor_state_ext::translate, editor_workspace, property_panel_commit as commit,
    property_panel_sections::EditContext, selection_scale, PaintCx,
};
use crate::{Point2D, Rect};
use op_editor_core::property_panel_state::InspectorDisclosure;
use op_editor_core::selection_scale::{
    ScaleButton, ScaleField as Field, ScalePivot, SCALE_PRESETS,
};
use op_editor_core::{DocRect, EditorState, PropertyFocus as F, PropertyTab, Tool};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleAction {
    Close,
    Pivot(ScalePivot),
    TogglePresets,
    Preset(usize),
}

#[derive(Clone, Copy)]
pub(super) struct ScaleView {
    bounds: DocRect,
    factor: f64,
    pub(super) pivot: ScalePivot,
    pub(super) presets_open: bool,
    preset_hover: Option<usize>,
    pub(super) preset_focus: Option<usize>,
    pub(super) preset_alpha: Option<f32>,
    button_focus: Option<ScaleButton>,
    label: &'static str,
}

impl ScaleView {
    pub(super) fn for_state(state: &EditorState, now_ms: u64) -> Option<Self> {
        if !active(state) {
            return None;
        }
        let ui = &state.ui.scale_inspector;
        let mut bounds = ui.source(state)?.bounds();
        let factor = if let Some(relative) = ui.drag_factor {
            bounds.w *= relative;
            bounds.h *= relative;
            ui.applied_factor * relative
        } else {
            ui.last_factor
        };
        Some(Self {
            bounds,
            factor,
            pivot: ui.pivot,
            presets_open: ui.presets_open,
            preset_hover: ui.preset_hover,
            preset_focus: ui.preset_focus,
            preset_alpha: ui.preset_alpha(now_ms, state.editor_ui.reduced_motion),
            button_focus: ui.button_focus,
            label: translate(&state.editor_ui, "editorRail.scale"),
        })
    }

    fn value(self, field: Field) -> String {
        match field {
            Field::Width => extent_label(self.bounds.w),
            Field::Height => extent_label(self.bounds.h),
            Field::Factor => factor_label(self.factor),
        }
    }
}

fn extent_label(value: f64) -> String {
    let mut label = format!("{value:.2}");
    label.truncate(label.trim_end_matches('0').trim_end_matches('.').len());
    label
}

pub(super) fn factor_label(factor: f64) -> String {
    let rounded = (factor * 100.0).round() / 100.0;
    let label = if rounded > 0.0 && rounded.is_finite() {
        rounded
    } else {
        factor
    };
    format!("{label}x")
}

fn active(state: &EditorState) -> bool {
    state.tool == Tool::Scale
        && editor_workspace::active(state)
        && state.editor_ui.effective_property_tab() == PropertyTab::Design
        && !state.editor_ui.inspector_suppressed_by_chrome()
}

/// Keep geometry-only callers in lockstep with the scene used to paint
/// handles. A changed selection or authored revision cannot receive an
/// existing numeric draft.
pub fn sync(state: &mut EditorState, scene: &crate::layout_scene::LayoutScene, rebuilt: bool) {
    if !active(state) {
        if matches!(state.ui.property_focus, Some(F::Scale(_))) {
            commit::discard_property_focus(state);
        }
        state.ui.scale_inspector = Default::default();
        return;
    }
    let previous = state.ui.scale_inspector.source(state).map(|s| s.bounds());
    if !rebuilt && previous.is_some() {
        return;
    }
    let source = selection_scale::capture(state, scene);
    let retain_pivot = state.ui.scale_inspector.retains_pivot(state);
    if matches!(state.ui.property_focus, Some(F::Scale(_)))
        && (previous.is_none() || previous != source.as_ref().map(|s| s.bounds()))
    {
        commit::discard_property_focus(state);
    }
    state
        .ui
        .scale_inspector
        .replace_source(source, retain_pivot);
}

pub fn focus(state: &mut EditorState, field: Field, now_ms: u64, select_all: bool) -> bool {
    let Some(view) = ScaleView::for_state(state, now_ms) else {
        return false;
    };
    commit::seed_workspace_input(state, F::Scale(field), view.value(field), now_ms);
    state.ui.scale_inspector.button_focus = None;
    if select_all {
        state.ui.property_input.select_all();
        state.ui.property_draft_select_all = true;
    }
    true
}

pub fn commit_field(state: &mut EditorState, field: Field, draft: &str) {
    let Some(view) = ScaleView::for_state(state, 0) else {
        return;
    };
    if draft.trim() != view.value(field) {
        if let Some(factor) = field.factor(draft, view.bounds) {
            let applied = state.ui.scale_inspector.applied_factor;
            let absolute = if field == Field::Factor {
                factor
            } else {
                applied * factor
            };
            apply_factor(state, absolute);
        }
    }
}

fn apply_factor(state: &mut EditorState, factor: f64) {
    let inspector = &state.ui.scale_inspector;
    if factor == inspector.applied_factor {
        state.ui.scale_inspector.last_factor = factor;
        return;
    }
    // Pen treats a second ratio as a replacement, not a multiplier of
    // the result. The current pivot's world point remains stationary.
    let delta = factor / inspector.applied_factor;
    let edit = inspector
        .source(state)
        .and_then(|source| source.prepare(state, delta, inspector.pivot.anchor()));
    if edit.is_some_and(|edit| edit.commit(state)) {
        let revision = state.document_revision();
        state.ui.scale_inspector.remember_commit(factor, revision);
    }
}

pub fn apply(state: &mut EditorState, action: ScaleAction, now: u64) {
    if ScaleView::for_state(state, now).is_none() {
        return;
    }
    let reduced = state.editor_ui.reduced_motion;
    match action {
        ScaleAction::Close => {
            op_editor_core::host_keyboard_transitions::set_active_tool(state, Tool::Select);
            state.ui.scale_inspector = Default::default();
        }
        ScaleAction::Pivot(pivot) => state.ui.scale_inspector.pivot = pivot,
        ScaleAction::TogglePresets => {
            let inspector = &mut state.ui.scale_inspector;
            if !inspector.close_presets(now, reduced) {
                inspector.open_presets(now, reduced);
            }
        }
        ScaleAction::Preset(index) => {
            if state.ui.scale_inspector.close_presets(now, reduced) {
                if let Some(factor) = SCALE_PRESETS.get(index) {
                    apply_factor(state, *factor);
                }
            }
        }
    }
}

pub(in crate::widgets) struct ScaleLayout {
    panel: Rect,
    pub(in crate::widgets) shape: Option<ShapeLayout>,
    header: f32,
    fields: [Rect; 3],
    group: Rect,
    grid: Rect,
    pub(super) preset_button: Rect,
    pub(super) close: Rect,
}

impl ScaleLayout {
    fn new(panel: Rect, shape: Option<ShapeLayout>) -> Self {
        let header = shape
            .as_ref()
            .map_or(panel.origin.y + shape::HEADER_H, |s| {
                s.context
                    + if s.profile.context_open {
                        90.0
                    } else {
                        COLLAPSED
                    }
            });
        let dimensions = shape::halves(panel, header + 37.0);
        let x = dimensions[0].origin.x;
        let y = header + 67.0;
        let inner_w = shape::row(panel, y).size.x;
        let group = Rect::xywh(x, y, (inner_w - 92.0).max(24.0), 24.0);
        let right = x + group.size.x;
        let preset_button = Rect::xywh(right - 20.0, y, 20.0, 24.0);
        let factor = Rect::xywh(x, y, group.size.x - 21.0, 24.0);
        let grid = Rect::xywh(right + 6.0, y, 86.0, 68.0);
        let close = Rect::xywh(
            panel.origin.x + panel.size.x - 38.0,
            header + 8.0,
            24.0,
            24.0,
        );
        Self {
            panel,
            shape,
            header,
            fields: [dimensions[0], dimensions[1], factor],
            group,
            grid,
            preset_button,
            close,
        }
    }

    pub(super) fn height(&self) -> f32 {
        self.header - self.panel.origin.y + 150.0
    }

    pub(in crate::widgets) fn fields(&self) -> impl Iterator<Item = (Field, Rect)> + use<> {
        [Field::Width, Field::Height, Field::Factor]
            .into_iter()
            .zip(self.fields)
    }

    pub(super) fn pivots(&self) -> impl Iterator<Item = (ScalePivot, Rect)> + use<> {
        let origin = self.grid.origin;
        ScalePivot::ALL.into_iter().map(move |pivot| {
            let i = pivot.index();
            let x = origin.x + (i % 3) as f32 * 30.0;
            let y = origin.y + (i / 3) as f32 * 24.0;
            (pivot, Rect::xywh(x, y, 26.0, 20.0))
        })
    }

    pub(super) fn menu(&self) -> Rect {
        let origin = self.group.origin + self.group.size;
        Rect::xywh(origin.x - 127.0, origin.y + 5.0, 126.0, 260.0)
    }

    pub(super) fn menu_rows(&self) -> impl Iterator<Item = (usize, Rect)> {
        let menu = self.menu();
        (0..SCALE_PRESETS.len()).map(move |i| {
            (
                i,
                Rect::xywh(
                    menu.origin.x + 4.0,
                    menu.origin.y + 4.0 + i as f32 * 28.0,
                    118.0,
                    28.0,
                ),
            )
        })
    }

    pub(super) fn menu_frame(&self, alpha: f32) -> MenuFrame {
        MenuFrame {
            rect: self.menu(),
            pivot: self.group.origin + self.group.size,
            alpha,
        }
    }
}

impl PropertyPanel {
    pub(in crate::widgets) fn scale_layout(&self, rect: Rect) -> Option<ScaleLayout> {
        self.scale?;
        let shape = if self.is_multi {
            None
        } else {
            Some(ShapeLayout::new(rect, self.visible_sections())?)
        };
        Some(ScaleLayout::new(rect, shape))
    }

    pub(in crate::widgets) fn scale_input_value(&self, field: Field) -> String {
        self.scale.map(|view| view.value(field)).unwrap_or_default()
    }

    pub(super) fn scale_input_rect(&self, scrolled: Rect, field: Field) -> Option<Rect> {
        self.scale_layout(scrolled)?
            .fields()
            .find_map(|(f, r)| (f == field).then_some(r))
    }

    pub(super) fn scale_input_at(&self, scrolled: Rect, point: Point2D) -> Option<F> {
        let l = self.scale_layout(scrolled)?;
        if l.shape
            .as_ref()
            .is_some_and(|s| s.profile.context_open && s.context_input().contains(point))
        {
            return Some(F::NodeContext);
        }
        l.fields()
            .find_map(|(key, r)| r.contains(point).then_some(F::Scale(key)))
    }

    pub(super) fn scale_action_at(&self, scrolled: Rect, point: Point2D) -> Option<A> {
        let l = self.scale_layout(scrolled)?;
        if l.close.contains(point) {
            return Some(A::Scale(ScaleAction::Close));
        }
        if l.preset_button.contains(point) {
            return Some(A::Scale(ScaleAction::TogglePresets));
        }
        if let Some(shape) = l.shape.as_ref() {
            if shape.component.is_some_and(|r| r.contains(point)) {
                return Some(A::CreateComponent);
            }
            if shape.row(shape.context + 7.0).contains(point) {
                return Some(A::Shape(ShapeAction::Toggle(InspectorDisclosure::Context)));
            }
        }
        l.pivots().find_map(|(pivot, r)| {
            r.contains(point)
                .then_some(A::Scale(ScaleAction::Pivot(pivot)))
        })
    }

    /// Distinguish the padded popup from outside. The popup extends onto
    /// the canvas, so the rail's normal section hit test is not enough.
    pub fn scale_preset_popup_at(&self, panel: Rect, point: Point2D) -> Option<Option<usize>> {
        let view = self.scale?;
        if !view.presets_open {
            return None;
        }
        let point = self.logical_point(panel, point);
        let l = self.scale_layout(self.scrolled_rect(self.logical_rect(panel)))?;
        let frame = l.menu_frame(view.preset_alpha?);
        let point = frame.inverse(point);
        l.menu().contains(point).then(|| {
            l.menu_rows()
                .find_map(|(i, r)| r.contains(point).then_some(i))
        })
    }

    pub(super) fn paint_scale_if_any(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        edit: &EditContext<'_>,
    ) -> bool {
        let Some(layout) = self.scale_layout(self.scrolled_rect(rect)) else {
            return false;
        };
        cx.backend.save();
        cx.backend.clip_rect(self.scrolling_viewport(rect));
        self.paint_scale(cx, &layout, edit);
        cx.backend.restore();
        true
    }

    pub(super) fn paint_scale_overlay_if_any(&self, cx: &mut PaintCx<'_>, rect: Rect) -> bool {
        let Some(view) = self.scale else { return false };
        if view.preset_alpha.is_some() {
            let rect = self.begin_density_paint(cx.backend, rect);
            self.paint_scale_presets(cx, self.scrolled_rect(rect));
            self.end_density_paint(cx.backend);
        }
        true
    }

    pub(super) fn paint_scale(
        &self,
        cx: &mut PaintCx<'_>,
        l: &ScaleLayout,
        edit: &EditContext<'_>,
    ) {
        let view = self.scale.expect("scale layout");
        let theme = &self.theme;
        let panel = l.panel;
        if let Some(shape) = l.shape.as_ref() {
            self.paint_shape_context_and_component(cx, shape, edit);
        }
        divider(cx, theme, panel, l.header);
        header_label(cx, theme, panel, l.header, view.label);
        paint::button_icon(cx, theme, l.close, crate::widgets::icons::Icon::Close, true);
        for (field, r) in l.fields() {
            let (prefix, pad) = match field {
                Field::Width => ("W", 24.0),
                Field::Height => ("H", 24.0),
                Field::Factor => ("", 20.0),
            };
            if field == Field::Factor {
                surface(cx, theme, l.group);
                cx.backend.fill_rect(
                    Rect::xywh(l.preset_button.origin.x - 1.0, r.origin.y + 1.0, 1.0, 22.0),
                    theme.editor_panel_colors().0,
                );
                crate::widgets::toolbar::paint_scale_glyph(
                    cx.backend,
                    Rect::xywh(r.origin.x + 5.0, r.origin.y + 6.0, 12.0, 12.0),
                    theme.muted_foreground,
                );
                field_value(cx, theme, edit, F::Scale(field), r, &view.value(field), pad);
                if edit.focus == Some(F::Scale(field)) {
                    cx.backend
                        .stroke_round_rect(l.group, 6.0, theme.primary, 1.0);
                }
            } else {
                compact_field(
                    cx,
                    theme,
                    edit,
                    F::Scale(field),
                    r,
                    prefix,
                    &view.value(field),
                    pad,
                );
            }
        }
        let icon = if view.presets_open {
            crate::widgets::icons::Icon::ChevronUp
        } else {
            crate::widgets::icons::Icon::ChevronDown
        };
        paint::button_icon(cx, theme, l.preset_button, icon, true);
        surface(cx, theme, l.grid);
        if let Some(button) = view.button_focus.filter(|_| edit.focus.is_none()) {
            let rect = match button {
                ScaleButton::Close => l.close,
                ScaleButton::Presets => l.preset_button,
                ScaleButton::Pivot(pivot) => l
                    .pivots()
                    .find(|(p, _)| *p == pivot)
                    .map_or(l.grid, |(_, r)| r),
            };
            cx.backend.stroke_round_rect(rect, 4.0, theme.primary, 1.0);
        }
        for (pivot, r) in l.pivots() {
            let at = r.origin + r.size * 0.5;
            if pivot == view.pivot {
                cx.backend.fill_round_rect(
                    Rect::xywh(at.x - 4.0, at.y - 4.0, 8.0, 8.0),
                    2.0,
                    theme.primary,
                );
            } else {
                cx.backend.fill_rect(
                    Rect::xywh(at.x - 1.0, at.y - 1.0, 2.0, 2.0),
                    theme.foreground,
                );
            }
        }
    }

    pub(super) fn paint_scale_presets(&self, cx: &mut PaintCx<'_>, scrolled: Rect) {
        let Some(view) = self.scale else {
            return;
        };
        let Some(alpha) = view.preset_alpha else {
            return;
        };
        let Some(l) = self.scale_layout(scrolled) else {
            return;
        };
        let theme = &self.theme;
        let frame = l.menu_frame(alpha);
        let menu = frame.rect;
        let (fill, _) = theme.editor_panel_colors();
        frame.paint(cx.backend, |backend| {
            backend.fill_round_rect(menu, 8.0, fill);
            backend.stroke_round_rect(menu, 8.0, theme.background.with_alpha(0.64), 1.0);
            let mut cx = PaintCx { backend };
            for (i, r) in l.menu_rows() {
                if view.preset_hover.or(view.preset_focus) == Some(i) {
                    cx.backend.fill_round_rect(r, 4.0, theme.muted);
                }
                paint::text(
                    &mut cx,
                    r,
                    &factor_label(SCALE_PRESETS[i]),
                    8.0,
                    12.0,
                    theme.popover_foreground,
                );
            }
        });
    }
}
