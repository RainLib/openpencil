//! Indexed fill list edits (add / remove / set type / hex / opacity),
//! the primary stroke hex writer and the effect-list appenders.

use super::*;

impl crate::EditorState {
    /// Set the selected Path's winding rule and record one undo step.
    pub fn set_selected_fill_rule(
        &mut self,
        fill_rule: jian_ops_schema::node::path::PathFillRule,
    ) -> bool {
        let sel = self.selection.anchor.clone();
        if !sel.is_real() || !self.is_editable(&sel) {
            return false;
        }
        let before = self.snapshot_for_history();
        let instance_scope = self.begin_instance_write_for_anchor();
        let wrote = self.cmd_set_path_fill_rule(&sel, fill_rule);
        if let Some(scope) = instance_scope {
            self.finish_instance_write(scope);
        }
        if wrote && self.snapshot_for_history() != before {
            self.history_push_past(before);
        }
        wrote
    }

    /// Change just one typed value of a real, local ASCII Motion effect.
    /// Only a changed value gets an Undo step. No clipboard, texture,
    /// source, selection, or effect-list change is implicit in this edit.
    pub fn set_selected_ascii_motion_field(
        &mut self,
        index: usize,
        field: crate::ascii_motion::Field,
        value: f32,
    ) -> bool {
        use jian_ops_schema::style::ShaderUniformValue;

        let Some(next) = field.clamp(value) else {
            return false;
        };
        let Some(effect) = self.selected_ascii_motion_effect(index) else {
            return false;
        };
        if field.value(effect) == next {
            return false;
        }
        let value = (next != field.default_value()).then_some(ShaderUniformValue::Float(next));
        self.write_ascii_motion_uniform(index, field.uniform(), value)
    }

    /// Switch just the reference sampler, keeping Object as the coverage input.
    /// Asset references may only reuse an image already resolved for this document.
    pub fn set_selected_ascii_motion_source(
        &mut self,
        index: usize,
        source: jian_ops_schema::style::ShaderTexture,
    ) -> bool {
        use jian_ops_schema::style::{ShaderTexture, ShaderUniformValue};

        let Some(effect) = self.selected_ascii_motion_effect(index) else {
            return false;
        };
        let value = match &source {
            ShaderTexture::Backdrop => None,
            ShaderTexture::Object => Some(ShaderUniformValue::Texture(source.clone())),
            ShaderTexture::Image { url } if self.project_images.get(url.as_str()).is_some() => {
                Some(ShaderUniformValue::Texture(source.clone()))
            }
            _ => return false,
        };
        if crate::ascii_motion::source(effect) == source {
            return false;
        }
        self.write_ascii_motion_uniform(index, crate::ascii_motion::SAMPLE_INPUT, value)
    }

    fn write_ascii_motion_uniform(
        &mut self,
        index: usize,
        uniform: &str,
        value: Option<jian_ops_schema::style::ShaderUniformValue>,
    ) -> bool {
        let before = self.snapshot_for_history();
        let id = self.selection.anchor.clone();
        let Some(PenEffect::Shader(effect)) =
            crate::walkers::find_node_mut(self.active_children_mut(), &id)
                .and_then(node_effects_mut)
                .and_then(|effects| effects.get_mut(index))
        else {
            return false;
        };
        if let Some(value) = value {
            effect
                .uniforms
                .get_or_insert_with(Default::default)
                .insert(uniform.into(), value);
        } else if let Some(uniforms) = &mut effect.uniforms {
            uniforms.remove(uniform);
            if uniforms.is_empty() {
                effect.uniforms = None;
            }
        }
        self.history_push_past(before);
        true
    }

    fn selected_ascii_motion_effect(
        &self,
        index: usize,
    ) -> Option<&jian_ops_schema::style::ShaderEffectBody> {
        if !crate::ascii_motion::can_edit(self) {
            return None;
        }
        let effect = crate::ascii_motion::body(node_effects(self.selected_node()?).get(index)?)?;
        (effect.visible != Some(false)).then_some(effect)
    }

    pub fn focused_ascii_motion_effect(
        &self,
    ) -> Option<(usize, &jian_ops_schema::style::ShaderEffectBody)> {
        let index = self
            .editor_ui
            .focused_ascii_effect(&self.selection.anchor)?;
        Some((index, self.selected_ascii_motion_effect(index)?))
    }

    /// Update one authored effect child without replacing or reordering the
    /// stage. The property draft transaction owns undo and instance writeback.
    pub fn set_selected_effect_texture(
        &mut self,
        index: usize,
        name: &str,
        texture: Option<jian_ops_schema::style::ShaderTexture>,
    ) -> bool {
        use jian_ops_schema::style::ShaderUniformValue;
        let id = self.selection.anchor.clone();
        if !self.is_editable(&id) {
            return false;
        }
        let Some(node) = crate::walkers::find_node_mut(self.active_children_mut(), &id) else {
            return false;
        };
        if !matches!(node_effects(node).get(index), Some(PenEffect::Shader(_))) {
            return false;
        }
        let Some(PenEffect::Shader(effect)) = node_effects_mut(node).and_then(|e| e.get_mut(index))
        else {
            return false;
        };
        let next = texture.map(ShaderUniformValue::Texture);
        if effect.uniforms.as_ref().and_then(|u| u.get(name)) == next.as_ref() {
            return true;
        }
        if let Some(value) = next {
            effect
                .uniforms
                .get_or_insert_with(Default::default)
                .insert(name.to_owned(), value);
        } else if let Some(uniforms) = &mut effect.uniforms {
            uniforms.remove(name);
            if uniforms.is_empty() {
                effect.uniforms = None;
            }
        }
        self.mark_document_changed();
        true
    }
}

/// Set the node's primary fill kind to `kind`. The canonical model
/// encodes fill type as the first `PenFill` variant, so this converts
/// the first fill to the requested variant via [`convert_fill`] —
/// preserving as much of the existing body (gradient stops, opacity,
/// blend mode) as the target variant allows — or prepends a default
/// body when the node has no fills. Non-first fills are left untouched.
/// `false` for variants that carry no `fill` field at all.
pub fn set_primary_fill_type(node: &mut PenNode, kind: FillType) -> bool {
    let Some(fills) = node_fills_mut(node) else {
        return false;
    };
    if fills.is_empty() {
        fills.push(default_fill_of_type(kind, "#000000"));
    } else {
        let existing = fills.remove(0);
        fills.insert(0, convert_fill(existing, kind));
    }
    true
}

pub fn clear_primary_fills(node: &mut PenNode) -> bool {
    let Some(fills) = node_fills_mut(node) else {
        return false;
    };
    fills.clear();
    true
}

// ── Multi-fill (indexed) ops ───────────────────────────────────────
//
// The property panel's Fill section stacks one editable row per `PenFill`
// (header "+" appends, each row's "×" removes). These mirror the
// `set_primary_*` ops but address a fill by index so every row edits its
// own fill. `false` when the node carries no `fill` field or the index is
// out of range.

/// Number of fills on the node (0 for variants without a `fill` field).
pub fn fill_count(node: &PenNode) -> usize {
    node_fills(node).map(|f| f.len()).unwrap_or(0)
}

/// `FillType` of the fill at `index`, if present.
pub fn fill_type_at(node: &PenNode, index: usize) -> Option<FillType> {
    node_fills(node)
        .and_then(|fills| fills.get(index))
        .map(fill_type_of)
}

/// Append a new default solid fill (the TS new-fill default `#d1d5db`).
pub fn add_fill(node: &mut PenNode) -> bool {
    let Some(fills) = node_fills_mut(node) else {
        return false;
    };
    fills.push(default_fill_of_type(FillType::Solid, "#d1d5db"));
    true
}

/// Remove the fill at `index`.
pub fn remove_fill(node: &mut PenNode, index: usize) -> bool {
    let Some(fills) = node_fills_mut(node) else {
        return false;
    };
    if index >= fills.len() {
        return false;
    }
    fills.remove(index);
    true
}

/// Convert the fill at `index` to `kind`, preserving as much of the body
/// as the target variant allows (mirrors [`set_primary_fill_type`]).
pub fn set_fill_type_at(node: &mut PenNode, index: usize, kind: FillType) -> bool {
    let Some(fills) = node_fills_mut(node) else {
        return false;
    };
    let Some(existing) = (index < fills.len()).then(|| fills.remove(index)) else {
        return false;
    };
    fills.insert(index, convert_fill(existing, kind));
    true
}

/// Write `hex` (`#RRGGBB` or `#RRGGBBAA`) into the solid fill at `index`.
/// No-op (returns `false`) if
/// that fill isn't a solid — type changes go through [`set_fill_type_at`].
pub fn set_fill_hex_at(node: &mut PenNode, index: usize, hex: &str) -> bool {
    let Some(fills) = node_fills_mut(node) else {
        return false;
    };
    match fills.get_mut(index) {
        Some(PenFill::Solid(body)) => {
            body.color = hex.to_string();
            true
        }
        _ => false,
    }
}

/// Set the opacity (0.0..=1.0) of the fill at `index`.
pub fn set_fill_opacity_at(node: &mut PenNode, index: usize, opacity: f32) -> bool {
    let Some(fills) = node_fills_mut(node) else {
        return false;
    };
    let opacity = opacity.clamp(0.0, 1.0);
    match fills.get_mut(index) {
        Some(PenFill::Solid(b)) => {
            b.opacity = Some(opacity);
            true
        }
        Some(PenFill::LinearGradient(b)) => {
            b.opacity = Some(opacity);
            true
        }
        Some(PenFill::RadialGradient(b)) => {
            b.opacity = Some(opacity);
            true
        }
        Some(PenFill::MeshGradient(b)) => {
            b.opacity = Some(opacity);
            true
        }
        Some(PenFill::Shader(b)) => {
            b.opacity = Some(opacity);
            true
        }
        Some(PenFill::Image(b)) => {
            b.opacity = Some(opacity);
            true
        }
        _ => false,
    }
}

/// Stroke parallel to [`set_primary_fill_hex`]. Creates a default
/// 1-px stroke when the node has none, so a colour write always
/// lands a visible stroke. `false` for variants without a stroke.
pub fn set_primary_stroke_hex(node: &mut PenNode, hex: &str) -> bool {
    let Some(slot) = node_stroke_mut(node) else {
        return false;
    };
    let stroke = slot.get_or_insert_with(|| PenStroke {
        thickness: StrokeThickness::Uniform(1.0),
        align: None,
        join: None,
        cap: None,
        dash_pattern: None,
        dash_offset: None,
        dash_placement: None,
        fill: None,
    });
    let fills = stroke.fill.get_or_insert_with(Vec::new);
    if let Some(body) = fills.iter_mut().find_map(|f| match f {
        PenFill::Solid(body) => Some(body),
        _ => None,
    }) {
        body.color = hex.to_string();
    } else {
        fills.insert(0, solid_fill(hex.to_string()));
    }
    true
}

/// Append a default drop-shadow effect — mirrors a common CSS card
/// shadow (`0 4px 8px rgba(0,0,0,0.25)`). `false` for variants that
/// carry no `effects` field.
pub fn push_drop_shadow(node: &mut PenNode) -> bool {
    push_shadow(node, false)
}

/// Inner shadows are authored only where the canvas has a filled silhouette.
/// Keep the gate shared by the Inspector menu and the mutator.
pub fn node_supports_inner_shadow(node: &PenNode) -> bool {
    match node {
        PenNode::Frame(_) | PenNode::Rectangle(_) | PenNode::Polygon(_) => true,
        PenNode::Ellipse(shape) => {
            shape.inner_radius.unwrap_or(0.0) <= 0.001
                && shape.sweep_angle.unwrap_or(360.0).abs() >= 359.9
        }
        PenNode::Path(path) => {
            path.d
                .as_deref()
                .is_some_and(|d| d.bytes().any(|byte| matches!(byte, b'z' | b'Z')))
                || (path.closed == Some(true)
                    && path
                        .anchors
                        .as_ref()
                        .is_some_and(|anchors| anchors.len() >= 3))
        }
        _ => false,
    }
}

pub(crate) fn push_inner_shadow(node: &mut PenNode) -> bool {
    push_shadow(node, true)
}

fn push_shadow(node: &mut PenNode, inner: bool) -> bool {
    let Some(effects) = node_effects_mut(node) else {
        return false;
    };
    effects.push(PenEffect::Shadow(ShadowBody {
        inner: inner.then_some(true),
        visible: None,
        blend_mode: None,
        offset_x: 0.0,
        offset_y: 4.0,
        blur: if inner { 4.0 } else { 8.0 },
        spread: 0.0,
        color: "#00000040".to_string(),
    }));
    true
}

/// Append a default Gaussian layer-blur effect (Figma "Layer blur").
/// `false` for variants that carry no `effects` field.
pub fn push_layer_blur(node: &mut PenNode) -> bool {
    let Some(effects) = node_effects_mut(node) else {
        return false;
    };
    effects.push(PenEffect::Blur(jian_ops_schema::style::BlurBody {
        radius: 4.0,
        visible: None,
    }));
    true
}

/// Append a default Gaussian background blur. The optional visibility
/// field stays absent because absence is the schema's semantic "visible".
pub fn push_background_blur(node: &mut PenNode) -> bool {
    let Some(effects) = node_effects_mut(node) else {
        return false;
    };
    effects.push(PenEffect::BackgroundBlur(
        jian_ops_schema::style::BlurBody {
            radius: 10.0,
            visible: None,
        },
    ));
    true
}
