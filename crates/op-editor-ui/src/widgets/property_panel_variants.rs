//! Shared property tree and instance selectors for component variants.

use op_editor_core::component_variants::{
    instance_text_fields, set_for_component, ComponentVariantSet, VariantAxis, VariantInstanceText,
    VariantProperty, ANY_VARIANT_VALUE, MAX_AXIS_VALUES, MAX_VARIANT_AXES,
};
use op_editor_core::{EditorState, Locale, PenNodeExt, PropertyFocus};

use super::property_panel_dispatch::InstanceLifecycleOutcome;
use super::property_panel_inputs::{
    paint_input_with_prefix_focused_state, paint_section_divider, paint_section_label,
    INPUT_HEIGHT, PAD_X, SECTION_GAP, SECTION_HEADER_HEIGHT,
};
use super::property_panel_sections::EditContext;
use super::{text_metrics, PaintCx, PropertyPanelAction};
use crate::{theme::Theme, Color, Point2D, Rect, TextLayout};

#[path = "property_panel_variant_dropdown.rs"]
pub(crate) mod dropdown;

const FIELD: f32 = 24.0;
const LABEL: f32 = 18.0;
const BUTTON: f32 = 24.0;
const GAP: f32 = 6.0;
const END: f32 = 7.0;
const STEP: f32 = BUTTON + GAP;
const TEXT_ROW: f32 = LABEL + INPUT_HEIGHT + GAP;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariantAction {
    CreateSet,
    InsertInstance,
    AddProperty,
    AddValue(usize),
    RemoveProperty(VariantProperty),
    ToggleChoice(usize),
    SetValue { axis: usize, value: usize },
    CloseChoice,
    CyclePreviewTheme(usize),
}

pub(super) fn apply(state: &mut EditorState, action: VariantAction) -> InstanceLifecycleOutcome {
    match action {
        VariantAction::CreateSet => {
            state.create_component_variant_set();
        }
        VariantAction::InsertInstance => {
            state.insert_component_variant_instance();
        }
        VariantAction::AddProperty => {
            state.add_variant_property();
        }
        VariantAction::AddValue(axis) => {
            state.add_variant_value(axis);
        }
        VariantAction::RemoveProperty(property) => {
            state.remove_variant_property(property);
        }
        VariantAction::ToggleChoice(axis) => dropdown::toggle(state, axis),
        VariantAction::CloseChoice => {
            state.editor_ui.component_variant_menu = None;
        }
        VariantAction::SetValue { axis, value } => {
            if !state.set_instance_variant_axis(axis, value) {
                state.set_origin_variant_axis(axis, value);
            }
            state.editor_ui.component_variant_menu = None;
            state.editor_ui.close_instance_component_picker();
        }
        VariantAction::CyclePreviewTheme(index) => {
            let next = preview_axes(state)
                .nth(index)
                .map(|(axis, current, values)| {
                    let next = values
                        .iter()
                        .position(|value| value == current)
                        .unwrap_or(0)
                        + 1;
                    (axis.to_owned(), values[next % values.len()].clone())
                });
            if let Some((axis, value)) = next {
                state.set_active_axis_value(&axis, &value);
            }
        }
    }
    InstanceLifecycleOutcome::Handled {
        page_switched: false,
        select: None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariantRows {
    Hidden,
    Create,
    Set([u8; MAX_VARIANT_AXES]),
    Choice {
        count: usize,
        origin: bool,
        texts: usize,
        themes: usize,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct AxisView {
    name: String,
    values: Vec<String>,
    pub(super) selected: usize,
    pub(super) enabled: u16,
}

impl AxisView {
    pub(super) fn allowed(&self, row: usize) -> bool {
        (self.enabled & (1 << row)) != 0
    }
    pub(super) fn len(&self) -> usize {
        self.values.len()
    }
}

#[derive(Debug, Clone)]
pub(crate) enum VariantView {
    Hidden,
    Create,
    Set(Vec<VariantAxis>),
    Choice {
        origin: bool,
        axes: Vec<AxisView>,
        texts: Vec<VariantInstanceText>,
        themes: Vec<String>,
        menu: Option<(usize, usize)>,
    },
}

impl VariantView {
    pub(crate) fn label(&self, property: VariantProperty) -> &str {
        let Self::Set(axes) = self else {
            return "";
        };
        match property {
            VariantProperty::Axis(axis) => axes.get(axis).map(|a| a.name.as_str()),
            VariantProperty::Value(axis, value) => axes
                .get(axis)
                .and_then(|a| a.values.get(value))
                .map(String::as_str),
        }
        .unwrap_or("")
    }

    pub(crate) fn is_set(&self) -> bool {
        matches!(self, Self::Set(_))
    }

    pub(crate) fn text_at(&self, index: usize) -> &str {
        match self {
            Self::Choice { texts, .. } => texts.get(index).map_or("", |field| &field.text),
            _ => "",
        }
    }

    pub(crate) fn rows(&self) -> VariantRows {
        match self {
            Self::Hidden => VariantRows::Hidden,
            Self::Create => VariantRows::Create,
            Self::Set(axes) => {
                let mut counts = [0; MAX_VARIANT_AXES];
                for (count, axis) in counts.iter_mut().zip(axes) {
                    *count = axis.values.len() as u8;
                }
                VariantRows::Set(counts)
            }
            Self::Choice {
                axes,
                origin,
                texts,
                themes,
                ..
            } => VariantRows::Choice {
                count: axes.len(),
                origin: *origin,
                texts: texts.len(),
                themes: themes.len(),
            },
        }
    }
}

pub(crate) fn summary(state: &EditorState) -> VariantView {
    use jian_ops_schema::node::PenNode;
    if let Some(node) = state
        .selected_node()
        .filter(|_| state.selection_count() == 1)
    {
        if let Some(set) = ComponentVariantSet::from_group(node) {
            return VariantView::Set(set.axes);
        }
        let menu = state
            .editor_ui
            .component_variant_menu
            .as_ref()
            .filter(|(owner, _, _)| owner.as_str() == node.id_str())
            .map(|(_, axis, row)| (*axis, *row));
        let any = op_i18n::translate(state.editor_ui.effective_locale(), "componentVariants.any");
        if let PenNode::Ref(reference) = node {
            if let Some((wrapper, set)) = set_for_component(&state.doc, &reference.target) {
                if let Some(selection) = set.instance_values(reference) {
                    let mut choices = selection.clone();
                    let axes = set
                        .axes
                        .iter()
                        .enumerate()
                        .map(|(axis_index, axis)| {
                            let selected = selection[axis_index];
                            let enabled = (0..axis.values.len()).fold(0, |mask, value| {
                                choices[axis_index] = value;
                                mask | if set.matching(&choices).is_some() {
                                    1 << value
                                } else {
                                    0
                                }
                            });
                            choices[axis_index] = selected;
                            AxisView {
                                name: axis.name.clone(),
                                values: axis.values.clone(),
                                selected,
                                enabled,
                            }
                        })
                        .collect();
                    return VariantView::Choice {
                        origin: false,
                        axes,
                        menu,
                        texts: instance_text_fields(reference, wrapper),
                        themes: preview_axes(state)
                            .map(|(axis, current, _)| format!("{axis} · {current}  ›"))
                            .collect(),
                    };
                }
            }
        } else if matches!(node, PenNode::Frame(frame) if frame.reusable == Some(true)) {
            if let Some((_, set)) = set_for_component(&state.doc, node.id_str()) {
                if let Some(member) = set.member(node.id_str()) {
                    let axes = set
                        .axes
                        .iter()
                        .zip(&member.choices)
                        .map(|(axis, &chosen)| AxisView {
                            name: axis.name.clone(),
                            values: std::iter::once(any.to_owned())
                                .chain(axis.values.iter().cloned())
                                .collect(),
                            selected: if chosen == ANY_VARIANT_VALUE {
                                0
                            } else {
                                chosen + 1
                            },
                            enabled: u16::MAX,
                        })
                        .collect();
                    return VariantView::Choice {
                        origin: true,
                        axes,
                        texts: Vec::new(),
                        themes: Vec::new(),
                        menu,
                    };
                }
            }
        } else {
            return VariantView::Hidden;
        }
    }
    if state.can_create_component_variant_set() {
        VariantView::Create
    } else {
        VariantView::Hidden
    }
}

fn preview_axes(state: &EditorState) -> impl Iterator<Item = (&str, &str, &[String])> {
    state
        .doc
        .themes
        .iter()
        .flatten()
        .filter_map(|(axis, values)| {
            (values.len() >= 2).then(|| {
                let current = state
                    .ui
                    .variables
                    .active_theme
                    .get(axis)
                    .filter(|value| values.contains(value))
                    .unwrap_or(&values[0]);
                (axis.as_str(), current.as_str(), values.as_slice())
            })
        })
}

fn group_rows(
    counts: [u8; MAX_VARIANT_AXES],
    x: f32,
    y: f32,
    width: f32,
    mut visit: impl FnMut(VariantProperty, Rect, Option<(VariantAction, Rect)>, Option<Rect>),
) -> f32 {
    let mut y = y + SECTION_HEADER_HEIGHT + GAP;
    let multiple = counts[1] != 0;
    for (axis, count) in counts.into_iter().take_while(|n| *n > 0).enumerate() {
        let mut field = full_row(x, y, width, FIELD);
        let add = tail(&mut field);
        let remove = multiple.then(|| tail(&mut field));
        visit(
            VariantProperty::Axis(axis),
            field,
            (usize::from(count) < MAX_AXIS_VALUES).then_some((VariantAction::AddValue(axis), add)),
            remove,
        );
        y += FIELD + GAP;
        for value in 0..usize::from(count) {
            let mut field = full_row(x + 16.0, y, width - 16.0, FIELD);
            let remove = (count > 1).then(|| tail(&mut field));
            visit(VariantProperty::Value(axis, value), field, None, remove);
            y += FIELD + 1.0;
        }
        y += 11.0;
    }
    y
}

impl VariantRows {
    pub fn height(self) -> f32 {
        let content = match self {
            Self::Hidden => return 0.0,
            Self::Create => BUTTON,
            Self::Set(counts) => group_rows(counts, 0.0, 0.0, 216.0, |_, _, _, _| {}) + BUTTON,
            Self::Choice {
                count,
                origin,
                texts,
                themes,
            } => {
                choice_end(0.0, count)
                    + if origin {
                        BUTTON
                    } else {
                        texts as f32 * TEXT_ROW
                            + if themes == 0 {
                                0.0
                            } else {
                                LABEL + themes as f32 * STEP
                            }
                    }
            }
        };
        content + END + SECTION_GAP
    }

    pub(super) fn push_input_rects(
        self,
        out: &mut Vec<(PropertyFocus, Rect)>,
        x: f32,
        y: f32,
        width: f32,
    ) {
        match self {
            Self::Set(counts) => {
                group_rows(counts, x, y, width, |p, field, _, _| {
                    out.push((PropertyFocus::ComponentVariantProperty(p), field))
                });
            }
            Self::Choice { count, texts, .. } => {
                let start = choice_end(y, count);
                for index in 0..texts {
                    out.push((
                        PropertyFocus::ComponentVariantText(index),
                        full_row(
                            x,
                            start + index as f32 * TEXT_ROW + LABEL,
                            width,
                            INPUT_HEIGHT,
                        ),
                    ));
                }
            }
            _ => {}
        }
    }

    pub(super) fn create_action_at(
        self,
        x: f32,
        y: f32,
        width: f32,
        point: Point2D,
    ) -> Option<PropertyPanelAction> {
        (self == Self::Create && full_row(x, y, width, BUTTON).contains(point)).then_some(
            PropertyPanelAction::ComponentVariant(VariantAction::CreateSet),
        )
    }
}

fn tail(rect: &mut Rect) -> Rect {
    rect.size.x = (rect.size.x - FIELD - 4.0).max(0.0);
    Rect::xywh(
        rect.origin.x + rect.size.x + 4.0,
        rect.origin.y,
        FIELD,
        FIELD,
    )
}

fn full_row(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::xywh(x + PAD_X, y, (width - PAD_X * 2.0).max(0.0), height)
}

fn add_property_rect(x: f32, y: f32, width: f32) -> Rect {
    tail(&mut full_row(x, y, width, FIELD))
}

fn choice_end(y: f32, count: usize) -> f32 {
    y + GAP
        + if count == 1 {
            LABEL + STEP
        } else {
            count as f32 * STEP
        }
}

fn combo_rect(x: f32, y: f32, width: f32, count: usize, index: usize) -> Rect {
    if count == 1 {
        full_row(x, y + GAP + LABEL, width, FIELD)
    } else {
        let mut row = full_row(x, y + GAP + index as f32 * STEP, width, FIELD);
        let label = row.size.x * 0.42;
        row.origin.x += label;
        row.size.x -= label;
        row
    }
}

pub(super) fn push_action_rects(
    out: &mut Vec<(PropertyPanelAction, Rect)>,
    rows: VariantRows,
    x: f32,
    y: f32,
    width: f32,
) {
    let mut push = |action, rect| out.push((PropertyPanelAction::ComponentVariant(action), rect));
    match rows {
        VariantRows::Hidden => {}
        VariantRows::Create => push(VariantAction::CreateSet, full_row(x, y, width, BUTTON)),
        VariantRows::Set(counts) => {
            if counts[MAX_VARIANT_AXES - 1] == 0 {
                push(VariantAction::AddProperty, add_property_rect(x, y, width));
            }
            let top = group_rows(counts, x, y, width, |p, _, add, remove| {
                if let Some((action, rect)) = add {
                    push(action, rect);
                }
                if let Some(rect) = remove {
                    push(VariantAction::RemoveProperty(p), rect);
                }
            });
            push(
                VariantAction::InsertInstance,
                full_row(x, top, width, BUTTON),
            );
        }
        VariantRows::Choice {
            count,
            origin,
            texts,
            themes,
        } => {
            for axis in 0..count {
                push(
                    VariantAction::ToggleChoice(axis),
                    combo_rect(x, y, width, count, axis),
                );
            }
            let mut top = choice_end(y, count);
            if origin {
                push(
                    VariantAction::InsertInstance,
                    full_row(x, top, width, BUTTON),
                );
            }
            top += texts as f32 * TEXT_ROW + LABEL;
            for index in 0..themes {
                push(
                    VariantAction::CyclePreviewTheme(index),
                    full_row(x, top + index as f32 * STEP, width, BUTTON),
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    view: &VariantView,
    edit: &EditContext<'_>,
    locale: Locale,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let rows = view.rows();
    let bottom = y + rows.height();
    let t = |key| op_i18n::translate(locale, key);
    match view {
        VariantView::Hidden => return y,
        VariantView::Create => button(
            cx,
            theme,
            full_row(x, y, width, BUTTON),
            t("componentVariants.create"),
        ),
        VariantView::Set(axes) => {
            paint_section_label(cx, theme, t("componentVariants.title"), x, y, width);
            if axes.len() < MAX_VARIANT_AXES {
                icon(cx, theme, add_property_rect(x, y, width), true);
            }
            let VariantRows::Set(counts) = rows else {
                unreachable!()
            };
            let top = group_rows(counts, x, y, width, |property, field, add, remove| {
                if matches!(property, VariantProperty::Value(..)) {
                    let turn = field.origin.x - 8.0;
                    let mid = field.origin.y + FIELD * 0.5;
                    let color = theme.border;
                    cx.backend.stroke_line(
                        Point2D::new(turn, field.origin.y - 7.0),
                        Point2D::new(turn, mid),
                        color,
                        1.0,
                    );
                    cx.backend.stroke_line(
                        Point2D::new(turn, mid),
                        Point2D::new(field.origin.x, mid),
                        color,
                        1.0,
                    );
                }
                text_input(
                    cx,
                    theme,
                    field,
                    edit,
                    PropertyFocus::ComponentVariantProperty(property),
                    view.label(property),
                );
                if let Some((_, rect)) = add {
                    icon(cx, theme, rect, true);
                }
                if let Some(rect) = remove {
                    icon(cx, theme, rect, false);
                }
            });
            button(
                cx,
                theme,
                full_row(x, top, width, BUTTON),
                t("componentVariants.insert"),
            );
        }
        VariantView::Choice {
            origin,
            axes,
            texts,
            themes,
            ..
        } => {
            for (index, axis) in axes.iter().enumerate() {
                let combo = combo_rect(x, y, width, axes.len(), index);
                let label = if axes.len() == 1 {
                    full_row(x, combo.origin.y - LABEL, width, LABEL)
                } else {
                    full_row(x, combo.origin.y, width * 0.44, FIELD)
                };
                paint_line(cx, theme.muted_foreground, label, &axis.name, 11.0, false);
                cx.backend.fill_round_rect(combo, 5.0, theme.muted);
                let text_rect = Rect::xywh(
                    combo.origin.x + 8.0,
                    combo.origin.y,
                    (combo.size.x - 27.0).max(0.0),
                    FIELD,
                );
                paint_line(
                    cx,
                    theme.foreground,
                    text_rect,
                    axis.values.get(axis.selected).map_or("", String::as_str),
                    11.0,
                    false,
                );
                let end = combo.origin.x + combo.size.x - 11.0;
                let mid = combo.origin.y + FIELD * 0.5;
                cx.backend.stroke_line(
                    Point2D::new(end - 3.0, mid - 1.0),
                    Point2D::new(end, mid + 2.0),
                    theme.muted_foreground,
                    1.0,
                );
                cx.backend.stroke_line(
                    Point2D::new(end, mid + 2.0),
                    Point2D::new(end + 3.0, mid - 1.0),
                    theme.muted_foreground,
                    1.0,
                );
            }
            let mut top = choice_end(y, axes.len());
            if *origin {
                button(
                    cx,
                    theme,
                    full_row(x, top, width, BUTTON),
                    t("componentVariants.insert"),
                );
            }
            for (index, field) in texts.iter().enumerate() {
                paint_line(
                    cx,
                    theme.muted_foreground,
                    full_row(x, top, width, LABEL),
                    field
                        .name
                        .as_deref()
                        .unwrap_or_else(|| t("componentVariants.text")),
                    11.0,
                    false,
                );
                text_input(
                    cx,
                    theme,
                    full_row(x, top + LABEL, width, INPUT_HEIGHT),
                    edit,
                    PropertyFocus::ComponentVariantText(index),
                    &field.text,
                );
                top += TEXT_ROW;
            }
            if !themes.is_empty() {
                paint_line(
                    cx,
                    theme.muted_foreground,
                    full_row(x, top, width, LABEL),
                    t("componentVariants.previewTheme"),
                    11.0,
                    false,
                );
                top += LABEL;
                for value in themes {
                    button(cx, theme, full_row(x, top, width, BUTTON), value);
                    top += STEP;
                }
            }
        }
    }
    paint_section_divider(cx, theme, x, bottom - SECTION_GAP, width);
    bottom
}

fn text_input(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    edit: &EditContext<'_>,
    focus: PropertyFocus,
    value: &str,
) {
    paint_input_with_prefix_focused_state(
        cx,
        theme,
        rect,
        "",
        edit.value_for(focus, value),
        edit.focus == Some(focus),
        edit.caret_at(focus),
        edit.select_all_at(focus),
        edit.input_at(focus),
        edit.now_ms,
    );
}

fn icon(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, plus: bool) {
    let x = rect.origin.x + rect.size.x * 0.5;
    let y = rect.origin.y + rect.size.y * 0.5;
    cx.backend.stroke_line(
        Point2D::new(x - 4.0, y),
        Point2D::new(x + 4.0, y),
        theme.muted_foreground,
        1.0,
    );
    if plus {
        cx.backend.stroke_line(
            Point2D::new(x, y - 4.0),
            Point2D::new(x, y + 4.0),
            theme.muted_foreground,
            1.0,
        );
    }
}

fn button(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, text: &str) {
    cx.backend.fill_round_rect(rect, 6.0, theme.muted);
    paint_line(cx, theme.foreground, rect, text, 11.0, true);
}

fn paint_line(
    cx: &mut PaintCx<'_>,
    color: Color,
    rect: Rect,
    text: &str,
    size: f32,
    centered: bool,
) {
    let text = text_metrics::fit_chrome(cx.backend, text, (rect.size.x - 6.0).max(0.0), size);
    let x = if centered {
        rect.origin.x + (rect.size.x - text_metrics::measure_chrome(cx.backend, &text, size)) * 0.5
    } else {
        rect.origin.x
    };
    let layout = TextLayout::single_run(
        &text,
        "system-ui",
        size,
        color.to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(
        &layout,
        Point2D::new(x, rect.origin.y + rect.size.y * 0.5 + 4.0),
    );
}
