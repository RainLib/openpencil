//! Editable-input rect walker for the property panel.
//!
//! Split from `property_panel_layout.rs` so the action-rect walker
//! and input-rect walker stay under the repository file-size cap.

use crate::widgets::property_panel::{
    shape::ShapeLayout, shape_style, EffectSummary, FillSummary, PropertyPanelAction,
};
use crate::widgets::property_panel_fill::{display_fills, fill_head_rects, fill_row_body_height};
use crate::widgets::property_panel_inputs::{
    COLOR_VARIABLE_BUTTON_W, COLOR_VARIABLE_GAP, INPUT_HEIGHT, PAD_X, SECTION_GAP,
    SECTION_HEADER_HEIGHT,
};
use crate::widgets::property_panel_layout::VisibleSections;
use crate::widgets::property_panel_stroke::{stroke_side_input_rects, StrokeFieldsLayout};
use crate::{Point2D, Rect};
use op_editor_core::{FillType, PropertyFocus};

/// Emit `(GradientStopHex, rect)` + `(GradientStopOffset, rect)`
/// pairs for `stop_count` rows starting at `*y`, advancing `y` past
/// the last row. Geometry mirrors `paint_fill_gradient_body`'s row
/// layout so click targets land on the boxes the user sees.
fn push_gradient_stop_rects(
    rects: &mut Vec<(PropertyFocus, Rect)>,
    x0: f32,
    y: &mut f32,
    usable_w: f32,
    stop_count: usize,
) {
    let pct_w = 56.0;
    let remove_w = if stop_count > 2 { 26.0 } else { 0.0 };
    let remove_gap = if stop_count > 2 { 6.0 } else { 0.0 };
    let hex_w = usable_w - pct_w - 8.0 - remove_w - remove_gap;
    for index in 0..stop_count {
        rects.push((
            PropertyFocus::GradientStopHex(index),
            Rect {
                origin: Point2D::new(x0 + PAD_X, *y),
                size: Point2D::new(hex_w, INPUT_HEIGHT),
            },
        ));
        rects.push((
            PropertyFocus::GradientStopOffset(index),
            Rect {
                origin: Point2D::new(x0 + PAD_X + hex_w + 8.0, *y),
                size: Point2D::new(pct_w, INPUT_HEIGHT),
            },
        ));
        *y += INPUT_HEIGHT + 4.0;
    }
}

/// On-screen rects of every editable input. Same y walk as
/// `action_button_rects` so paint + hit-test stay aligned.
pub fn editable_input_rects(
    panel_rect: Rect,
    visible: VisibleSections,
    fills: &[FillSummary],
    effects: &[EffectSummary],
) -> Vec<(PropertyFocus, Rect)> {
    editable_input_rects_with_interactions(
        panel_rect,
        visible,
        fills,
        effects,
        &crate::widgets::property_panel_interactions::InteractionSummary::default(),
    )
}

/// [`editable_input_rects`] plus the Interactions section's free-text
/// parameter inputs, which depend on the authored `events` rows.
pub fn editable_input_rects_with_interactions(
    panel_rect: Rect,
    visible: VisibleSections,
    fills: &[FillSummary],
    effects: &[EffectSummary],
    interactions: &crate::widgets::property_panel_interactions::InteractionSummary,
) -> Vec<(PropertyFocus, Rect)> {
    let x0 = panel_rect.origin.x;
    let w = panel_rect.size.x;
    let usable_w = w - PAD_X * 2.0;
    let half_w = (usable_w - 8.0) / 2.0;

    let shape_layout = ShapeLayout::new(panel_rect, visible);
    let mut y;
    let mut rects;
    if let Some(layout) = &shape_layout {
        rects = layout.input_rects(visible, interactions);
        y = layout.styles;
    } else {
        let alignment =
            super::property_panel::move_alignment::aggregate_section(panel_rect, visible);
        y = super::property_panel::move_alignment::aggregate_body_y(panel_rect, alignment);
        if visible.create_component {
            // Variant-aware: the instance pair adds a second button row.
            y += crate::widgets::property_panel_inputs::create_component_block_height(
                visible.component_button,
            );
        }
        let variant_y = y;
        y += SECTION_HEADER_HEIGHT + visible.variant_rows.height();
        rects = super::property_panel::path_context::section(panel_rect, visible)
            .and_then(|s| s.input())
            .into_iter()
            .collect();
        if let Some(section) = super::property_panel::path_alignment::section(panel_rect, visible) {
            y = section.bottom() + SECTION_HEADER_HEIGHT;
        }
        let x_rect = Rect {
            origin: Point2D::new(x0 + PAD_X, y),
            size: Point2D::new(half_w, INPUT_HEIGHT),
        };
        let y_rect = Rect {
            origin: Point2D::new(x0 + PAD_X + half_w + 8.0, y),
            size: Point2D::new(half_w, INPUT_HEIGHT),
        };
        y += INPUT_HEIGHT + 6.0;
        let rotation_rect = Rect {
            origin: Point2D::new(x0 + PAD_X, y),
            size: Point2D::new(half_w, INPUT_HEIGHT),
        };
        let per_corner_expanded =
            visible.corner_radius && visible.corner_per_corner && visible.corner_expand;
        let radius_rect = (visible.corner_radius && !per_corner_expanded).then_some(
            if visible.corner_per_corner {
                crate::widgets::property_panel_corner::uniform_and_toggle_rects(x0, y, w).0
            } else {
                Rect {
                    origin: Point2D::new(x0 + PAD_X + half_w + 8.0, y),
                    size: Point2D::new(half_w, INPUT_HEIGHT),
                }
            },
        );
        y += INPUT_HEIGHT;
        rects.extend([
            (PropertyFocus::PositionX, x_rect),
            (PropertyFocus::PositionY, y_rect),
            (PropertyFocus::Rotation, rotation_rect),
        ]);
        visible
            .variant_rows
            .push_input_rects(&mut rects, x0, variant_y, w);
        if let Some(radius_rect) = radius_rect {
            rects.push((PropertyFocus::PositionR, radius_rect));
        }
        if per_corner_expanded {
            rects.extend(crate::widgets::property_panel_corner::input_rects(x0, y, w));
            y += crate::widgets::property_panel_corner::CORNER_GRID_EXTRA_HEIGHT;
        }
        y += 12.0;
        y += SECTION_GAP;
        if visible.flex_layout {
            crate::widgets::property_panel_flex::push_flex_input_rects(
                &mut rects,
                x0,
                y,
                w,
                visible.flex_layout_mode,
                visible.layout_justify,
                visible.padding_edit_mode,
                visible.touch_controls,
            );
            y += crate::widgets::property_panel_flex::flex_section_height(
                visible.flex_layout_mode,
                visible.padding_edit_mode,
                visible.touch_controls,
            );
        }
        if visible.size_options {
            y += SECTION_HEADER_HEIGHT;
            rects.push((
                PropertyFocus::SizeW,
                Rect {
                    origin: Point2D::new(x0 + PAD_X, y),
                    size: Point2D::new(half_w, INPUT_HEIGHT),
                },
            ));
            rects.push((
                PropertyFocus::SizeH,
                Rect {
                    origin: Point2D::new(x0 + PAD_X + half_w + 8.0, y),
                    size: Point2D::new(half_w, INPUT_HEIGHT),
                },
            ));
            y += INPUT_HEIGHT + 10.0;
            let check_h = crate::widgets::property_panel_inputs::size_check_row_height(
                visible.touch_controls,
            );
            y += check_h * if visible.clip_content { 3.0 } else { 2.0 };
            y += 12.0;
            y += SECTION_GAP;
        }
        if visible.icon {
            y += crate::widgets::property_panel_icon::icon_section_height();
        }
        if visible.text {
            crate::widgets::property_panel_text::push_text_input_rects(
                &mut rects,
                x0,
                y,
                usable_w,
                visible.touch_controls,
            );
            y += crate::widgets::property_panel_text::text_section_height(visible.touch_controls);
            y += SECTION_GAP;
        }
        if let Some(kind) = visible.widget {
            crate::widgets::property_panel_widget::push_widget_input_rects(
                &mut rects, kind, x0, y, usable_w,
            );
            y += crate::widgets::property_panel_widget::widget_section_height(kind);
            y += SECTION_GAP;
        }
        if visible.image {
            y += crate::widgets::property_panel_image_node::image_section_height_with_video(
                visible.image_warning,
                visible.video,
            );
            y += SECTION_GAP;
        }
        if visible.video {
            crate::widgets::property_panel_video::push_video_input_rects(&mut rects, x0, y, w);
            y += crate::widgets::property_panel_video::video_section_height();
        }
        if let Some(rows) = visible.generator {
            crate::widgets::property_panel_generator::push_generator_input_rects(
                &mut rects, rows, x0, y, w,
            );
            y += crate::widgets::property_panel_generator::generator_section_height(rows);
        }
        if let Some(profile) = visible.path_appearance {
            let section =
                super::property_panel::path_appearance::Section::new(panel_rect, y, profile);
            rects.extend(section.input());
            y = section.bottom();
        } else if visible.opacity {
            y += SECTION_HEADER_HEIGHT;
            rects.push((
                PropertyFocus::Opacity,
                Rect {
                    origin: Point2D::new(x0 + PAD_X, y),
                    size: Point2D::new(
                        crate::widgets::property_panel_layer::opacity_input_width(
                            w,
                            visible.polygon_sides,
                            visible.touch_controls,
                        ),
                        INPUT_HEIGHT,
                    ),
                },
            ));
            if visible.polygon_sides {
                rects.push((
                    PropertyFocus::PolygonSides,
                    Rect {
                        origin: Point2D::new(x0 + PAD_X + half_w + 8.0, y),
                        size: Point2D::new(half_w, INPUT_HEIGHT),
                    },
                ));
            }
            y += INPUT_HEIGHT;
            if visible.ellipse_arc {
                y += 6.0;
                let col_w = (usable_w - 12.0) / 3.0;
                let focuses = [
                    PropertyFocus::EllipseStart,
                    PropertyFocus::EllipseSweep,
                    PropertyFocus::EllipseInnerRadius,
                ];
                for (i, focus) in focuses.into_iter().enumerate() {
                    rects.push((
                        focus,
                        Rect {
                            origin: Point2D::new(x0 + PAD_X + i as f32 * (col_w + 6.0), y),
                            size: Point2D::new(col_w, INPUT_HEIGHT),
                        },
                    ));
                }
                y += INPUT_HEIGHT;
            }
            if visible.compositing {
                y += crate::widgets::property_panel_compositing::COMPOSITING_ROW_HEIGHT;
            }
            y += 12.0;
            y += SECTION_GAP;
        }
    }
    if visible.shape.is_some_and(|p| p.note) {
        use super::property_panel::note;
        rects.push((PropertyFocus::FillHex(0), note::color_field(panel_rect, y)));
        y += note::HEIGHT;
    } else if visible.fill && shape_style::compact_fill(visible, fills) {
        if !fills.is_empty() {
            let row = shape_style::solid_row(panel_rect, y);
            rects.extend([
                (PropertyFocus::FillHex(0), row.hex),
                (PropertyFocus::FillOpacity(0), row.opacity),
            ]);
        }
        y += shape_style::compact_fill_height(fills);
    } else if visible.fill {
        if shape_layout.is_some() {
            y += shape_style::STYLE_TOP_INSET;
        }
        y += SECTION_HEADER_HEIGHT;
        let primary_stop_count = visible.gradient_stop_count;
        for (fi, fill) in display_fills(fills) {
            let is_primary = fi == 0;
            let fill_type = fill.fill_type;
            // Head row: per-fill opacity input (the `%` box).
            rects.push((
                PropertyFocus::FillOpacity(fi),
                fill_head_rects(x0, y, w, visible.touch_controls, fi, fills.len()).opacity,
            ));
            y += INPUT_HEIGHT + 6.0;
            match fill_type {
                FillType::Solid => {
                    let show_var = is_primary
                        && (visible.color_variable_count > 0 || visible.fill_variable_bound);
                    let variable_w = if show_var {
                        COLOR_VARIABLE_BUTTON_W + COLOR_VARIABLE_GAP
                    } else {
                        0.0
                    };
                    // A variable-bound primary fill paints a `$name` chip,
                    // not an editable hex input.
                    if !(is_primary && visible.fill_variable_bound) {
                        rects.push((
                            PropertyFocus::FillHex(fi),
                            Rect {
                                origin: Point2D::new(x0 + PAD_X, y),
                                size: Point2D::new(usable_w - variable_w, INPUT_HEIGHT),
                            },
                        ));
                    }
                }
                // Gradient / image bodies only paint editable inputs for
                // the primary fill (they key off `fills[0]`).
                FillType::LinearGradient if is_primary => {
                    rects.push((
                        PropertyFocus::GradientAngle,
                        Rect {
                            origin: Point2D::new(x0 + PAD_X, y),
                            size: Point2D::new(usable_w, INPUT_HEIGHT),
                        },
                    ));
                    if !visible.primary_linear_editor {
                        let mut stop_y = y + INPUT_HEIGHT + 6.0 + SECTION_HEADER_HEIGHT;
                        push_gradient_stop_rects(
                            &mut rects,
                            x0,
                            &mut stop_y,
                            usable_w,
                            visible.gradient_stop_count,
                        );
                    }
                }
                FillType::RadialGradient if is_primary => {
                    let mut stop_y = y + SECTION_HEADER_HEIGHT;
                    push_gradient_stop_rects(
                        &mut rects,
                        x0,
                        &mut stop_y,
                        usable_w,
                        visible.gradient_stop_count,
                    );
                }
                FillType::Shader => {
                    if let Some(shader) = &fill.shader {
                        super::property_panel_shader_body::push_inputs(
                            &mut rects, fi, shader, x0, y, w,
                        );
                    }
                }
                // Mesh has no editable inputs (per-vertex editing deferred).
                FillType::LinearGradient
                | FillType::RadialGradient
                | FillType::MeshGradient
                | FillType::Image => {}
            }
            y += fill_row_body_height(
                fill,
                is_primary,
                primary_stop_count,
                visible.primary_linear_editor,
            );
        }
        y += 12.0;
        y += SECTION_GAP;
    }
    if let Some(typography) = shape_layout.as_ref().and_then(ShapeLayout::typography) {
        rects.extend(typography.inputs());
        y = typography.bottom();
    }
    if let Some(typography) = shape_layout
        .as_ref()
        .and_then(ShapeLayout::mixed_typography)
    {
        // Fields were already emitted by ShapeLayout::input_rects.
        y = typography.bottom();
    }
    if let Some(profile) = visible.path_stroke {
        let layout = super::property_panel::path_stroke::Layout::new(panel_rect, y, profile);
        rects.extend(layout.inputs(
            visible.color_variable_count > 0 || visible.stroke_variable_bound,
            visible.stroke_variable_bound,
        ));
        y = layout.bottom();
    } else if visible.stroke && visible.shape.is_some_and(|profile| !profile.has_stroke) {
        y += super::property_panel::shape::COLLAPSED;
    } else if visible.stroke {
        if shape_layout.is_some() {
            y += shape_style::STYLE_TOP_INSET;
        }
        y += SECTION_HEADER_HEIGHT;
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
            rects.push((PropertyFocus::StrokeHex, fields.paint));
        }
        if let Some(width) = fields.width {
            rects.push((PropertyFocus::StrokeWidth, width));
        }
        rects.extend(stroke_side_input_rects(x0, y, w, visible.stroke_edit_mode));
        y += crate::widgets::property_panel_stroke::stroke_section_body_height(
            visible.stroke_edit_mode,
            visible.open_stroke_cap,
        );
        y += SECTION_GAP;
    }
    if visible.effects && shape_layout.is_some() && effects.is_empty() {
        y += super::property_panel::shape::COLLAPSED;
    } else if visible.effects {
        if shape_layout.is_some() {
            y += shape_style::STYLE_TOP_INSET;
        }
        y += SECTION_HEADER_HEIGHT;
        for (index, effect) in super::property_panel_effects::display_effects(effects) {
            let row = crate::widgets::property_panel_effects::effect_row_rects(
                x0,
                y,
                w,
                visible.touch_controls,
            );
            if !effect.kind.is_shader()
                && !super::property_panel_effects::effect_uses_full_name(
                    effect,
                    visible.touch_controls,
                )
            {
                rects.push((PropertyFocus::EffectRadius(index), row.value));
            }
            y += crate::widgets::property_panel_effects::EFFECT_ROW_HEIGHT
                + crate::widgets::property_panel_effects::EFFECT_ROW_GAP;
            super::property_panel_shader_body::push_effect_inputs(
                &mut rects, effect, index, x0, y, w,
            );
            y += super::property_panel_shader_body::effect_body_height(effect);
        }
        if effects.is_empty() {
            y += 8.0;
        }
        y += SECTION_GAP;
    }
    if visible.interactions && shape_layout.is_none() {
        // The Motion section sits directly above Interactions.
        crate::widgets::property_panel_motion::push_motion_input_rects(
            &mut rects,
            &interactions.motion,
            x0,
            y,
            w,
        );
        let y =
            y + crate::widgets::property_panel_motion::motion_section_height(&interactions.motion);
        crate::widgets::property_panel_interactions::push_interaction_input_rects(
            &mut rects,
            interactions,
            x0,
            y,
            w,
        );
    }
    rects
}

/// Push the Fill section's action rects (header "+", per-fill type
/// dropdown / × / colour-swatch + gradient-stop /
/// image-popover affordances) starting at `*y`'s row, returning the y
/// just past the section's trailing 12 px gap (the caller adds the
/// `SECTION_GAP`). Split out of `action_button_rects_with_fill_picker`
/// for the 800-line cap; the y-walk mirrors `paint_one_fill`.
pub(crate) fn push_fill_action_rects(
    out: &mut Vec<(PropertyPanelAction, Rect)>,
    panel_rect: Rect,
    visible: VisibleSections,
    fills: &[FillSummary],
    mut y: f32,
) -> f32 {
    let x0 = panel_rect.origin.x;
    let w = panel_rect.size.x;
    let usable_w = w - PAD_X * 2.0;
    // Header "+" appends a fill (TS-style stacked list).
    out.push((
        PropertyPanelAction::AddFill,
        crate::widgets::property_panel_inputs::section_add_target(x0, y, w, visible.touch_controls),
    ));
    if visible.path_fill_rule.is_some() {
        for (rule, rect) in crate::widgets::property_panel_fill::fill_rule_segment_rects(x0, y, w) {
            out.push((PropertyPanelAction::SetFillRule(rule), rect));
        }
    }
    y += SECTION_HEADER_HEIGHT;
    let primary_stop_count = visible.gradient_stop_count;
    // One row per fill — mirror `paint_one_fill`'s y-walk.
    for (fi, fill) in display_fills(fills) {
        let is_primary = fi == 0;
        let fill_type = fill.fill_type;
        // Head row: type dropdown + opacity + adjacent reorder / remove controls.
        let head = fill_head_rects(x0, y, w, visible.touch_controls, fi, fills.len());
        let live_entry =
            is_primary && visible.primary_linear_editor && fill_type == FillType::LinearGradient;
        let dropdown_rect = if live_entry {
            let entry = super::property_panel_fill::primary_linear_entry(&head);
            out.push((PropertyPanelAction::TogglePrimaryLinearGradient, entry));
            let x = head.dropdown.origin.x.max(entry.origin.x + entry.size.x);
            Rect::xywh(
                x,
                head.dropdown.origin.y,
                (head.dropdown.origin.x + head.dropdown.size.x - x).max(0.0),
                head.dropdown.size.y,
            )
        } else {
            head.dropdown
        };
        out.push((PropertyPanelAction::ToggleFillTypePicker(fi), dropdown_rect));
        if fi > 0 {
            out.push((
                PropertyPanelAction::MoveFill {
                    from: fi,
                    to: fi - 1,
                },
                head.move_up,
            ));
        }
        if fi + 1 < fills.len() {
            out.push((
                PropertyPanelAction::MoveFill {
                    from: fi,
                    to: fi + 1,
                },
                head.move_down,
            ));
        }
        out.push((PropertyPanelAction::RemoveFill(fi), head.remove));
        y += INPUT_HEIGHT + 6.0; // head row
                                 // Body action rects, keyed off this fill's type.
        match fill_type {
            FillType::Solid => {
                // Solid body: leading swatch opens the colour picker
                // (the hex-input focus hit-test runs after this, so a
                // swatch click opens the picker instead of focusing).
                if is_primary {
                    let show_var = visible.color_variable_count > 0 || visible.fill_variable_bound;
                    let variable_w = if show_var {
                        COLOR_VARIABLE_BUTTON_W + COLOR_VARIABLE_GAP
                    } else {
                        0.0
                    };
                    let hex_w = usable_w - variable_w;
                    if !visible.fill_variable_bound {
                        out.push((
                            PropertyPanelAction::OpenColorPicker(op_editor_core::ColorTarget::Fill),
                            Rect {
                                origin: Point2D::new(x0 + PAD_X, y),
                                size: Point2D::new(
                                    crate::widgets::property_panel_inputs::color_swatch_action_width(
                                        visible.touch_controls,
                                    ),
                                    INPUT_HEIGHT,
                                ),
                            },
                        ));
                    }
                    if show_var {
                        let var_rect = Rect {
                            origin: Point2D::new(x0 + PAD_X + hex_w + COLOR_VARIABLE_GAP, y),
                            size: Point2D::new(COLOR_VARIABLE_BUTTON_W, INPUT_HEIGHT),
                        };
                        out.push((
                            PropertyPanelAction::ToggleColorVariablePicker(
                                op_editor_core::ColorTarget::Fill,
                            ),
                            var_rect,
                        ));
                    }
                } else {
                    // Non-primary solid: swatch opens a picker bound to
                    // THIS fill (no colour-variable button — the variable
                    // subsystem keys off the primary fill).
                    out.push((
                        PropertyPanelAction::OpenFillColorPicker(fi),
                        Rect {
                            origin: Point2D::new(x0 + PAD_X, y),
                            size: Point2D::new(
                                crate::widgets::property_panel_inputs::color_swatch_action_width(
                                    visible.touch_controls,
                                ),
                                INPUT_HEIGHT,
                            ),
                        },
                    ));
                }
            }
            // Gradient / image bodies key off the primary fill, so only
            // the primary fill emits their action rects (the non-primary
            // head row's dropdown is enough to retype it).
            FillType::Image if is_primary => {
                out.push((
                    PropertyPanelAction::ToggleImageFillPopover,
                    Rect {
                        origin: Point2D::new(x0 + PAD_X, y),
                        size: Point2D::new(usable_w, INPUT_HEIGHT),
                    },
                ));
            }
            FillType::LinearGradient | FillType::RadialGradient if is_primary && !live_entry => {
                let mut stop_y = y;
                if fill_type == FillType::LinearGradient {
                    stop_y += INPUT_HEIGHT + 6.0; // Angle row above the stops header.
                }
                out.push((
                    PropertyPanelAction::AddGradientStop,
                    crate::widgets::property_panel_inputs::section_add_target(
                        x0,
                        stop_y,
                        w,
                        visible.touch_controls,
                    ),
                ));
                stop_y += SECTION_HEADER_HEIGHT; // 色标 header
                for index in 0..visible.gradient_stop_count {
                    out.push((
                        PropertyPanelAction::OpenColorPicker(
                            op_editor_core::ColorTarget::GradientStop(index),
                        ),
                        Rect {
                            origin: Point2D::new(x0 + PAD_X, stop_y),
                            size: Point2D::new(
                                crate::widgets::property_panel_inputs::color_swatch_action_width(
                                    visible.touch_controls,
                                ),
                                INPUT_HEIGHT,
                            ),
                        },
                    ));
                    if visible.gradient_stop_count > 2 {
                        out.push((
                            PropertyPanelAction::RemoveGradientStop(index),
                            Rect {
                                origin: Point2D::new(x0 + w - PAD_X - 22.0, stop_y),
                                size: Point2D::new(28.0, INPUT_HEIGHT),
                            },
                        ));
                    }
                    stop_y += INPUT_HEIGHT + 4.0;
                }
            }
            FillType::Shader => out.push((
                PropertyPanelAction::OpenShaderSourcePicker(fi),
                super::property_panel_shader_body::source_trigger_rect(x0, y, w),
            )),
            // Mesh emits no body action rects (per-vertex editing deferred).
            FillType::LinearGradient
            | FillType::RadialGradient
            | FillType::MeshGradient
            | FillType::Image => {}
        }
        let blend_y = y + crate::widgets::property_panel_fill::fill_content_body_height(
            fill,
            is_primary,
            primary_stop_count,
            visible.primary_linear_editor,
        );
        out.push((
            PropertyPanelAction::ToggleCompositingPicker(
                crate::widgets::property_panel_action::CompositingTarget::FillBlend(fi),
            ),
            crate::widgets::property_panel_compositing::fill_trigger_rect(x0, blend_y, w),
        ));
        y += fill_row_body_height(
            fill,
            is_primary,
            primary_stop_count,
            visible.primary_linear_editor,
        );
    }
    y + 12.0 // trailing gap before the divider
}
