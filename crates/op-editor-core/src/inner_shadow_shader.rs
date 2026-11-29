//! Selection-owned Shader Effect source work and authored inputs.

use std::{collections::BTreeMap, sync::Arc};

use jian_ops_schema::style::{
    PenEffect, PenShaderSource, ShaderEffectBody, ShaderTexture, ShaderUniformValue as Value,
};

use crate::{
    fills,
    pen_glsl::{self, Parameter, ParameterKind},
    ui_draft::ShaderFillNotice,
    EditorState,
};

use super::{
    effect_at, index, inspector_available, live_owner, open, remember_change, EffectInspectorEdit,
};

#[path = "inner_shadow_shader_parameters.rs"]
mod parameters;
pub use parameters::*;
#[path = "inner_shadow_shader_color.rs"]
mod color;
pub use color::*;
#[path = "inner_shadow_shader_range.rs"]
mod range;
pub use range::*;
#[path = "inner_shadow_shader_image.rs"]
mod image;
pub use image::*;

/// A core card owns its reflection and asynchronous requests. Returning to
/// the same layer after dismissing the card is a new ownership session.
#[derive(Debug, Clone, Default)]
pub struct ShaderPicker {
    pub focus: Option<usize>,
    pub hover: Option<usize>,
    pub scroll: f32,
    pub(super) parameters: Vec<Parameter>,
    range_drag: Option<range::Drag>,
    color: Option<ShaderColorPicker>,
    identity: Option<Arc<()>>,
    ticket: Option<Arc<()>>,
    pending: Option<ShaderSourceRequest>,
    image: image::ImagePicker,
}

impl ShaderPicker {
    pub(super) fn for_effect(effect: Option<&PenEffect>) -> Self {
        let Some(PenEffect::Shader(effect)) = effect else {
            return Self::default();
        };
        let parameters = effect
            .pen_shader
            .as_ref()
            .and_then(|source| pen_glsl::compile(source.glsl.as_deref()?).ok())
            .filter(|program| program.generated_slots().next().is_none())
            .map_or_else(Vec::new, |p| p.parameters);
        Self {
            parameters,
            identity: Some(Arc::new(())),
            ..Self::default()
        }
    }
}

pub fn add_shader(state: &mut EditorState) -> bool {
    if !inspector_available(state) {
        return false;
    }
    let Some(node) = state.selected_node() else {
        return false;
    };
    let row = fills::node_effects(node).len();
    state.add_selected_shader_effect("shader") && open(state, row)
}

fn body(state: &EditorState) -> Option<&ShaderEffectBody> {
    match effect_at(state, index(state)?)? {
        PenEffect::Shader(effect) => Some(effect),
        _ => None,
    }
}

fn replace(state: &mut EditorState, next: ShaderEffectBody, close_on_redo: bool) -> bool {
    let Some(owner) = live_owner(state).cloned() else {
        return false;
    };
    let row = owner.target.index;
    let Some(old) = body(state) else {
        return false;
    };
    if old == &next || old.visible != next.visible {
        return false;
    }
    let before = state.snapshot_for_history();
    let scope = state.begin_instance_write_for_anchor();
    let target = crate::walkers::find_node_mut(state.active_children_mut(), &owner.target.node)
        .and_then(fills::node_effects_mut)
        .and_then(|list| list.get_mut(row));
    let Some(PenEffect::Shader(effect)) = target else {
        return false;
    };
    *effect = next;
    if let Some(scope) = scope {
        state.finish_instance_write(scope);
    }
    state.editor_ui.shader_effect_notice = None;
    super::clear_card_drafts(state, row);
    remember_change(
        state,
        owner,
        before,
        EffectInspectorEdit::Shader { close_on_redo },
        row,
    );
    true
}

/// Verified Goodies variants, with the source reference and authored inputs
/// as observed on the layer in Pen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderSample {
    AsciiEchoAlternate,
    AsciiEchoShaderOnly,
    TubeRealUsage,
}

impl ShaderSample {
    const ASCII_SOURCE: &'static str =
        "https://app.pen.dev/goodies/shader-library/assets/ascii-echo.glsl";
    const TUBE_SOURCE: &'static str = "https://app.pen.dev/goodies/shader-library/assets/tube.glsl";

    pub const fn source_url(self) -> &'static str {
        match self {
            Self::AsciiEchoAlternate | Self::AsciiEchoShaderOnly => Self::ASCII_SOURCE,
            Self::TubeRealUsage => Self::TUBE_SOURCE,
        }
    }

    pub fn verified_source_url(url: &str) -> Option<&'static str> {
        match url {
            Self::ASCII_SOURCE => Some(Self::ASCII_SOURCE),
            Self::TUBE_SOURCE => Some(Self::TUBE_SOURCE),
            _ => None,
        }
    }

    const fn document_reference(self) -> &'static str {
        match self {
            Self::AsciiEchoAlternate | Self::AsciiEchoShaderOnly => "shaders/ascii-echo.glsl",
            Self::TubeRealUsage => "shaders/tube.glsl",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "ascii_echo_alternate" => Some(Self::AsciiEchoAlternate),
            "ascii_echo_shader_only" => Some(Self::AsciiEchoShaderOnly),
            _ => None,
        }
    }

    fn uniforms(self) -> BTreeMap<String, Value> {
        let ink = match self {
            Self::AsciiEchoAlternate => "#ff5763ff",
            Self::AsciiEchoShaderOnly => "#57f7ffff",
            Self::TubeRealUsage => {
                return tube_uniforms();
            }
        };
        BTreeMap::from([
            ("u_rows".into(), Value::Float(68.08)),
            ("u_paper".into(), Value::Color("#004a25ff".into())),
            ("u_ink".into(), Value::Color(ink.into())),
        ])
    }
}

fn tube_uniforms() -> BTreeMap<String, Value> {
    let mut uniforms = BTreeMap::new();
    for (key, number) in [
        ("u_hueSpread", 1.0),
        ("u_hueShadow", 1.0),
        ("u_thickness", 0.45),
        ("u_posY", 0.0),
        ("u_tilt", 0.0),
        ("u_curveAmt", 0.0),
        ("u_curveScale", 0.25),
        ("u_curvePhase", -1.0),
        ("u_loopDur", 7.3),
        ("u_sweepWidth", 0.28),
        ("u_bloomAmt", 0.75),
        ("u_flexAmt", 0.0),
        ("u_focusX", 0.0),
        ("u_focusY", 0.0),
        ("u_focusSize", 0.46),
        ("u_softness", 1.6),
        ("u_glowSpill", 0.58),
    ] {
        uniforms.insert(key.into(), Value::Float(number));
    }
    uniforms.insert("u_key".into(), Value::Color("#ffffffff".into()));
    uniforms
}

#[derive(Debug, Clone)]
pub enum ShaderSourceKind {
    File,
    Reference(String),
    Sample(ShaderSample),
    Catalog(usize),
}

#[derive(Debug, Clone)]
pub struct ShaderSourceRequest {
    ticket: Arc<()>,
    gallery: bool,
    pub kind: ShaderSourceKind,
}

pub struct ShaderSourceFile {
    pub name: String,
    pub glsl: String,
}

/// Scope held by a Goodies session opened by an actual Shader card.
#[derive(Debug, Clone)]
pub struct ShaderGalleryScope {
    identity: Arc<()>,
    revision: u64,
}

impl PartialEq for ShaderGalleryScope {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision && Arc::ptr_eq(&self.identity, &other.identity)
    }
}

impl ShaderGalleryScope {
    pub fn capture(state: &EditorState) -> Option<Self> {
        let owner = live_owner(state)?;
        Some(Self {
            identity: owner.shader_picker.identity.as_ref()?.clone(),
            revision: owner.revision,
        })
    }

    pub fn is_current(&self, state: &EditorState) -> bool {
        live_owner(state).is_some_and(|owner| {
            owner.revision == self.revision
                && owner
                    .shader_picker
                    .identity
                    .as_ref()
                    .is_some_and(|identity| Arc::ptr_eq(identity, &self.identity))
        })
    }
}

/// A catalogue request cannot take ownership of an in-progress card edit.
pub(crate) fn catalog_row_idle(state: &EditorState) -> bool {
    let Some(owner) = live_owner(state) else {
        return false;
    };
    let picker = &owner.shader_picker;
    body(state).is_some()
        && picker.ticket.is_none()
        && picker.image.ticket.is_none()
        && picker.range_drag.is_none()
        && picker.color.is_none()
        && !matches!(
            state.ui.property_focus,
            Some(
                crate::PropertyFocus::ShaderEffectSource(_)
                    | crate::PropertyFocus::ShaderEffectParameter(..)
                    | crate::PropertyFocus::ShaderEffectTexture(..)
                    | crate::PropertyFocus::ShaderEffectColor(..)
            )
        )
}

pub(crate) fn replace_catalog_shader(state: &mut EditorState, mut next: ShaderEffectBody) -> bool {
    if !catalog_row_idle(state) {
        return false;
    }
    let Some(old) = body(state) else {
        return false;
    };
    next.visible = old.visible;
    old == &next || replace(state, next, false)
}

pub fn apply_shader_gallery_sample(state: &mut EditorState, sample: ShaderSample) -> bool {
    apply_scoped_shader_source(state, ShaderSourceKind::Sample(sample))
}

/// Resolve the exact published recipe only from a live Shader Gallery.
/// Recipes that need companion bitmaps are not installed with missing inputs.
pub fn apply_shader_catalog_entry(state: &mut EditorState, entry: usize) -> bool {
    if !crate::pen_shader_catalog::tile(entry).is_some_and(|(_, tile)| !tile.has_bitmaps) {
        return false;
    }
    apply_scoped_shader_source(state, ShaderSourceKind::Catalog(entry))
}

fn apply_scoped_shader_source(state: &mut EditorState, kind: ShaderSourceKind) -> bool {
    if !state
        .editor_ui
        .scene_template_center
        .shader_effect_scope
        .as_ref()
        .is_some_and(|scope| scope.is_current(state))
    {
        return false;
    }
    start_shader_source(state, kind, true)
}

/// Record a source action only when the current card still owns the shader.
/// This same handoff is used by mouse, accessibility, keyboard and Goodies.
pub fn request_shader_source(state: &mut EditorState, kind: ShaderSourceKind) -> bool {
    start_shader_source(state, kind, false)
}

fn start_shader_source(state: &mut EditorState, kind: ShaderSourceKind, gallery: bool) -> bool {
    if !gallery && matches!(kind, ShaderSourceKind::Catalog(_)) {
        return false;
    }
    let Some(old) = body(state) else {
        return false;
    };
    if matches!(&kind, ShaderSourceKind::Reference(reference) if reference.is_empty()) {
        if old.pen_shader.is_none() && old.sksl.is_none() && old.preset.is_none() {
            return false;
        }
        let visible = old.visible;
        return replace(state, new_body(visible, String::new(), None, None), false);
    }
    let picker = &mut state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker;
    let ticket = Arc::new(());
    picker.ticket = Some(ticket.clone());
    picker.pending = Some(ShaderSourceRequest {
        ticket,
        kind,
        gallery,
    });
    state.editor_ui.shader_effect_notice = None;
    true
}

pub fn take_shader_source_request(state: &mut EditorState) -> Option<ShaderSourceRequest> {
    index(state)?;
    state
        .ui
        .inner_shadow_inspector
        .as_mut()?
        .shader_picker
        .pending
        .take()
}

impl ShaderSourceRequest {
    pub fn is_current(&self, state: &EditorState) -> bool {
        (!self.gallery
            || state
                .editor_ui
                .scene_template_center
                .shader_effect_scope
                .as_ref()
                .is_some_and(|scope| scope.is_current(state)))
            && live_owner(state)
                .and_then(|owner| owner.shader_picker.ticket.as_ref())
                .is_some_and(|ticket| Arc::ptr_eq(ticket, &self.ticket))
    }
}

/// Install bytes only after the shared fragment adapter and the actual
/// host compiler accept them. Failed picks/samples leave the working
/// program intact. A typed new reference remains recoverable in the file
/// when it cannot be resolved, as in the reference editor.
pub fn finish_shader_source(
    state: &mut EditorState,
    request: ShaderSourceRequest,
    result: Result<ShaderSourceFile, String>,
    validate: impl FnOnce(&str) -> Result<(), String>,
) -> bool {
    if !request.is_current(state) {
        return false;
    }
    let row = index(state).unwrap();
    let Some(old) = body(state) else {
        return false;
    };
    let visible = old.visible;
    let current_url = old.pen_shader.as_ref().map(|source| source.url.clone());
    state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker
        .ticket = None;
    let result = result.and_then(|file| {
        let program = pen_glsl::compile(&file.glsl).map_err(|error| error.to_string())?;
        program.validate_runtime_inputs(std::iter::empty::<&str>())?;
        validate(&program.sksl)?;
        Ok(file)
    });
    match result {
        Ok(file) => {
            let close_on_redo =
                !request.gallery && matches!(request.kind, ShaderSourceKind::Sample(_));
            let (url, uniforms) = match request.kind {
                ShaderSourceKind::Reference(reference) => (reference, None),
                ShaderSourceKind::File => (file.name, None),
                ShaderSourceKind::Sample(sample) => {
                    (sample.document_reference().into(), Some(sample.uniforms()))
                }
                ShaderSourceKind::Catalog(entry) => {
                    let Some((_, tile)) = crate::pen_shader_catalog::tile(entry) else {
                        return false;
                    };
                    (tile.document_reference(), Some(tile.uniforms.clone()))
                }
            };
            // A re-picked identical file should not erase parameter edits.
            if uniforms.is_none() {
                if let Some(old) = body(state) {
                    if old.pen_shader.as_ref().is_some_and(|s| {
                        s.url == url && s.glsl.as_deref() == Some(file.glsl.as_str())
                    }) {
                        return true;
                    }
                }
            }
            let _ = replace(
                state,
                new_body(visible, url, Some(file.glsl), uniforms),
                close_on_redo,
            );
            if request.gallery {
                state.editor_ui.close_scene_template_center();
            }
        }
        Err(message) => {
            if let ShaderSourceKind::Reference(reference) = request.kind {
                if current_url.as_deref() != Some(reference.as_str()) {
                    let _ = replace(state, new_body(visible, reference, None, None), false);
                }
            }
            state.editor_ui.shader_effect_notice = Some(ShaderFillNotice {
                node: state.selection.anchor.clone(),
                revision: state.document_revision(),
                index: row,
                message,
                source_draft: None,
            });
        }
    }
    true
}

fn new_body(
    visible: Option<bool>,
    url: String,
    glsl: Option<String>,
    uniforms: Option<BTreeMap<String, Value>>,
) -> ShaderEffectBody {
    ShaderEffectBody {
        visible,
        preset: None,
        sksl: None,
        uniforms,
        pen_shader: Some(PenShaderSource { url, glsl }),
    }
}

#[cfg(test)]
#[path = "inner_shadow_shader_tests.rs"]
mod tests;
