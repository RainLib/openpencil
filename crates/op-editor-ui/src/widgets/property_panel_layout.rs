//! Layout walkers for the property panel — pure-math helpers that
//! emit the on-screen rect of every editable input and every
//! button/checkbox the panel paints, so hit-tests stay aligned
//! with paint at all section-visibility / fill-type combinations.
//!
//! Pulled out of `property_panel_sections.rs` to keep that file
//! under the 800-line ceiling.

use crate::widgets::property_panel::{
    shape::{ShapeAction, ShapeLayout},
    shape_style, EffectSummary, FillSummary, PropertyPanelAction,
};
use crate::widgets::property_panel_fill::fill_row_height;
use crate::widgets::property_panel_inputs::{
    INPUT_HEIGHT, PAD_X, SECTION_GAP, SECTION_HEADER_HEIGHT,
};
use crate::widgets::property_panel_interactions::{
    interactions_section_height, push_interaction_action_rects, InteractionSummary,
};
use crate::widgets::property_panel_stroke::{
    push_stroke_action_rects, stroke_section_body_height, StrokeFieldsLayout,
};
use crate::{Point2D, Rect};
use op_editor_core::property_panel_state::InspectorDisclosure;
use op_editor_core::FillType;

pub(crate) use crate::widgets::property_panel_visibility::SectionCapabilities;
pub use crate::widgets::property_panel_visibility::{ComponentButtonState, VisibleSections};

pub use crate::widgets::property_panel_input_layout::{
    editable_input_rects, editable_input_rects_with_interactions,
};

pub use crate::widgets::property_panel_effects::{EFFECT_ROW_GAP, EFFECT_ROW_HEIGHT};
pub const COLOR_VARIABLE_MENU_W: f32 = 210.0;
pub const COLOR_VARIABLE_MENU_ROW_H: f32 = 32.0;
pub const COLOR_VARIABLE_MENU_PAD_Y: f32 = 6.0;

/// Total vertical space the Effects section consumes: the section
/// header plus one block per effect (or an 8 px filler when the node
/// has none). Paint (`paint_effects_section`) and the action-rect
/// walker both consult this so their y-math can never drift.
pub fn effects_section_height(effects: &[EffectSummary]) -> f32 {
    SECTION_HEADER_HEIGHT
        + if effects.is_empty() {
            8.0
        } else {
            effects
                .iter()
                .map(|effect| {
                    EFFECT_ROW_HEIGHT
                        + EFFECT_ROW_GAP
                        + super::property_panel_shader_body::effect_body_height(effect)
                })
                .sum::<f32>()
        }
}

/// Total vertical space the Fill section consumes: the section header
/// plus one row per fill (head row + body), plus the 12 px trailing
/// gap painted before the divider. `primary_stop_count` sizes the
/// primary fill's gradient body (the gradient-stop editor keys off the
/// primary fill). Mirrors the y-walk in `paint_fill_section`.
pub fn fills_section_height(
    fills: &[FillSummary],
    primary_stop_count: usize,
    primary_linear_editor: bool,
) -> f32 {
    let rows: f32 = fills
        .iter()
        .enumerate()
        .map(|(i, f)| fill_row_height(f, i == 0, primary_stop_count, primary_linear_editor))
        .sum();
    SECTION_HEADER_HEIGHT + rows + 12.0
}

/// State for the 5 Size checkboxes (fill / hug / clip).
#[derive(Debug, Clone, Copy)]
pub struct SizeFlags {
    pub fill_width: bool,
    pub fill_height: bool,
    pub hug_width: bool,
    pub hug_height: bool,
    pub clip_content: bool,
}

/// Height of the body that follows the head row in the Fill
/// section, per fill type. Used by every layout walker so the
/// y-offset of sections after Fill stays aligned with paint when
/// the user flips fill types.
pub fn fill_body_height(fill_type: FillType) -> f32 {
    // Legacy 2-stop assumption — kept for callers that don't yet
    // thread `stop_count`. Prefer `fill_body_height_with_stops`.
    fill_body_height_with_stops(fill_type, 2)
}

/// Stop-aware variant — accounts for the actual number of gradient
/// stops so adding / removing a stop reflows the panel correctly.
pub fn fill_body_height_with_stops(fill_type: FillType, stop_count: usize) -> f32 {
    let stops = stop_count.max(0);
    let stops_block = SECTION_HEADER_HEIGHT
        + stops as f32 * (INPUT_HEIGHT + 4.0)
        + if stops == 0 { 0.0 } else { 2.0 };
    match fill_type {
        FillType::Solid => INPUT_HEIGHT + 6.0,
        FillType::LinearGradient => INPUT_HEIGHT + 6.0 + stops_block + 6.0,
        FillType::RadialGradient => stops_block + 6.0,
        // The shader body depends on its authored source and parameters,
        // so only the per-fill summary can size it.
        FillType::MeshGradient | FillType::Shader => 0.0,
        FillType::Image => INPUT_HEIGHT + 6.0,
    }
}

/// Height consumed by the Layer section. Polygon adds a same-row
/// side-count field; ellipse adds a second row for arc controls.
pub fn layer_section_height(visible: VisibleSections) -> f32 {
    if !visible.opacity {
        return 0.0;
    }
    let extra_arc_row = if visible.ellipse_arc {
        INPUT_HEIGHT + 6.0
    } else {
        0.0
    };
    let extra_compositing_row = if visible.compositing {
        crate::widgets::property_panel_compositing::COMPOSITING_ROW_HEIGHT
    } else {
        0.0
    };
    SECTION_HEADER_HEIGHT + INPUT_HEIGHT + extra_arc_row + extra_compositing_row + 12.0
}

/// Rects of every clickable button / checkbox in the panel —
/// flex-layout 3 buttons, size-options 5 checkboxes. Same y-walk
/// math as `editable_input_rects` so paint + hit-test stay in
/// sync regardless of which sections are filtered.
pub fn action_button_rects(
    panel_rect: Rect,
    visible: VisibleSections,
    effects: &[EffectSummary],
    fills: &[FillSummary],
    interactions: &InteractionSummary,
) -> Vec<(PropertyPanelAction, Rect)> {
    action_button_rects_with_fill_picker(
        panel_rect,
        visible,
        effects,
        fills,
        interactions,
        false,
        0,
        false,
        false,
        false,
        false,
        false,
    )
}

/// The shared action-walker rect for the fill type dropdown at
/// `index`. Open fill-type overlays must anchor to this rect so
/// paint, hit-testing, and popup row actions stay in lockstep.
pub fn fill_type_toggle_action_rect(
    panel_rect: Rect,
    visible: VisibleSections,
    effects: &[EffectSummary],
    fills: &[FillSummary],
    index: usize,
    shader_gallery: bool,
) -> Option<Rect> {
    let actions = action_button_rects(
        panel_rect,
        visible,
        effects,
        fills,
        &InteractionSummary::default(),
    );
    if shader_gallery {
        if let Some((_, rect)) = actions.iter().find(|(action, _)| {
            matches!(action, PropertyPanelAction::OpenShaderSourcePicker(i) if *i == index)
        }) {
            return Some(*rect);
        }
    }
    actions.into_iter().find_map(|(action, rect)| {
        matches!(action, PropertyPanelAction::ToggleFillTypePicker(i) if i == index).then_some(rect)
    })
}

/// Height of one row in an Export-section inline select popup.
pub const EXPORT_PICKER_ROW_H: f32 = 30.0;

/// Total height (px) of the PropertyPanel's section content. The
/// scroll clamp uses it so the inspector cannot scroll past its
/// end. Computed as the furthest bottom edge across every action
/// rect + every editable-input rect (so it stays correct whichever
/// section happens to be last), plus a small trailing margin.
pub fn property_panel_content_height(
    panel_rect: Rect,
    visible: VisibleSections,
    effects: &[EffectSummary],
    fills: &[FillSummary],
    interactions: &InteractionSummary,
) -> f32 {
    let actions = action_button_rects_with_fill_picker(
        panel_rect,
        visible,
        effects,
        fills,
        interactions,
        false,
        0,
        false,
        false,
        false,
        false,
        false,
    );
    let inputs =
        editable_input_rects_with_interactions(panel_rect, visible, fills, effects, interactions);
    let summary_bottom = ShapeLayout::new(panel_rect, visible)
        .and_then(|layout| layout.mixed_typography())
        .map(|section| section.bottom());
    let bottom = actions
        .iter()
        .map(|(_, r)| r.origin.y + r.size.y)
        .chain(inputs.iter().map(|(_, r)| r.origin.y + r.size.y))
        .chain(summary_bottom)
        .fold(panel_rect.origin.y, f32::max);
    (bottom - panel_rect.origin.y) + 16.0
}

/// Same as `action_button_rects` but the picker-open flags add
/// hit-rects for popup rows that overlay later sections. Fill-type
/// rows use their dedicated viewport-aware overlay hit-test; the two
/// `export_*_picker_open` flags emit the Export section's inline
/// scale (3 rows) / format (5 rows) select popups. `effects` drives
/// the Effects section's per-effect "✕" and parameter-stepper rects
/// + that section's variable height.
#[allow(clippy::too_many_arguments)]
pub fn action_button_rects_with_fill_picker(
    panel_rect: Rect,
    visible: VisibleSections,
    effects: &[EffectSummary],
    fills: &[FillSummary],
    interactions: &InteractionSummary,
    _fill_picker_open: bool,
    _fill_type_picker_index: usize,
    font_picker_open: bool,
    font_weight_picker_open: bool,
    export_scale_picker_open: bool,
    export_format_picker_open: bool,
    padding_mode_popover_open: bool,
) -> Vec<(PropertyPanelAction, Rect)> {
    let x0 = panel_rect.origin.x;
    let w = panel_rect.size.x;
    let usable_w = w - PAD_X * 2.0;
    let half_w = (usable_w - 8.0) / 2.0;
    let mut out: Vec<(PropertyPanelAction, Rect)> = Vec::new();

    let shape_layout = ShapeLayout::new(panel_rect, visible);
    let mut y;
    if let Some(layout) = &shape_layout {
        out.extend(layout.action_rects(visible, interactions, padding_mode_popover_open));
        y = layout.styles;
    } else {
        let alignment =
            super::property_panel::move_alignment::aggregate_section(panel_rect, visible);
        if let Some(section) = alignment {
            out.extend(section.actions());
        }
        y = super::property_panel::move_alignment::aggregate_body_y(panel_rect, alignment);
        if visible.create_component {
            out.extend(crate::widgets::property_panel_instance::action_rects(
                x0,
                y,
                w,
                visible.component_button,
            ));
            y += crate::widgets::property_panel_inputs::create_component_block_height(
                visible.component_button,
            );
        }
        super::property_panel_variants::push_action_rects(&mut out, visible.variant_rows, x0, y, w);
        y += visible.variant_rows.height();
        if let Some(section) = super::property_panel::path_context::section(panel_rect, visible) {
            out.push(section.toggle());
        }
        if let Some(section) = super::property_panel::path_alignment::section(panel_rect, visible) {
            if visible.path_alignment.is_some_and(|p| p.enabled) {
                out.extend(section.actions());
            }
            y = section.bottom();
        }
        // Position section.
        y += SECTION_HEADER_HEIGHT;
        y += INPUT_HEIGHT + 6.0;
        if visible.corner_per_corner {
            out.push((
                PropertyPanelAction::ToggleCornerExpand,
                crate::widgets::property_panel_corner::uniform_and_toggle_rects(x0, y, w).1,
            ));
        }
        if visible.corner_radius && visible.corner_per_corner && visible.corner_expand {
            y += INPUT_HEIGHT
                + crate::widgets::property_panel_corner::CORNER_GRID_EXTRA_HEIGHT
                + 12.0;
        } else {
            y += INPUT_HEIGHT + 12.0;
        }
        y += SECTION_GAP;

        if visible.flex_layout {
            y += SECTION_HEADER_HEIGHT;
            crate::widgets::property_panel_flex::push_flex_action_rects(
                &mut out,
                x0,
                y,
                w,
                visible.flex_layout_mode,
                visible.layout_justify,
                padding_mode_popover_open,
                visible.touch_controls,
            );
            y += crate::widgets::property_panel_flex::flex_section_height(
                visible.flex_layout_mode,
                visible.padding_edit_mode,
                visible.touch_controls,
            ) - SECTION_HEADER_HEIGHT;
        }

        if visible.size_options {
            y += SECTION_HEADER_HEIGHT;
            // W/H remain editable in every sizing mode. Committing a number
            // switches only that axis back to fixed sizing.
            y += INPUT_HEIGHT + 10.0;
            let row_h = crate::widgets::property_panel_inputs::size_check_row_height(
                visible.touch_controls,
            );
            out.push((
                PropertyPanelAction::ToggleSizeFillWidth,
                Rect {
                    origin: Point2D::new(x0 + PAD_X, y),
                    size: Point2D::new(half_w, row_h),
                },
            ));
            out.push((
                PropertyPanelAction::ToggleSizeFillHeight,
                Rect {
                    origin: Point2D::new(x0 + PAD_X + half_w + 8.0, y),
                    size: Point2D::new(half_w, row_h),
                },
            ));
            y += row_h;
            out.push((
                PropertyPanelAction::ToggleSizeHugWidth,
                Rect {
                    origin: Point2D::new(x0 + PAD_X, y),
                    size: Point2D::new(half_w, row_h),
                },
            ));
            out.push((
                PropertyPanelAction::ToggleSizeHugHeight,
                Rect {
                    origin: Point2D::new(x0 + PAD_X + half_w + 8.0, y),
                    size: Point2D::new(half_w, row_h),
                },
            ));
            y += row_h;
            if visible.clip_content {
                out.push((
                    PropertyPanelAction::ToggleSizeClipContent,
                    Rect {
                        origin: Point2D::new(x0 + PAD_X, y),
                        size: Point2D::new(usable_w, row_h),
                    },
                ));
                y += row_h;
            }
            y += 12.0;
            y += SECTION_GAP;
        }

        if visible.icon {
            crate::widgets::property_panel_icon::push_icon_action_rects(&mut out, x0, y, w);
            y += crate::widgets::property_panel_icon::icon_section_height();
        }

        if visible.text {
            out.extend(crate::widgets::property_panel_text::text_action_rects(
                x0,
                y,
                usable_w,
                visible.touch_controls,
            ));
            // The font-family picker is an overlay now (searchable list,
            // `property_panel_typography.rs`) — its rows are hit-tested
            // BEFORE this walker, not emitted from it.
            let _ = font_picker_open;
            if font_weight_picker_open {
                out.extend(
                    crate::widgets::property_panel_text::font_weight_picker_action_rects(
                        x0,
                        y,
                        usable_w,
                        visible.touch_controls,
                    ),
                );
            }
            y += crate::widgets::property_panel_text::text_section_height(visible.touch_controls);
            y += SECTION_GAP;
        }

        if let Some(kind) = visible.widget {
            crate::widgets::property_panel_widget::push_widget_action_rects(
                &mut out,
                kind,
                visible.widget_checked,
                x0,
                y,
                usable_w,
            );
            y += crate::widgets::property_panel_widget::widget_section_height(kind);
            y += SECTION_GAP;
        }

        if visible.image {
            crate::widgets::property_panel_image_node::push_image_action_rects_with_video(
                &mut out,
                x0,
                y,
                w,
                visible.image_warning,
                visible.video,
            );
            y += crate::widgets::property_panel_image_node::image_section_height_with_video(
                visible.image_warning,
                visible.video,
            );
            y += SECTION_GAP;
        }
        if visible.video {
            crate::widgets::property_panel_video::push_video_action_rects(&mut out, x0, y, w);
            y += crate::widgets::property_panel_video::video_section_height();
        }
        if let Some(rows) = visible.generator {
            crate::widgets::property_panel_generator::push_generator_action_rects(
                &mut out, rows, x0, y, w,
            );
            y += crate::widgets::property_panel_generator::generator_section_height(rows);
        }

        if let Some(profile) = visible.path_appearance {
            let section =
                super::property_panel::path_appearance::Section::new(panel_rect, y, profile);
            section.push_actions(&mut out);
            y = section.bottom();
        } else if visible.opacity {
            if visible.compositing {
                let mut compositing_y = y + SECTION_HEADER_HEIGHT + INPUT_HEIGHT;
                if visible.ellipse_arc {
                    compositing_y += INPUT_HEIGHT + 6.0;
                }
                compositing_y += crate::widgets::property_panel_compositing::COMPOSITING_ROW_GAP;
                for (target, rect) in crate::widgets::property_panel_compositing::node_trigger_rects(
                    x0,
                    compositing_y,
                    w,
                ) {
                    out.push((PropertyPanelAction::ToggleCompositingPicker(target), rect));
                }
            }
            y += layer_section_height(visible);
            y += SECTION_GAP;
        }
    }
    if visible.shape.is_some_and(|p| p.note) {
        use super::property_panel::note;
        for (i, rect) in note::swatches(panel_rect, y).into_iter().enumerate() {
            out.push((
                PropertyPanelAction::Shape(ShapeAction::NoteColor(i as u8)),
                rect,
            ));
        }
        out.push((
            PropertyPanelAction::OpenColorPicker(op_editor_core::ColorTarget::Fill),
            note::color_trigger(panel_rect, y),
        ));
        y += note::HEIGHT;
    } else if visible.fill {
        let compact = shape_style::compact_fill(visible, fills);
        if shape_style::simple_fill(visible, fills) {
            out.push((
                PropertyPanelAction::Shape(ShapeAction::Toggle(InspectorDisclosure::Fill)),
                shape_style::fill_options(panel_rect, y, compact),
            ));
        }
        if compact {
            out.push((
                PropertyPanelAction::AddFill,
                shape_style::plus(panel_rect, y),
            ));
            if !fills.is_empty() {
                let row = shape_style::solid_row(panel_rect, y);
                out.push((
                    PropertyPanelAction::OpenColorPicker(op_editor_core::ColorTarget::Fill),
                    row.swatch,
                ));
                out.push((PropertyPanelAction::RemoveFill(0), row.remove));
            }
            y += shape_style::compact_fill_height(fills);
        } else {
            if shape_layout.is_some() {
                y += shape_style::STYLE_TOP_INSET;
            }
            y = crate::widgets::property_panel_input_layout::push_fill_action_rects(
                &mut out, panel_rect, visible, fills, y,
            );
            y += SECTION_GAP;
        }
    }
    if let Some(typography) = shape_layout.as_ref().and_then(ShapeLayout::typography) {
        out.extend(typography.actions());
        if font_weight_picker_open {
            out.extend(typography.weight_options());
        }
        y = typography.bottom();
    }
    if let Some(section) = shape_layout
        .as_ref()
        .and_then(ShapeLayout::mixed_typography)
    {
        y = section.bottom();
    }
    if let Some(profile) = visible
        .shape
        .filter(|profile| !profile.note && !profile.text() && !profile.mixed())
    {
        if profile.has_stroke {
            out.push((
                PropertyPanelAction::Shape(ShapeAction::SetStroke(false)),
                shape_style::stroke_remove(panel_rect, y),
            ));
            y += shape_style::STYLE_TOP_INSET;
        } else {
            out.push((
                PropertyPanelAction::Shape(ShapeAction::SetStroke(true)),
                shape_style::plus(panel_rect, y),
            ));
            y += super::property_panel::shape::COLLAPSED;
        }
    }
    if let Some(profile) = visible.path_stroke {
        let layout = super::property_panel::path_stroke::Layout::new(panel_rect, y, profile);
        out.extend(layout.actions(
            visible.color_variable_count > 0 || visible.stroke_variable_bound,
            visible.stroke_variable_bound,
            visible.touch_controls,
        ));
        y = layout.bottom();
    } else if visible.stroke && visible.shape.is_none_or(|profile| profile.has_stroke) {
        // Mirrors paint_stroke_section: header + hex/width row + side grid.
        let section_y = y;
        push_stroke_action_rects(
            &mut out,
            x0,
            section_y,
            w,
            visible.stroke_mode_popover_open,
            visible.touch_controls,
        );
        y += SECTION_HEADER_HEIGHT;
        // The stroke hex row's leading colour swatch opens the picker.
        let show_var = visible.color_variable_count > 0 || visible.stroke_variable_bound;
        let fields = StrokeFieldsLayout::new(
            x0,
            y,
            w,
            visible.stroke_edit_mode,
            show_var,
            visible.open_stroke_cap,
        );
        if !visible.stroke_variable_bound {
            out.push((
                PropertyPanelAction::OpenColorPicker(op_editor_core::ColorTarget::Stroke),
                Rect {
                    origin: fields.paint.origin,
                    size: Point2D::new(
                        crate::widgets::property_panel_inputs::color_swatch_action_width(
                            visible.touch_controls,
                        ),
                        fields.paint.size.y,
                    ),
                },
            ));
        }
        if let Some(variable) = fields.variable {
            out.push((
                PropertyPanelAction::ToggleColorVariablePicker(op_editor_core::ColorTarget::Stroke),
                variable,
            ));
        }
        y += stroke_section_body_height(visible.stroke_edit_mode, visible.open_stroke_cap);
        y += SECTION_GAP;
    }
    if visible.effects && shape_layout.is_some() && effects.is_empty() {
        out.push((
            PropertyPanelAction::ToggleEffectAddPicker,
            shape_style::plus(panel_rect, y),
        ));
        y += super::property_panel::shape::COLLAPSED;
    } else if visible.effects {
        if shape_layout.is_some() {
            y += shape_style::STYLE_TOP_INSET;
        }
        // Mirrors `paint_effects_section`: header + one block per
        // effect. The header's "+" opens the effect add-menu.
        let plus = crate::widgets::property_panel_inputs::section_add_target(
            x0,
            y,
            w,
            visible.touch_controls,
        );
        out.push((PropertyPanelAction::ToggleEffectAddPicker, plus));
        y += SECTION_HEADER_HEIGHT;
        for (ei, eff) in super::property_panel_effects::display_effects(effects) {
            let rects = crate::widgets::property_panel_effects::effect_row_rects(
                x0,
                y,
                w,
                visible.touch_controls,
            );
            out.push((PropertyPanelAction::RemoveEffect(ei), rects.remove));
            out.push((
                PropertyPanelAction::SetEffectVisible(ei, !eff.visible),
                rects.eye,
            ));
            if let Some(name) = super::property_panel_effects::effect_inspector_trigger(
                rects,
                eff,
                visible.touch_controls,
            ) {
                out.push((PropertyPanelAction::OpenInnerShadow(ei), name));
            }
            if eff.kind.is_shader() {
                let [up, down] = crate::widgets::property_panel_effects::effect_order_rects(rects);
                if eff.visible && eff.kind == super::property_panel::EffectKind::ShaderAsciiMotion {
                    out.push((
                        PropertyPanelAction::OpenAsciiMotionPane(ei),
                        Rect::xywh(
                            rects.row.origin.x,
                            y,
                            up.origin.x - rects.row.origin.x,
                            rects.row.size.y,
                        ),
                    ));
                }
                let moves = super::property_panel_effects::effect_display_moves(effects, ei);
                for (rect, to) in [up, down].into_iter().zip(moves) {
                    if let Some(to) = to {
                        out.push((PropertyPanelAction::MoveEffect { from: ei, to }, rect));
                    }
                }
                y += EFFECT_ROW_HEIGHT
                    + EFFECT_ROW_GAP
                    + super::property_panel_shader_body::effect_body_height(eff);
                continue;
            }
            if super::property_panel_effects::effect_uses_full_name(eff, visible.touch_controls) {
                y += EFFECT_ROW_HEIGHT + EFFECT_ROW_GAP;
                continue;
            }
            let field = if eff.kind.is_shadow() {
                op_editor_core::EffectField::Blur
            } else {
                op_editor_core::EffectField::Radius
            };
            out.push((
                PropertyPanelAction::AdjustEffectParam {
                    effect: ei,
                    field,
                    new_value: eff.blur,
                },
                rects.slider,
            ));
            y += EFFECT_ROW_HEIGHT + EFFECT_ROW_GAP;
        }
        if effects.is_empty() {
            y += 8.0;
        }
        y += SECTION_GAP;
    }
    if visible.interactions && shape_layout.is_none() {
        // The Motion section sits directly above Interactions.
        crate::widgets::property_panel_motion::push_motion_action_rects(
            &mut out,
            &interactions.motion,
            x0,
            y,
            w,
        );
        y += crate::widgets::property_panel_motion::motion_section_height(&interactions.motion);
        push_interaction_action_rects(&mut out, interactions, x0, y, w);
        y += interactions_section_height(interactions);
    }
    if let Some(profile) = visible.shape.filter(|profile| profile.code) {
        shape_style::push_code_action(&mut out, panel_rect, y, profile);
        y += shape_style::code_height(profile);
    }
    if visible.export {
        // Export section: header + a row of two dropdowns (scale on
        // the left, format on the right) mirroring
        // `paint_export_section`. Each dropdown is its own toggle
        // rect; when its inline select popup is open the option rows
        // are emitted too. `hit_test_action` walks the result in
        // `rev()`, so a popup-row hit is tested before its toggle.
        let [scale_rect, format_rect, button_rect] = if shape_layout.is_some() {
            shape_style::export_rows(panel_rect, y)
        } else {
            let y = y + SECTION_HEADER_HEIGHT;
            [
                Rect::xywh(x0 + PAD_X, y, half_w, INPUT_HEIGHT),
                Rect::xywh(x0 + PAD_X + half_w + 8.0, y, half_w, INPUT_HEIGHT),
                Rect::xywh(x0 + PAD_X, y + INPUT_HEIGHT + 12.0, usable_w, INPUT_HEIGHT),
            ]
        };
        out.push((PropertyPanelAction::ToggleExportScalePicker, scale_rect));
        out.push((PropertyPanelAction::ToggleExportFormatPicker, format_rect));
        out.push((PropertyPanelAction::ExportImageNow, button_rect));
        // The Export section is the last section, pinned to the
        // bottom of the panel — so its select popups open UPWARD,
        // stacking their option rows directly above the dropdown.
        // Opening downward would clip the rows at the panel edge.
        // `paint_select_popup` derives the popup background from the
        // first / last row rect, so it follows whatever rows emit
        // here. `first_row_y` is placed so the background's bottom
        // edge lands `4 px` above the dropdown (matches the `6 px`
        // top/bottom padding `paint_select_popup` adds).
        if export_scale_picker_open {
            let count = 3.0;
            let first_row_y = scale_rect.origin.y - 4.0 - 6.0 - count * EXPORT_PICKER_ROW_H;
            for (i, scale) in [1.0_f32, 2.0, 3.0].into_iter().enumerate() {
                out.push((
                    PropertyPanelAction::SetExportScale(scale),
                    Rect {
                        origin: Point2D::new(
                            scale_rect.origin.x,
                            first_row_y + i as f32 * EXPORT_PICKER_ROW_H,
                        ),
                        size: Point2D::new(scale_rect.size.x, EXPORT_PICKER_ROW_H),
                    },
                ));
            }
        }
        if export_format_picker_open {
            let formats: Vec<_> = [
                op_editor_core::ExportFormat::Png,
                op_editor_core::ExportFormat::Jpeg,
                op_editor_core::ExportFormat::Webp,
                op_editor_core::ExportFormat::Svg,
            ]
            .into_iter()
            .filter(|format| format.is_implemented())
            .collect();
            let count = formats.len() as f32;
            let first_row_y = format_rect.origin.y - 4.0 - 6.0 - count * EXPORT_PICKER_ROW_H;
            for (i, fmt) in formats.into_iter().enumerate() {
                out.push((
                    PropertyPanelAction::SetExportFormat(fmt),
                    Rect {
                        origin: Point2D::new(
                            format_rect.origin.x,
                            first_row_y + i as f32 * EXPORT_PICKER_ROW_H,
                        ),
                        size: Point2D::new(format_rect.size.x, EXPORT_PICKER_ROW_H),
                    },
                ));
            }
        }
    }

    out
}
