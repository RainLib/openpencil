//! Shared component variant authoring and instance controls.

use op_editor_core::component_variants::{
    instance_text_fields, set_for_component, ComponentVariantSet, VariantInstanceText,
    MAX_VARIANT_AXES,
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

const LABEL: f32 = 18.0;
const BUTTON: f32 = 28.0;
const GAP: f32 = 5.0;
const END: f32 = 7.0;
const STEP: f32 = BUTTON + GAP;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariantAction {
    CreateSet,
    InsertInstance,
    SetValue { axis: usize, value: usize },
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
        VariantAction::SetValue { axis, value } => {
            state.set_instance_variant_axis(axis, value);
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
    Set,
    Origin,
    Instance {
        counts: [u8; MAX_VARIANT_AXES],
        enabled: [u8; MAX_VARIANT_AXES],
        texts: usize,
        themes: usize,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct AxisView {
    name: String,
    values: Vec<String>,
    selected: usize,
    enabled: u8,
}

#[derive(Debug, Clone)]
pub(crate) enum VariantView {
    Hidden,
    Create,
    Set(String),
    Origin(String),
    Instance {
        axes: Vec<AxisView>,
        texts: Vec<VariantInstanceText>,
        themes: Vec<String>,
    },
}

impl VariantView {
    pub(crate) fn definition(&self) -> &str {
        match self {
            Self::Set(definition) => definition,
            _ => "",
        }
    }

    pub(crate) fn is_set(&self) -> bool {
        matches!(self, Self::Set(_))
    }

    pub(crate) fn text_at(&self, index: usize) -> &str {
        match self {
            Self::Instance { texts, .. } => texts.get(index).map_or("", |field| &field.text),
            _ => "",
        }
    }

    pub(crate) fn rows(&self) -> VariantRows {
        match self {
            Self::Hidden => VariantRows::Hidden,
            Self::Create => VariantRows::Create,
            Self::Set(_) => VariantRows::Set,
            Self::Origin(_) => VariantRows::Origin,
            Self::Instance {
                axes,
                texts,
                themes,
            } => {
                let mut counts = [0; MAX_VARIANT_AXES];
                let mut enabled = [0; MAX_VARIANT_AXES];
                for (i, axis) in axes.iter().enumerate() {
                    counts[i] = axis.values.len() as u8;
                    enabled[i] = axis.enabled;
                }
                VariantRows::Instance {
                    counts,
                    enabled,
                    texts: texts.len(),
                    themes: themes.len(),
                }
            }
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
            return VariantView::Set(set.definition());
        }
        if let PenNode::Ref(reference) = node {
            if let Some((wrapper, set)) = set_for_component(&state.doc, &reference.target) {
                if let Some(member) = set.member(&reference.target) {
                    return VariantView::Instance {
                        axes: set
                            .axes
                            .iter()
                            .zip(&member.choices)
                            .enumerate()
                            .map(|(axis_index, (axis, &selected))| {
                                let enabled = (0..axis.values.len()).fold(0, |mask, value| {
                                    if set
                                        .axis_target(&reference.target, axis_index, value)
                                        .is_some()
                                    {
                                        mask | (1 << value)
                                    } else {
                                        mask
                                    }
                                });
                                AxisView {
                                    name: axis.name.clone(),
                                    values: axis.values.clone(),
                                    selected,
                                    enabled,
                                }
                            })
                            .collect(),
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
                    return VariantView::Origin(set.member_label(member));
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

/// The inline preview changes the existing local canvas theme; the
/// selected Ref and the variant descriptor are not modified.
fn preview_axes(state: &EditorState) -> impl Iterator<Item = (&str, &str, &[String])> {
    state
        .doc
        .themes
        .iter()
        .flatten()
        .filter_map(|(axis, values)| {
            if values.len() < 2 {
                return None;
            }
            let current = state
                .ui
                .variables
                .active_theme
                .get(axis)
                .filter(|value| values.contains(value))
                .unwrap_or(&values[0]);
            Some((axis.as_str(), current.as_str(), values.as_slice()))
        })
}

impl VariantRows {
    pub fn height(self) -> f32 {
        let content = match self {
            Self::Hidden => return 0.0,
            Self::Create => BUTTON,
            Self::Set => SECTION_HEADER_HEIGHT + LABEL + INPUT_HEIGHT + GAP + BUTTON,
            Self::Origin => SECTION_HEADER_HEIGHT + LABEL + BUTTON,
            Self::Instance {
                counts,
                texts,
                themes,
                ..
            } => {
                SECTION_HEADER_HEIGHT
                    + axes_height(counts)
                    + texts as f32 * TEXT_ROW
                    + theme_height(themes)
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
        let top = y + SECTION_HEADER_HEIGHT;
        if matches!(self, Self::Set) {
            out.push((
                PropertyFocus::ComponentVariantAxes,
                full_row(x, top + LABEL, width, INPUT_HEIGHT),
            ));
        }
        if let Self::Instance { counts, texts, .. } = self {
            let start = top + axes_height(counts);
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

const TEXT_ROW: f32 = LABEL + INPUT_HEIGHT + GAP;

fn theme_height(count: usize) -> f32 {
    if count == 0 {
        0.0
    } else {
        LABEL + count as f32 * STEP
    }
}

fn axes_height(counts: [u8; MAX_VARIANT_AXES]) -> f32 {
    counts
        .into_iter()
        .filter(|n| *n > 0)
        .map(|n| axis_height(usize::from(n)))
        .sum()
}

fn axis_height(count: usize) -> f32 {
    LABEL + count.div_ceil(2) as f32 * STEP
}

fn full_row(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::xywh(x + PAD_X, y, (width - PAD_X * 2.0).max(0.0), height)
}

fn option_rect(x: f32, y: f32, width: f32, value: usize) -> Rect {
    let half = ((width - PAD_X * 2.0 - GAP) * 0.5).max(0.0);
    Rect::xywh(
        x + PAD_X + (value % 2) as f32 * (half + GAP),
        y + LABEL + (value / 2) as f32 * STEP,
        half,
        BUTTON,
    )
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
        VariantRows::Set | VariantRows::Origin => {
            let top = y
                + SECTION_HEADER_HEIGHT
                + LABEL
                + if matches!(rows, VariantRows::Set) {
                    INPUT_HEIGHT + GAP
                } else {
                    0.0
                };
            push(
                VariantAction::InsertInstance,
                full_row(x, top, width, BUTTON),
            );
        }
        VariantRows::Instance {
            counts,
            enabled,
            texts,
            themes,
        } => {
            let mut top = y + SECTION_HEADER_HEIGHT;
            for (axis, (count, enabled)) in counts.into_iter().zip(enabled).enumerate() {
                if count == 0 {
                    break;
                }
                for value in 0..usize::from(count) {
                    if enabled & (1 << value) != 0 {
                        push(
                            VariantAction::SetValue { axis, value },
                            option_rect(x, top, width, value),
                        );
                    }
                }
                top += axis_height(usize::from(count));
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
    let label = |cx: &mut PaintCx<'_>, top, text: &str| {
        paint_line(
            cx,
            theme.muted_foreground,
            full_row(x, top, width, LABEL),
            text,
            11.0,
            false,
        )
    };
    match view {
        VariantView::Hidden => return y,
        VariantView::Create => {
            button(
                cx,
                theme,
                full_row(x, y, width, BUTTON),
                t("componentVariants.create"),
                false,
                true,
            );
        }
        VariantView::Set(definition) => {
            let top = paint_section_label(cx, theme, t("componentVariants.title"), x, y, width);
            label(cx, top, t("componentVariants.format"));
            let focus = PropertyFocus::ComponentVariantAxes;
            text_input(
                cx,
                theme,
                full_row(x, top + LABEL, width, INPUT_HEIGHT),
                edit,
                focus,
                definition,
            );
            button(
                cx,
                theme,
                full_row(x, top + LABEL + INPUT_HEIGHT + GAP, width, BUTTON),
                t("componentVariants.insert"),
                false,
                true,
            );
        }
        VariantView::Origin(values) => {
            let top = paint_section_label(cx, theme, t("componentVariants.title"), x, y, width);
            label(cx, top, values);
            button(
                cx,
                theme,
                full_row(x, top + LABEL, width, BUTTON),
                t("componentVariants.insert"),
                false,
                true,
            );
        }
        VariantView::Instance {
            axes,
            texts,
            themes,
        } => {
            let mut top = paint_section_label(cx, theme, t("componentVariants.title"), x, y, width);
            for axis in axes {
                label(cx, top, &axis.name);
                for (value, text) in axis.values.iter().enumerate() {
                    button(
                        cx,
                        theme,
                        option_rect(x, top, width, value),
                        text,
                        axis.selected == value,
                        axis.enabled & (1 << value) != 0,
                    );
                }
                top += axis_height(axis.values.len());
            }
            for (index, field) in texts.iter().enumerate() {
                label(
                    cx,
                    top,
                    field
                        .name
                        .as_deref()
                        .unwrap_or_else(|| t("componentVariants.text")),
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
                label(cx, top, t("componentVariants.previewTheme"));
                top += LABEL;
                for theme_value in themes {
                    button(
                        cx,
                        theme,
                        full_row(x, top, width, BUTTON),
                        theme_value,
                        false,
                        true,
                    );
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

fn button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    text: &str,
    active: bool,
    enabled: bool,
) {
    cx.backend.fill_round_rect(rect, 7.0, theme.muted);
    cx.backend.stroke_round_rect(
        rect,
        7.0,
        if active { theme.primary } else { theme.border },
        1.0,
    );
    let color = if !enabled {
        theme.muted_foreground
    } else if active {
        theme.primary
    } else {
        theme.foreground
    };
    paint_line(cx, color, rect, text, 12.0, true);
}

fn paint_line(
    cx: &mut PaintCx<'_>,
    color: Color,
    rect: Rect,
    text: &str,
    size: f32,
    centered: bool,
) {
    let text = text_metrics::fit_chrome(cx.backend, text, (rect.size.x - 12.0).max(0.0), size);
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
