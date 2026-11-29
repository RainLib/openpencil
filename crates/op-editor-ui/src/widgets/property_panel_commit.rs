//! PropertyPanel draft lifecycle — both ends of it.
//!
//! * `property_focus_initial` seeds the shared `property_input` draft
//!   from the panel snapshot when a row takes focus.
//! * `commit_*_focus` is the blur / Enter path that turns that draft
//!   back into a document write.
//!
//! Both hosts carried byte-identical copies of all three in
//! `widget_host/property_input_dispatch.rs` / `press_helpers.rs`. They
//! are pure work over the panel's `PropertyFocus` vocabulary, the
//! `PropertyPanel` snapshot, and this crate's hex / number helpers, so
//! they live here; the hosts keep only the surrounding glue (the
//! variables-panel commits that run first, and `mark_dirty`).
//!
//! Both paths use the same displayed defaults so a focus alone need not
//! materialize an unstyled field.

use jian_ops_schema::node::PenNode;
use op_editor_core::{EditorState, PenNodeExt, PropertyFocus};

use super::property_panel_shader_model::{self as shader, ShaderEditError};
use crate::util::{
    color_to_hex, color_to_hex_with_alpha, format_canvas_geometry_number, format_panel_number,
    format_panel_number_roundtrip, parse_hex_color,
};
use crate::widgets::{property_panel_corner, property_panel_fill, PropertyPanel};
use crate::Color;

pub use super::property_panel::workspace_ime::workspace_text_inspector_ime_rect;
pub use super::property_panel::workspace_text_fields::step_workspace_line_height;

/// Seed the property-input draft from the panel snapshot for the
/// freshly-focused `PropertyFocus` row.
pub fn property_focus_initial(focus: PropertyFocus, panel: &PropertyPanel) -> String {
    use PropertyFocus as F;
    if let Some(mixed) = &panel.mixed {
        return mixed.initial_draft(focus, panel.locale);
    }
    match focus {
        F::Scale(field) => panel.scale_input_value(field),
        F::AsciiMotion(field) => panel.ascii_motion_display(field),
        F::PageBackgroundHex => panel.page_background.clone().unwrap_or_default(),
        F::PositionX => format_canvas_geometry_number(panel.snapshot.x),
        F::PositionY => format_canvas_geometry_number(panel.snapshot.y),
        F::SizeW => format_canvas_geometry_number(panel.snapshot.width),
        F::SizeH => format_canvas_geometry_number(panel.snapshot.height),
        F::LayoutGap => format_panel_number(panel.snapshot.layout_gap),
        F::PaddingTop | F::PaddingRight | F::PaddingBottom | F::PaddingLeft => panel
            .snapshot
            .layout_padding
            .value_for(focus)
            .map(format_panel_number)
            .unwrap_or_else(|| "0".to_string()),
        F::Rotation => (panel.snapshot.rotation_deg.round() as i32).to_string(),
        F::PositionR => {
            if property_panel_corner::radii_are_uniform(panel.snapshot.corner_radii) {
                (panel.snapshot.corner_radius.round() as i32).to_string()
            } else {
                String::new()
            }
        }
        F::CornerTL | F::CornerTR | F::CornerBL | F::CornerBR => {
            property_panel_corner::value_for_focus(panel.snapshot.corner_radii, focus)
                .map(format_panel_number)
                .unwrap_or_else(|| "0".to_string())
        }
        F::ShaderEffectSource(_) => String::new(), // seeded from the guarded effect in shared dispatch
        F::ShaderEffectTexture(index, row) => panel
            .snapshot
            .effects
            .get(index)
            .and_then(|effect| effect.shader_inputs.get(row))
            .map_or_else(String::new, |parameter| parameter.draft()),
        // The scoped Shader card seeds this draft from its live reflection.
        F::ShaderEffectParameter(..) => String::new(),
        F::EffectRadius(index) => panel
            .snapshot
            .effects
            .get(index)
            .map(|effect| format_panel_number(effect.blur))
            .unwrap_or_else(|| "0".to_string()),
        F::NodeName => panel.snapshot.name.clone(),
        F::NodeContext => panel.shape_context.clone(),
        F::Opacity => format_panel_number(panel.snapshot.opacity_percent),
        F::PolygonSides => panel.snapshot.polygon_sides.unwrap_or(3).to_string(),
        F::EllipseStart => format_panel_number(
            panel
                .snapshot
                .ellipse_arc
                .map(|a| a.start_deg)
                .unwrap_or(0.0),
        ),
        F::EllipseSweep => format_panel_number(
            panel
                .snapshot
                .ellipse_arc
                .map(|a| a.sweep_deg)
                .unwrap_or(360.0),
        ),
        F::EllipseInnerRadius => format_panel_number(
            panel
                .snapshot
                .ellipse_arc
                .map(|a| a.inner_percent)
                .unwrap_or(0.0),
        ),
        F::FontSize => panel
            .snapshot
            .text
            .as_ref()
            .map(|t| format_panel_number(t.font_size))
            .unwrap_or_else(|| "16".to_string()),
        F::FontWeight => panel
            .snapshot
            .text
            .as_ref()
            .map(|t| t.font_weight.to_string())
            .unwrap_or_else(|| "400".to_string()),
        F::LineHeight => panel
            .snapshot
            .text
            .as_ref()
            .map(|t| {
                if panel.uses_workspace_text() {
                    super::property_panel::workspace_text_fields::line_height_draft(
                        t.authored_line_height,
                        panel.locale,
                    )
                } else {
                    format_panel_number(t.line_height_percent)
                }
            })
            .unwrap_or_else(|| "120".to_string()),
        F::LetterSpacing => panel
            .snapshot
            .text
            .as_ref()
            .map(|t| format_panel_number(t.letter_spacing))
            .unwrap_or_else(|| "0".to_string()),
        // Widget-section fields — seed the input draft from the selected
        // widget's current value so editing starts from it.
        F::WidgetPlaceholder => widget_text(panel, |w| &w.placeholder),
        F::WidgetValue => widget_text(panel, |w| &w.value),
        F::WidgetLabel => widget_text(panel, |w| &w.label),
        F::WidgetLeadingIcon => widget_text(panel, |w| &w.leading_icon),
        F::WidgetTrailingIcon => widget_text(panel, |w| &w.trailing_icon),
        F::WidgetBindKey => widget_text(panel, |w| &w.bind_key),
        F::GeneratorParam(index) => {
            crate::widgets::property_panel_generator::param_initial(&panel.snapshot, index)
        }
        F::ComponentVariantAxes => panel.component_variants.definition().to_owned(),
        F::ComponentVariantText(index) => panel.component_variants.text_at(index).to_owned(),
        F::MotionField(..) | F::TransitionDuration | F::MotionKeyframeValue(_) => {
            crate::widgets::property_panel_motion::field_initial(
                focus,
                &panel.snapshot.interactions.motion,
            )
        }
        F::InteractionParam(trigger, index) => panel
            .snapshot
            .interactions
            .param(trigger, index)
            .unwrap_or_default()
            .to_string(),
        F::InteractionTransitionDuration(trigger, index) => panel
            .snapshot
            .interactions
            .action(trigger, index)
            .map(super::property_panel_interactions::transition_duration)
            .unwrap_or_default(),
        F::VideoSrc => panel
            .snapshot
            .video
            .as_ref()
            .map(|video| video.src.clone())
            .unwrap_or_default(),
        F::WidgetMin => widget_text(panel, |w| &w.min),
        F::WidgetMax => widget_text(panel, |w| &w.max),
        F::WidgetStep => widget_text(panel, |w| &w.step),
        F::FillOpacity(index) => {
            let opacity = panel
                .snapshot
                .fills
                .get(index)
                .map(|f| f.opacity)
                .unwrap_or(panel.snapshot.fill_opacity);
            ((opacity * 100.0).round() as i32).to_string()
        }
        F::ImageTileScale => panel
            .snapshot
            .image_fill
            .as_ref()
            .and_then(|image| image.tile_scale)
            .map(format_panel_number_roundtrip)
            .unwrap_or_else(|| "1".to_string()),
        F::FillHex(index) => panel
            .snapshot
            .fills
            .get(index)
            .map(|f| f.color)
            .or(panel.snapshot.fill)
            .map(color_to_hex_with_alpha)
            .unwrap_or_else(|| "#FFFFFF".to_string()),
        F::ShaderSource(index) => panel
            .snapshot
            .fills
            .get(index)
            .and_then(|fill| fill.shader.as_ref())
            .map(|shader| {
                shader
                    .notice
                    .as_ref()
                    .and_then(|n| n.source_draft.as_ref())
                    .unwrap_or(&shader.source)
                    .clone()
            })
            .unwrap_or_default(),
        F::ShaderUniform(index, row) => panel
            .snapshot
            .fills
            .get(index)
            .and_then(|fill| fill.shader.as_ref())
            .and_then(|shader| shader.parameters.get(row))
            .map(shader::ShaderParameter::draft)
            .unwrap_or_default(),
        // Seed the SAME color the stroke swatch paints (the real stroke
        // when set, else the slate placeholder) so clicking the hex input
        // doesn't flip it to #000000.
        F::StrokeHex => color_to_hex(panel.snapshot.stroke_swatch_color()),
        // The mixed profile seeds this field before reaching the single-node path.
        F::StrokeOpacity => String::new(),
        // Seed the SAME width the inline input paints (0 when unset, and
        // un-rounded) so clicking in never changes the displayed value —
        // mirrors the `stroke_swatch_color` seed-matches-paint invariant.
        F::StrokeWidth => {
            format_panel_number(panel.snapshot.stroke.map(|s| s.width).unwrap_or(0.0))
        }
        F::StrokeTopWidth | F::StrokeRightWidth | F::StrokeBottomWidth | F::StrokeLeftWidth => {
            panel
                .snapshot
                .stroke_side_width_for(focus)
                .map(format_panel_number)
                .unwrap_or_else(|| "0".to_string())
        }
        F::GradientAngle => {
            let a = panel.snapshot.gradient_angle.unwrap_or(0.0);
            if a.fract() == 0.0 {
                format!("{}", a as i32)
            } else {
                format!("{a}")
            }
        }
        F::GradientStopHex(i) => panel
            .snapshot
            .gradient_stops
            .get(i)
            // Strip alpha so the input pill matches what paint shows.
            // Per-stop transparency rides through commit invisibly.
            .map(|s| property_panel_fill::stop_hex_rgb_only(&s.hex))
            .unwrap_or_else(|| "#000000".to_string()),
        F::GradientStopOffset(i) => panel
            .snapshot
            .gradient_stops
            .get(i)
            .map(|s| ((s.offset * 100.0).round() as i32).to_string())
            .unwrap_or_else(|| "0".to_string()),
        F::LinearGradient(_) | F::InnerShadowColor(_) => String::new(), // Seeded by the popover.
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTabStop {
    Input(PropertyFocus),
    StrokeEdge(op_editor_core::editor_ui_state::mixed_stroke_edges::StrokeEdge),
}

/// A focused field uses the ordered workspace traversal only for panels
/// that actually expose its sequence of inputs and combo boxes.
pub fn workspace_tab_anchor(
    state: &EditorState,
    scene: &crate::layout_scene::LayoutScene,
) -> Option<PropertyFocus> {
    state.ui.property_focus.filter(|_| {
        PropertyPanel::for_selection_with_scene(state, scene)
            .is_some_and(|panel| panel.has_ordered_tab_stops())
    })
}

/// The host commits the current draft with its own compiler before calling.
pub fn step_workspace_input(
    state: &mut EditorState,
    scene: &crate::layout_scene::LayoutScene,
    panel_rect: crate::Rect,
    previous: PropertyFocus,
    backward: bool,
    now_ms: u64,
) -> Option<InspectorTabStop> {
    step_workspace_stop(
        state,
        scene,
        panel_rect,
        InspectorTabStop::Input(previous),
        backward,
        now_ms,
    )
}

/// Traverse real input and combobox rows in their shared painted order.
pub(crate) fn step_workspace_stop(
    state: &mut EditorState,
    scene: &crate::layout_scene::LayoutScene,
    panel_rect: crate::Rect,
    previous: InspectorTabStop,
    backward: bool,
    now_ms: u64,
) -> Option<InspectorTabStop> {
    use super::property_panel::mixed_stroke_edges as edges;
    use super::property_panel_sections::editable_input_rects_with_interactions;
    use InspectorTabStop::{Input, StrokeEdge};
    let panel = PropertyPanel::for_selection_with_scene(state, scene)?;
    if !panel.has_ordered_tab_stops() {
        return None;
    }
    if let Some(outcome) = super::property_panel::ascii_motion::step_tab(
        &panel, state, panel_rect, previous, backward, now_ms,
    ) {
        return outcome;
    }
    let mut fields: Vec<_> = if let Some(scale) = panel.scale_layout(panel_rect) {
        let mut fields: Vec<_> = scale
            .fields()
            .map(|(field, rect)| (Input(PropertyFocus::Scale(field)), rect))
            .collect();
        if let Some(shape) = scale.shape.filter(|s| s.profile.context_open) {
            fields.push((Input(PropertyFocus::NodeContext), shape.context_input()));
        }
        fields
    } else {
        editable_input_rects_with_interactions(
            panel_rect,
            panel.visible_sections(),
            &panel.snapshot.fills,
            &panel.snapshot.effects,
            &panel.snapshot.interactions,
        )
        .into_iter()
        .map(|(field, rect)| (Input(field), rect))
        .collect()
    };
    if edges::tab_enabled(&panel, state) {
        fields.extend(
            edges::rects(&panel, panel_rect, false).map(|(edge, rect)| (StrokeEdge(edge), rect)),
        );
    }
    if panel.content_sized() && !panel.is_multi {
        fields.push((
            Input(PropertyFocus::NodeName),
            super::property_panel::shape::name_rect(panel_rect),
        ));
    }
    fields.sort_by(|(_, a), (_, b)| {
        a.origin
            .y
            .total_cmp(&b.origin.y)
            .then(a.origin.x.total_cmp(&b.origin.x))
    });
    let index = fields.iter().position(|(focus, _)| *focus == previous)?;
    let index = if backward {
        index.checked_sub(1)?
    } else {
        index + 1
    };
    let &(focus, rect) = fields.get(index)?;
    match focus {
        Input(field) => {
            seed_workspace_input(state, field, property_focus_initial(field, &panel), now_ms)
        }
        StrokeEdge(edge) => edges::focus(state, edge, None),
    }
    if focus != Input(PropertyFocus::NodeName) {
        let top = panel_rect.origin.y + panel.pinned_height() + 4.0;
        let bottom = panel_rect.origin.y + panel_rect.size.y - 4.0;
        let min = rect.origin.y + rect.size.y - bottom;
        let max = rect.origin.y - top;
        let offset = panel.scroll.max(min).min(max);
        state.editor_ui.property_panel_scroll.offset = offset.clamp(
            0.0,
            (panel.content_height(panel_rect) - panel_rect.size.y).max(0.0),
        );
    }
    Some(focus)
}

pub fn seed_workspace_input(
    state: &mut EditorState,
    focus: PropertyFocus,
    initial: String,
    now_ms: u64,
) {
    state.editor_ui.mixed_stroke_edge = None;
    state.ui.property_focus = Some(focus);
    let motion = matches!(focus, PropertyFocus::AsciiMotion(_));
    state.ui.property_geometry_initial =
        (focus.is_canvas_geometry() || motion).then(|| (focus, initial.clone()));
    state.ui.property_caret_pos = initial.len();
    state.ui.property_input.set_text(initial.clone());
    state.ui.property_input.touch(now_ms);
    state.ui.property_input_draft = initial;
    state.ui.property_caret_anchor_ms = now_ms;
    if motion {
        state.ui.property_input.select_all();
    }
    state.ui.property_draft_select_all = motion;
    state.chat.focused = false;
}

/// Read one text field off the selected widget's snapshot, defaulting to
/// the empty draft when the selection carries no widget section.
fn widget_text<F>(panel: &PropertyPanel, field: F) -> String
where
    F: FnOnce(&crate::widgets::property_panel_snapshot::WidgetSummary) -> &String,
{
    panel
        .snapshot
        .widget
        .as_ref()
        .map(|w| field(w).clone())
        .unwrap_or_default()
}

/// Commit a pending effect-parameter edit (the Effects section's
/// editable value box). Parses the shared draft and writes it via
/// `SetEffectParam`; a non-numeric draft is discarded. Returns `true`
/// when a focus was taken, i.e. the host should mark dirty.
pub fn commit_effect_param_focus(state: &mut EditorState) -> bool {
    let Some(focus) = state.editor_ui.effect_param_focus.take() else {
        return false;
    };
    state.ui.property_draft_select_all = false;
    let draft = state.ui.property_input.text().to_owned();
    state.ui.property_input.set_text("");
    state.ui.property_input_draft.clear();
    state.ui.property_caret_pos = 0;
    if let Ok(value) = draft.trim().parse::<f32>() {
        super::property_panel_dispatch_support::commit_effect_param(state, focus, value);
    }
    true
}

/// Drop an effect-parameter draft without applying it.
///
/// Collaboration gates use this after a role/phase change so a draft that was
/// focused while editable cannot commit after the session becomes read-only.
pub fn discard_effect_param_focus(state: &mut EditorState) -> bool {
    if state.editor_ui.effect_param_focus.take().is_none() {
        return false;
    }
    clear_property_draft(state);
    true
}

/// Drop a PropertyPanel draft without applying it.
pub fn discard_property_focus(state: &mut EditorState) -> bool {
    if state.ui.property_focus.take().is_none() {
        return false;
    }
    clear_property_draft(state);
    true
}

fn clear_property_draft(state: &mut EditorState) {
    state.ui.property_draft_select_all = false;
    state.ui.property_geometry_initial = None;
    state.ui.property_input.set_text("");
    state.ui.property_input_draft.clear();
    state.ui.property_caret_pos = 0;
}

/// Commit the focused property input. Returns `true` when a focus was
/// taken, i.e. the host should mark dirty.
///
/// The caller commits the variables-panel header / row drafts and the
/// effect-param draft first — those live host-side because they route
/// through host-owned panel state.
pub fn commit_property_focus(
    state: &mut EditorState,
    validate_shader: impl FnOnce(&str) -> Result<(), ShaderEditError>,
) -> bool {
    if matches!(
        state.ui.property_focus,
        Some(PropertyFocus::ShaderEffectSource(_))
    ) {
        super::property_panel_inner_shadow::commit_shader_effect_source(state);
        return true;
    }
    let Some(focus) = state.ui.property_focus.take() else {
        return false;
    };
    let draft = state.ui.property_input.text().to_owned();
    let unchanged_geometry = state
        .ui
        .property_geometry_initial
        .as_ref()
        .is_some_and(|(field, initial)| *field == focus && *initial == draft);
    clear_property_draft(state);
    if let PropertyFocus::InnerShadowColor(field) = focus {
        op_editor_core::inner_shadow::commit_color(state, field, &draft);
        return true;
    }
    if let PropertyFocus::ShaderEffectParameter(effect, row) = focus {
        if op_editor_core::inner_shadow::index(state) == Some(effect) {
            op_editor_core::inner_shadow::set_shader_parameter(state, row, &draft);
        }
        return true;
    }
    if let PropertyFocus::LinearGradient(field) = focus {
        op_editor_core::primary_gradient::commit_field(state, field, &draft);
        return true;
    }
    if unchanged_geometry {
        return true;
    }
    if let PropertyFocus::AsciiMotion(field) = focus {
        super::property_panel::ascii_motion::commit_field(state, field, &draft);
        return true;
    }
    if let PropertyFocus::Scale(field) = focus {
        super::property_panel::scale::commit_field(state, field, &draft);
        return true;
    }
    if super::property_panel::path_appearance::unchanged_draft(state, focus, &draft) {
        return true;
    }
    if state.selection_count() >= 2 {
        super::property_panel::mixed::commit(state, focus, &draft);
        return true;
    }
    if focus == PropertyFocus::ComponentVariantAxes {
        state.configure_component_variant_axes(&draft);
        return true;
    }
    if let PropertyFocus::ComponentVariantText(index) = focus {
        state.set_variant_instance_text(index, &draft);
        return true;
    }
    // Instance-write redirect (GAP #10) — see `apply_property_action`
    // for the choke-point note.
    let before = state.snapshot_for_history();
    let instance_scope = state.begin_instance_write_for_anchor();
    match focus {
        PropertyFocus::NodeName => {
            if state
                .selected_node()
                .and_then(|node| node.base().name.as_deref())
                != Some(draft.trim())
                && !draft.trim().is_empty()
            {
                let _ = state.apply(op_editor_core::EditorCommand::SetNodeName {
                    node_id: state.selection.anchor.clone(),
                    name: draft,
                });
            }
        }
        PropertyFocus::NodeContext => super::property_panel::shape::commit_context(state, &draft),
        PropertyFocus::PageBackgroundHex => {
            let authored = draft.trim();
            // A page with no authored background seeds an empty draft.
            // Empty/unchanged blur is deliberately a no-op; clearing is
            // an explicit panel action so focus alone cannot inflate an
            // old document with a new background field.
            if state.active_page_background_color() != Some(authored) {
                if let Some(hex) = normalized_page_background_hex(authored) {
                    let _ = state.set_active_page_background_color(Some(hex));
                }
            }
        }
        PropertyFocus::ImageTileScale => {
            if let Ok(value) = draft.trim().parse::<f32>() {
                let _ = state.set_selected_image_tile_scale(value);
            }
        }
        PropertyFocus::ShaderSource(index) => {
            let result = shader::edit_source(state, index, &draft, validate_shader);
            store_shader_result(state, index, Some(draft), result);
        }
        PropertyFocus::ShaderUniform(index, row) => {
            let result = shader::edit_parameter(state, index, row, &draft);
            store_shader_result(state, index, None, result);
        }
        PropertyFocus::ShaderEffectTexture(index, row) => {
            state.editor_ui.shader_effect_notice =
                shader::edit_effect_texture(state, index, row, &draft)
                    .err()
                    .map(|error| op_editor_core::ui_draft::ShaderFillNotice {
                        node: state.selection.anchor.clone(),
                        revision: state.document_revision(),
                        index,
                        message: error.message(),
                        source_draft: None,
                    });
        }
        PropertyFocus::FillHex(index) => {
            let stripped = draft.trim().trim_start_matches('#');
            if !stripped.is_empty() {
                if let Some(color) = parse_hex_color(draft.trim()) {
                    let hex = color_to_hex_with_alpha(color);
                    // The primary fill (index 0) keeps `set_selected_color`
                    // (prepends a solid + colour-variable-aware); a
                    // non-primary row writes its own solid fill by index.
                    if index == 0 {
                        let _ = state.set_selected_color(true, &hex);
                    } else {
                        let _ = state.set_selected_fill_hex_at(index, &hex);
                    }
                }
            }
        }
        PropertyFocus::StrokeHex => {
            let stripped = draft.trim().trim_start_matches('#');
            if !stripped.is_empty() {
                if let Some(color) = parse_hex_color(draft.trim()) {
                    let _ = state.set_selected_color(false, &color_to_hex(color));
                }
            }
        }
        PropertyFocus::GradientStopHex(index) => {
            let stripped = draft.trim().trim_start_matches('#');
            if !stripped.is_empty() {
                if let Some(color) = parse_hex_color(draft.trim()) {
                    // The input pill never paints alpha digits, so
                    // re-attach the stop's existing alpha here — a
                    // transparent stop must stay transparent after the
                    // user edits its RGB.
                    let existing_alpha = state
                        .selected_node()
                        .and_then(|n| current_stop_alpha(n, index))
                        .unwrap_or(1.0);
                    let with_alpha = Color {
                        r: color.r,
                        g: color.g,
                        b: color.b,
                        a: existing_alpha,
                    };
                    let _ = state.set_selected_gradient_stop_hex(
                        index,
                        &color_to_hex_with_alpha(with_alpha),
                    );
                }
            }
        }
        PropertyFocus::WidgetPlaceholder => {
            let _ = state.set_selected_widget_text(
                op_editor_core::WidgetTextField::Placeholder,
                draft.trim(),
            );
        }
        PropertyFocus::WidgetValue => {
            let _ = state
                .set_selected_widget_text(op_editor_core::WidgetTextField::Value, draft.trim());
        }
        PropertyFocus::WidgetLabel => {
            let _ = state
                .set_selected_widget_text(op_editor_core::WidgetTextField::Label, draft.trim());
        }
        PropertyFocus::WidgetLeadingIcon => {
            let _ = state.set_selected_widget_text(
                op_editor_core::WidgetTextField::LeadingIcon,
                draft.trim(),
            );
        }
        PropertyFocus::WidgetTrailingIcon => {
            let _ = state.set_selected_widget_text(
                op_editor_core::WidgetTextField::TrailingIcon,
                draft.trim(),
            );
        }
        PropertyFocus::WidgetBindKey => {
            let _ = state.set_selected_widget_bind_value(draft.trim());
        }
        PropertyFocus::VideoSrc => {
            let _ = state.set_selected_video_src(draft.trim());
        }
        PropertyFocus::MotionField(..)
        | PropertyFocus::TransitionDuration
        | PropertyFocus::MotionKeyframeValue(_) => {
            let mut summary = state
                .selected_node()
                .map(op_editor_core::motion_summary::MotionSummary::of)
                .unwrap_or_default();
            state.fill_motion_summary(&mut summary);
            crate::widgets::property_panel_motion::commit_field(state, &summary, focus, &draft);
        }
        PropertyFocus::InteractionParam(trigger, index) => {
            let _ = state.apply_selected_interaction_edit_untracked(
                &op_editor_core::interaction_edit_apply::InteractionEdit::SetActionParam {
                    trigger,
                    index,
                    value: draft.to_string(),
                },
            );
        }
        PropertyFocus::InteractionTransitionDuration(trigger, index) => {
            use op_editor_core::interaction_edit_apply::{InteractionEdit, InteractionOption};
            let _ = state.apply_selected_interaction_edit_untracked(
                &InteractionEdit::SetActionOption {
                    trigger,
                    index,
                    option: InteractionOption::TransitionDuration,
                    value: draft.to_string(),
                },
            );
        }
        PropertyFocus::GeneratorParam(index) => {
            crate::widgets::property_panel_generator::commit_param(state, index, &draft);
        }
        PropertyFocus::FontSize if super::editor_workspace::active(state) => {
            super::property_panel::workspace_text_fields::commit_font_size(state, &draft);
        }
        PropertyFocus::LineHeight if super::editor_workspace::active(state) => {
            super::property_panel::workspace_text_fields::commit_line_height(state, &draft);
        }
        field if field.is_canvas_geometry() => {
            if let Ok(value) = draft.trim().parse::<f64>() {
                let _ = state.commit_property_edit(field, value);
            }
        }
        _ => {
            if let Ok(value) = draft.trim().parse::<f32>() {
                let _ = state.commit_property_edit(focus, value);
            }
        }
    }
    if let Some(scope) = instance_scope {
        state.finish_instance_write(scope);
    }
    if state.snapshot_for_history() != before {
        state.history_push_past(before);
    }
    true
}

pub(crate) fn store_shader_result(
    state: &mut EditorState,
    index: usize,
    source_draft: Option<String>,
    result: Result<(), ShaderEditError>,
) {
    state.editor_ui.shader_fill_notice =
        result
            .err()
            .map(|error| op_editor_core::ui_draft::ShaderFillNotice {
                node: state.selection.anchor.clone(),
                revision: state.document_revision(),
                index,
                message: error.message(),
                source_draft,
            });
}

/// Preserve newlines in Context and shader source without widening legacy single-line inputs.
pub fn paste_property_multiline(state: &mut EditorState, text: &str, now_ms: u64) -> Option<bool> {
    if let Some(changed) = super::property_panel::path_context::insert(state, text, now_ms) {
        return Some(changed);
    }
    if !matches!(
        state.ui.property_focus,
        Some(PropertyFocus::ShaderSource(_))
    ) {
        return None;
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if normalized.is_empty() {
        return Some(false);
    }
    state.ui.property_input.insert_str(&normalized, now_ms);
    op_editor_core::host_keyboard_transitions::mirror_property_input_legacy(state, false, now_ms);
    Some(true)
}

/// Read the live alpha of a primary gradient stop, if present.
pub fn current_stop_alpha(node: &PenNode, index: usize) -> Option<f32> {
    use jian_ops_schema::style::PenFill;
    let first = op_editor_core::fills::node_fills(node).and_then(|f| f.first())?;
    let stops = match first {
        PenFill::LinearGradient(b) => &b.stops,
        PenFill::RadialGradient(b) => &b.stops,
        _ => return None,
    };
    let hex = &stops.get(index)?.color;
    Some(op_editor_core::parse_hex_alpha(hex))
}

/// Validate an authored page colour without discarding an imported alpha byte.
fn normalized_page_background_hex(value: &str) -> Option<String> {
    let digits = value.strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("#{}", digits.to_ascii_uppercase()))
}
