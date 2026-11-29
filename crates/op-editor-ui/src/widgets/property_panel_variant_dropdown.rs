//! A viewport-bounded property list drawn over, not inside, the inspector flow.

use op_editor_core::component_variants::ANY_VARIANT_VALUE;
use op_editor_core::EditorState;

use super::{combo_rect, paint_line, summary, AxisView, VariantAction, VariantView};
use crate::{theme::Theme, widgets::PaintCx, Point2D, Rect};

const ROW: f32 = 26.0;
const PAD: f32 = 4.0;

pub(crate) struct Layout<'a> {
    frame: Rect,
    axis: usize,
    model: &'a AxisView,
    origin: bool,
    focused: usize,
    first: usize,
    visible: usize,
}

pub(crate) fn layout(
    view: &VariantView,
    origin: Point2D,
    width: f32,
    viewport: Rect,
) -> Option<Layout<'_>> {
    let VariantView::Choice {
        origin: is_origin,
        axes,
        menu: Some((axis, focused)),
        ..
    } = view
    else {
        return None;
    };
    let model = axes.get(*axis)?;
    let anchor = combo_rect(origin.x, origin.y, width, axes.len(), *axis);
    if !viewport.contains(Point2D::new(
        anchor.origin.x + anchor.size.x * 0.5,
        anchor.origin.y + anchor.size.y * 0.5,
    )) {
        return None;
    }
    let visible = (((viewport.size.y - PAD * 2.0) / ROW).floor() as usize).min(model.len());
    if visible == 0 {
        return None;
    }
    let first = (focused + 1)
        .saturating_sub(visible)
        .min(model.len() - visible);
    let height = PAD * 2.0 + ROW * visible as f32;
    let desired = anchor.origin.y - PAD - ROW * model.selected.saturating_sub(first) as f32;
    let y = desired.clamp(
        viewport.origin.y,
        viewport.origin.y + viewport.size.y - height,
    );
    let w = (anchor.size.x + 7.0).min(viewport.size.x);
    let x = (anchor.origin.x + anchor.size.x - w).max(viewport.origin.x);
    Some(Layout {
        frame: Rect::xywh(x, y, w, height),
        axis: *axis,
        model,
        origin: *is_origin,
        focused: *focused,
        first,
        visible,
    })
}

fn value(origin: bool, row: usize) -> usize {
    if origin {
        row.checked_sub(1).unwrap_or(ANY_VARIANT_VALUE)
    } else {
        row
    }
}

impl Layout<'_> {
    pub(crate) fn contains(&self, point: Point2D) -> bool {
        self.frame.contains(point)
    }

    fn row(&self, local: usize) -> Rect {
        Rect::xywh(
            self.frame.origin.x + PAD,
            self.frame.origin.y + PAD + ROW * local as f32,
            (self.frame.size.x - PAD * 2.0).max(0.0),
            ROW,
        )
    }

    pub(crate) fn action_at(&self, point: Point2D) -> Option<VariantAction> {
        (0..self.visible).find_map(|i| {
            let row = self.first + i;
            (self.row(i).contains(point) && self.model.allowed(row)).then_some(
                VariantAction::SetValue {
                    axis: self.axis,
                    value: value(self.origin, row),
                },
            )
        })
    }

    pub(crate) fn paint(&self, cx: &mut PaintCx<'_>, theme: &Theme) {
        cx.backend.fill_round_rect(self.frame, 7.0, theme.popover);
        cx.backend
            .stroke_round_rect(self.frame, 7.0, theme.border, 1.0);
        for index in 0..self.visible {
            let rect = self.row(index);
            let row = self.first + index;
            if row == self.focused {
                cx.backend.fill_round_rect(rect, 4.0, theme.muted);
            }
            let color = if self.model.allowed(row) {
                theme.foreground
            } else {
                theme.muted_foreground
            };
            if row == self.model.selected {
                let mark = Rect::xywh(rect.origin.x + 5.0, rect.origin.y, 16.0, ROW);
                paint_line(cx, color, mark, "✓", 11.0, false);
            }
            let text = Rect::xywh(
                rect.origin.x + 22.0,
                rect.origin.y,
                (rect.size.x - 27.0).max(0.0),
                ROW,
            );
            paint_line(cx, color, text, &self.model.values[row], 11.0, false);
        }
    }
}

pub(super) fn toggle(state: &mut EditorState, axis: usize) {
    if state
        .editor_ui
        .component_variant_menu
        .as_ref()
        .is_some_and(|(owner, current, _)| *owner == state.selection.anchor && axis == *current)
    {
        state.editor_ui.component_variant_menu = None;
        return;
    }
    let VariantView::Choice { axes, .. } = summary(state) else {
        return;
    };
    let Some(model) = axes.get(axis) else {
        return;
    };
    state.editor_ui.close_instance_component_picker();
    state.editor_ui.component_variant_menu =
        Some((state.selection.anchor.clone(), axis, model.selected));
}

pub(crate) fn key(state: &mut EditorState, key: &str) -> bool {
    if state.editor_ui.component_variant_menu.is_none() {
        return false;
    }
    let VariantView::Choice {
        origin,
        axes,
        menu: Some((axis, current)),
        ..
    } = summary(state)
    else {
        state.editor_ui.component_variant_menu = None;
        return false;
    };
    let Some(model) = axes.get(axis) else {
        state.editor_ui.component_variant_menu = None;
        return false;
    };
    match key {
        "Escape" | "Tab" => state.editor_ui.component_variant_menu = None,
        "Enter" | " " => {
            if model.allowed(current) {
                super::apply(
                    state,
                    VariantAction::SetValue {
                        axis,
                        value: value(origin, current),
                    },
                );
            }
        }
        "ArrowDown" | "ArrowUp" | "Home" | "End" => {
            let find = |reverse: bool, start: usize| {
                (0..model.len())
                    .map(|step| {
                        if reverse {
                            (start + model.len() - step) % model.len()
                        } else {
                            (start + step) % model.len()
                        }
                    })
                    .find(|row| model.allowed(*row))
            };
            let next = match key {
                "ArrowDown" => find(false, current + 1),
                "ArrowUp" => find(true, (current + model.len() - 1) % model.len()),
                "Home" => find(false, 0),
                _ => find(true, model.len() - 1),
            };
            if let (Some((_, _, focus)), Some(next)) =
                (&mut state.editor_ui.component_variant_menu, next)
            {
                *focus = next;
            }
        }
        _ => return false,
    }
    key != "Tab"
}
