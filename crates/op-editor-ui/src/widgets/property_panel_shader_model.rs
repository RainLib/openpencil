//! Authoring on top of the existing .op ShaderFillBody. Presets keep their
//! compact identifiers and only store authored overrides, not expanded SkSL.

use std::collections::BTreeMap;

use jian_ops_schema::style::{
    PenEffect, PenFill, ShaderEffectBody, ShaderFillBody, ShaderTexture,
    ShaderUniformValue as Value,
};
use op_editor_core::{EditorCommand, EditorState};

pub(crate) const DEFAULT_SKSL: &str = "uniform half4 tint;\nhalf4 main(float2 p) { return tint; }";
const MAX_SOURCE_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderSourceChoice {
    IridescentGlass,
    SparkBurst,
    Candlesticks,
    Turbulence,
    Custom,
}

impl ShaderSourceChoice {
    pub(crate) const ALL: [Self; 5] = [
        Self::IridescentGlass,
        Self::SparkBurst,
        Self::Candlesticks,
        Self::Turbulence,
        Self::Custom,
    ];

    pub(crate) fn preset(self) -> Option<&'static str> {
        Some(match self {
            Self::IridescentGlass => "iridescent_glass",
            Self::SparkBurst => "spark_burst",
            Self::Candlesticks => "candlesticks_3d",
            Self::Turbulence => "turbulence",
            Self::Custom => return None,
        })
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::IridescentGlass => "Iridescent Glass",
            Self::SparkBurst => "Spark Burst",
            Self::Candlesticks => "Candlesticks 3D",
            Self::Turbulence => "Turbulence",
            Self::Custom => "Custom SkSL",
        }
    }

    fn known_preset(body: &ShaderFillBody) -> Option<Self> {
        let preset = body.preset.as_deref()?;
        Self::ALL
            .iter()
            .copied()
            .find(|c| c.preset() == Some(preset))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UniformKind {
    Number,
    Vector(usize),
    Color,
    Texture(TextureStage),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextureStage {
    Fill,
    Effect,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShaderParameter {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) value: Value,
    kind: UniformKind,
    bound: bool,
}

impl ShaderParameter {
    pub(crate) fn type_label(&self) -> &'static str {
        match self.kind {
            UniformKind::Number => "Number",
            UniformKind::Vector(2) => "Vec2",
            UniformKind::Vector(3) => "Vec3",
            UniformKind::Vector(_) => "Vec4",
            UniformKind::Color => "Color",
            UniformKind::Texture(_) => "Texture",
        }
    }

    pub(crate) fn draft(&self) -> String {
        match &self.value {
            Value::Float(value) => value.to_string(),
            Value::Bool(value) => value.to_string(),
            Value::Vec(values) => values
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            Value::Color(value) => value.clone(),
            Value::Texture(_) if !self.bound => "Unbound".into(),
            Value::Texture(ShaderTexture::PreviousFill) => "Previous fill".into(),
            Value::Texture(ShaderTexture::Backdrop) => "Backdrop".into(),
            Value::Texture(ShaderTexture::Object) => "Object".into(),
            Value::Texture(ShaderTexture::Image { url }) => format!("Image: {}", url.as_str()),
        }
    }

    pub(crate) fn is_texture(&self) -> bool {
        matches!(self.kind, UniformKind::Texture(_))
    }

    pub(crate) fn texture_sources(&self) -> &'static str {
        match self.kind {
            UniformKind::Texture(TextureStage::Effect) => "Object · Backdrop · Unbound",
            _ => "Previous fill · Backdrop · Unbound",
        }
    }

    fn parse(&self, draft: &str) -> Result<Value, ShaderEditError> {
        let raw = draft;
        let draft = draft.trim();
        match self.kind {
            UniformKind::Number => {
                let value = draft
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or(ShaderEditError::InvalidNumber)?;
                if self.name == "numOctaves"
                    && self.label == "Octaves"
                    && !matches!(
                        op_util::shader_preset::resolve_num_octaves(value),
                        op_util::shader_preset::OctaveResolution::Exact(_)
                    )
                {
                    return Err(ShaderEditError::InvalidOctaves);
                }
                Ok(Value::Float(value))
            }
            UniformKind::Vector(count) => {
                let values = draft
                    .split(',')
                    .map(|part| {
                        part.trim()
                            .parse::<f32>()
                            .ok()
                            .filter(|value| value.is_finite())
                    })
                    .collect::<Option<Vec<_>>>();
                values
                    .filter(|values| values.len() == count)
                    .map(Value::Vec)
                    .ok_or(ShaderEditError::InvalidVector(count))
            }
            UniformKind::Color => exact_color(draft)
                .map(Value::Color)
                .ok_or(ShaderEditError::InvalidColor),
            UniformKind::Texture(stage) => parse_texture(stage, raw)
                .and_then(|texture| texture.ok_or(ShaderEditError::InvalidTexture))
                .map(Value::Texture),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ShaderFillSummary {
    pub(crate) choice: Option<ShaderSourceChoice>,
    pub(crate) source: String,
    pub(crate) catalog_name: Option<String>,
    pub(crate) parameters: Vec<ShaderParameter>,
    pub(crate) info: Option<[&'static str; 2]>,
    pub(crate) notice: Option<op_editor_core::ui_draft::ShaderFillNotice>,
}

impl ShaderFillSummary {
    pub(crate) fn of(body: &ShaderFillBody) -> Self {
        let known = ShaderSourceChoice::known_preset(body);
        let source = body.sksl.clone().unwrap_or_default();
        let catalog_name = op_editor_core::pen_glsl::catalog_fill::reference(body)
            .and_then(|reference| reference.strip_prefix("shaders/"))
            .map(str::to_owned);
        let choice = known.or_else(|| body.preset.is_none().then_some(ShaderSourceChoice::Custom));
        let (parameters, legacy_values) = match known {
            Some(preset) => preset_parameters(preset, body),
            None => custom_parameters(&source, body),
        };
        let info = if known.is_none() && source.trim().is_empty() {
            Some(["No SkSL source.", "Showing the fallback color."])
        } else if choice.is_none() {
            Some(["Unknown preset.", "Using the embedded SkSL fallback."])
        } else if legacy_values {
            Some([
                "Unsupported authored parameters.",
                "Their values are kept on disk.",
            ])
        } else if matches!(known, Some(ShaderSourceChoice::SparkBurst)) {
            Some(["One-shot preset.", "Use Sample Time to preview a frame."])
        } else {
            None
        };
        Self {
            choice,
            source,
            catalog_name,
            parameters,
            info,
            notice: None,
        }
    }

    pub(crate) fn shows_source(&self) -> bool {
        self.choice.is_none() || self.choice == Some(ShaderSourceChoice::Custom)
    }
}

fn preset_parameters(
    preset: ShaderSourceChoice,
    body: &ShaderFillBody,
) -> (Vec<ShaderParameter>, bool) {
    use ShaderSourceChoice::*;
    // Defaults mirror the existing loader. Correct legacy scalar turbulence
    // frequencies in the UI without rewriting them until a user makes an edit.
    let specs: &[(&str, &str, &[f32])] = match preset {
        IridescentGlass => &[
            (
                "sphere",
                "Sphere · X, Y, radius, intensity",
                &[0.5, 0.5, 0.4, 1.0],
            ),
            ("sampleTime", "Sample Time · −1 plays", &[-1.0]),
        ],
        SparkBurst => &[
            ("origin", "Origin · X, Y", &[0.5, 0.65]),
            (
                "burst",
                "Burst · start, life, speed, gravity",
                &[0.0, 1.5, 220.0, 90.0],
            ),
            ("tint", "Tint · R, G, B", &[0.2, 1.0, 0.65]),
            ("sampleTime", "Sample Time · −1 plays", &[-1.0]),
        ],
        Candlesticks => &[
            ("lens", "Lens", &[900.0, 0.34, 0.2, 1.0]),
            ("focal", "Focal", &[1250.0]),
            ("edgeSoftness", "Edge Softness", &[0.8]),
            ("stage", "Stage", &[90.0, 0.0, 0.0, 0.0]),
            ("sampleTime", "Sample Time · −1 plays", &[-1.0]),
        ],
        Turbulence => &[
            ("baseFrequency", "Frequency · X, Y", &[0.08, 0.08]),
            ("seed", "Seed", &[0.0]),
            (
                "numOctaves",
                "Octaves",
                &[op_util::shader_preset::DEFAULT_NUM_OCTAVES as f32],
            ),
        ],
        Custom => &[],
    };
    let authored = |name| body.uniforms.as_ref().and_then(|v| v.get(name));
    let mut legacy_values = body.uniforms.as_ref().is_some_and(|map| {
        map.keys()
            .any(|name| !specs.iter().any(|spec| spec.0 == name))
    });
    let rows = specs
        .iter()
        .map(|&(name, label, values)| {
            let kind = if values.len() == 1 {
                UniformKind::Number
            } else {
                UniformKind::Vector(values.len())
            };
            let value = match authored(name) {
                Some(Value::Float(value)) if name == "baseFrequency" && value.is_finite() => {
                    Value::Vec(vec![*value, *value])
                }
                Some(Value::Float(value)) if name == "numOctaves" => {
                    let resolution = op_util::shader_preset::resolve_num_octaves(*value);
                    legacy_values |= !matches!(
                        resolution,
                        op_util::shader_preset::OctaveResolution::Exact(_)
                    );
                    Value::Float(resolution.effective() as f32)
                }
                Some(Value::Vec(values))
                    if matches!(kind, UniformKind::Number)
                        && values.len() == 1
                        && name != "seed"
                        && name != "numOctaves"
                        && values[0].is_finite() =>
                {
                    Value::Float(values[0])
                }
                Some(value) if compatible(kind, value) => value.clone(),
                Some(_) => {
                    legacy_values = true;
                    initial_number(values)
                }
                None => initial_number(values),
            };
            ShaderParameter {
                name: name.into(),
                label: label.into(),
                value,
                kind,
                bound: true,
            }
        })
        .collect();
    (rows, legacy_values)
}

fn initial_number(values: &[f32]) -> Value {
    if let [number] = values {
        Value::Float(*number)
    } else {
        Value::Vec(values.to_vec())
    }
}

fn exact_color(color: &str) -> Option<String> {
    let color = color.strip_prefix('#').unwrap_or(color);
    (matches!(color.len(), 3 | 6 | 8) && color.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("#{}", color.to_ascii_lowercase()))
}

fn compatible(kind: UniformKind, value: &Value) -> bool {
    match (kind, value) {
        (UniformKind::Number, Value::Float(v)) => v.is_finite(),
        (UniformKind::Vector(n), Value::Vec(v)) => v.len() == n && v.iter().all(|v| v.is_finite()),
        (UniformKind::Color, Value::Color(v)) => exact_color(v).is_some() || v.starts_with('$'),
        (UniformKind::Texture(_), Value::Texture(_)) => true,
        _ => false,
    }
}

fn default_value(kind: UniformKind) -> Value {
    match kind {
        UniformKind::Number => Value::Float(0.0),
        UniformKind::Vector(n) => Value::Vec(vec![0.0; n]),
        UniformKind::Color => Value::Color("#808080".into()),
        UniformKind::Texture(TextureStage::Fill) => Value::Texture(ShaderTexture::PreviousFill),
        UniformKind::Texture(TextureStage::Effect) => Value::Texture(ShaderTexture::Object),
    }
}

/// Find simple SkSL uniform declarations, ignoring comments. This only
/// proposes inspector rows; the actual host compiler validates the program.
/// Unsupported declarations stay on disk but have no writable control.
fn declarations(source: &str) -> BTreeMap<String, Option<UniformKind>> {
    let mut words = Vec::new();
    let mut rest = source;
    while !rest.is_empty() {
        if let Some(comment) = rest.strip_prefix("//") {
            rest = comment.find('\n').map_or("", |end| &comment[end + 1..]);
        } else if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.find("*/").map_or("", |end| &comment[end + 2..]);
        } else {
            let first = rest.chars().next().expect("nonempty");
            if first.is_ascii_alphanumeric() || first == '_' {
                let len = rest
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                words.push(&rest[..len]);
                rest = &rest[len..];
                continue;
            }
            if !first.is_whitespace() {
                words.push(&rest[..first.len_utf8()]);
            }
            rest = &rest[first.len_utf8()..];
        }
    }
    let mut result = BTreeMap::new();
    for (index, row) in words.windows(4).enumerate() {
        let ["uniform", ty, name, tail] = row else {
            continue;
        };
        let color_layout = index >= 4 && words[index - 4..index] == ["layout", "(", "color", ")"];
        let kind = match (*ty, *name, *tail) {
            ("float" | "half", "time", ";") | ("float2" | "half2", "size", ";") => continue,
            ("float" | "half", _, ";") => Some(UniformKind::Number),
            ("float2" | "half2", _, ";") => Some(UniformKind::Vector(2)),
            ("float3" | "half3", _, ";") => Some(UniformKind::Vector(3)),
            ("float4" | "half4", _, ";") if color_layout => Some(UniformKind::Color),
            ("float4" | "half4", _, ";") => Some(UniformKind::Vector(4)),
            ("shader", _, ";") => Some(UniformKind::Texture(TextureStage::Fill)),
            _ => None,
        };
        result.insert((*name).to_owned(), kind);
    }
    result
}

fn kind_with_authored_color(kind: UniformKind, value: Option<&Value>) -> UniformKind {
    if kind == UniformKind::Vector(4) && matches!(value, Some(Value::Color(_))) {
        UniformKind::Color
    } else {
        kind
    }
}

fn custom_parameters(source: &str, body: &ShaderFillBody) -> (Vec<ShaderParameter>, bool) {
    let declared = declarations(source);
    let mut legacy_values = body
        .uniforms
        .as_ref()
        .is_some_and(|map| map.keys().any(|name| !declared.contains_key(name)));
    let rows = declared
        .into_iter()
        .filter_map(|(name, kind)| {
            let Some(kind) = kind else {
                legacy_values = true;
                return None;
            };
            let existing = body.uniforms.as_ref().and_then(|v| v.get(&name));
            let kind = kind_with_authored_color(kind, existing);
            let bound = existing.is_some_and(|value| compatible(kind, value));
            let value = match existing {
                Some(value) if compatible(kind, value) => value.clone(),
                Some(_) => {
                    legacy_values = true;
                    default_value(kind)
                }
                None => default_value(kind),
            };
            Some(ShaderParameter {
                label: name.clone(),
                name,
                value,
                kind,
                bound,
            })
        })
        .collect();
    (rows, legacy_values)
}

fn parse_texture(
    stage: TextureStage,
    input: &str,
) -> Result<Option<ShaderTexture>, ShaderEditError> {
    let draft = input.trim();
    if draft.eq_ignore_ascii_case("Unbound") {
        return Ok(None);
    }
    if stage == TextureStage::Fill && draft.eq_ignore_ascii_case("Previous fill") {
        return Ok(Some(ShaderTexture::PreviousFill));
    }
    if stage == TextureStage::Effect && draft.eq_ignore_ascii_case("Object") {
        return Ok(Some(ShaderTexture::Object));
    }
    if draft.eq_ignore_ascii_case("Backdrop") {
        return Ok(Some(ShaderTexture::Backdrop));
    }
    if let Some((prefix, url)) = input.trim_start().split_once(':') {
        let url = url.strip_prefix(' ').unwrap_or(url);
        if prefix.eq_ignore_ascii_case("Image")
            && !url.trim().is_empty()
            && !url.chars().any(char::is_control)
        {
            // Only author the reference. Project assets are resolved by
            // the existing grants, independently of the Inspector draft.
            return Ok(Some(ShaderTexture::Image { url: url.into() }));
        }
    }
    Err(ShaderEditError::InvalidTexture)
}

/// Embedded effects use the same child declaration grammar as fills but have
/// a different source-stage input. The built-in Goodies keep implicit inputs.
pub(crate) fn effect_parameters(body: &ShaderEffectBody) -> Vec<ShaderParameter> {
    if matches!(
        body.preset.as_deref(),
        Some("ascii" | "dispersion" | "glass" | op_editor_core::ascii_motion::PRESET)
    ) {
        return Vec::new();
    }
    let kind = UniformKind::Texture(TextureStage::Effect);
    declarations(body.sksl.as_deref().unwrap_or_default())
        .into_iter()
        .filter(|(_, kind)| matches!(kind, Some(UniformKind::Texture(_))))
        .map(|(name, _)| {
            let value = body
                .uniforms
                .as_ref()
                .and_then(|values| values.get(&name))
                .filter(|value| compatible(kind, value));
            ShaderParameter {
                label: name.clone(),
                name,
                kind,
                bound: value.is_some(),
                value: value.cloned().unwrap_or_else(|| default_value(kind)),
            }
        })
        .collect()
}

pub(crate) fn edit_effect_texture(
    state: &mut EditorState,
    index: usize,
    row: usize,
    draft: &str,
) -> Result<(), ShaderEditError> {
    let Some(PenEffect::Shader(effect)) = state
        .selected_node()
        .and_then(|node| op_editor_core::fills::node_effects(node).get(index))
    else {
        return Err(ShaderEditError::MissingEffect);
    };
    let params = effect_parameters(effect);
    let param = params.get(row).ok_or(ShaderEditError::MissingEffect)?;
    if param.draft() == draft {
        return Ok(());
    }
    let value = parse_texture(TextureStage::Effect, draft)?;
    state
        .set_selected_effect_texture(index, &param.name, value)
        .then_some(())
        .ok_or(ShaderEditError::MissingEffect)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShaderEditError {
    InvalidNumber,
    InvalidVector(usize),
    InvalidColor,
    InvalidTexture,
    InvalidOctaves,
    EmptySource,
    SourceTooLarge,
    Compile(String),
    CompilerPending,
    CompilerUnavailable,
    MissingFill,
    MissingEffect,
}

impl ShaderEditError {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::InvalidNumber => "Enter a finite number.".into(),
            Self::InvalidVector(n) => format!("Enter {n} comma-separated finite numbers."),
            Self::InvalidColor => "Enter #RGB, #RRGGBB, or #RRGGBBAA.".into(),
            Self::InvalidTexture => "Use one of the listed texture inputs.".into(),
            Self::InvalidOctaves => "Enter a whole number from 1 to 6.".into(),
            Self::EmptySource => "Enter an SkSL program before applying.".into(),
            Self::SourceTooLarge => "SkSL source exceeds 32 KiB.".into(),
            Self::Compile(detail) => format!("SkSL rejected. {detail}"),
            Self::CompilerPending => "Shader compiler is loading. Apply again shortly.".into(),
            Self::CompilerUnavailable => {
                "Shader compiler is unavailable. Reopen the editor to retry.".into()
            }
            Self::MissingFill => "This fill is no longer editable.".into(),
            Self::MissingEffect => "This effect is no longer editable.".into(),
        }
    }
}

pub(crate) fn choose_source(
    state: &mut EditorState,
    index: usize,
    choice: ShaderSourceChoice,
) -> Result<(), ShaderEditError> {
    let previous = selected_fill(state, index)?;
    if let PenFill::Shader(body) = previous {
        if ShaderSourceChoice::known_preset(body) == Some(choice)
            || (choice == ShaderSourceChoice::Custom && body.preset.is_none())
        {
            return Ok(());
        }
    }
    use PenFill::*;
    let (opacity, blend_mode, explain, color) = match previous {
        Solid(b) => (b.opacity, &b.blend_mode, &b.explain, Some(b.color.as_str())),
        LinearGradient(b) => (
            b.opacity,
            &b.blend_mode,
            &b.explain,
            b.stops.first().map(|s| s.color.as_str()),
        ),
        RadialGradient(b) => (
            b.opacity,
            &b.blend_mode,
            &b.explain,
            b.stops.first().map(|s| s.color.as_str()),
        ),
        MeshGradient(b) => (
            b.opacity,
            &b.blend_mode,
            &b.explain,
            b.stops.first().map(|s| s.color.as_str()),
        ),
        Image(b) => (b.opacity, &b.blend_mode, &b.explain, None),
        Shader(b) => (
            b.opacity,
            &b.blend_mode,
            &b.explain,
            b.uniforms.as_ref().and_then(|map| {
                map.values().find_map(|value| {
                    if let Value::Color(c) = value {
                        Some(c.as_str())
                    } else {
                        None
                    }
                })
            }),
        ),
    };
    let uniforms = match choice {
        ShaderSourceChoice::Custom => Some(BTreeMap::from([(
            "tint".into(),
            Value::Color(
                color
                    .and_then(exact_color)
                    .unwrap_or_else(|| "#808080".into()),
            ),
        )])),
        // A one-shot burst may have expired by the time the user adds it.
        // Start with an inspectable still; the user can opt into the clock.
        ShaderSourceChoice::SparkBurst => {
            Some(BTreeMap::from([("sampleTime".into(), Value::Float(0.2))]))
        }
        _ => None,
    };
    replace(
        state,
        index,
        ShaderFillBody {
            preset: choice.preset().map(str::to_owned),
            sksl: (choice == ShaderSourceChoice::Custom).then(|| DEFAULT_SKSL.into()),
            uniforms,
            explain: explain.clone(),
            opacity,
            blend_mode: blend_mode.clone(),
        },
    )
}

pub(crate) fn edit_source(
    state: &mut EditorState,
    index: usize,
    draft: &str,
    validate: impl FnOnce(&str) -> Result<(), ShaderEditError>,
) -> Result<(), ShaderEditError> {
    let body = selected_shader(state, index)?;
    if ShaderSourceChoice::known_preset(body).is_some() {
        return Err(ShaderEditError::MissingFill);
    }
    if body.sksl.as_deref() == Some(draft) {
        return Ok(());
    }
    if draft.trim().is_empty() {
        return Err(ShaderEditError::EmptySource);
    }
    if draft.len() > MAX_SOURCE_BYTES {
        return Err(ShaderEditError::SourceTooLarge);
    }
    validate(draft)?;
    let mut next = body.clone();
    next.preset = None;
    next.sksl = Some(draft.to_owned());
    let declared = declarations(draft);
    if let Some(values) = &mut next.uniforms {
        values.retain(|name, value| match declared.get(name) {
            Some(Some(kind)) => compatible(kind_with_authored_color(*kind, Some(value)), value),
            // The inspector does not implement the full SkSL declaration
            // grammar. Preserve advanced or unrecognized authored bindings.
            Some(None) | None => true,
        });
    }
    replace(state, index, next)
}

pub(crate) fn edit_parameter(
    state: &mut EditorState,
    index: usize,
    row: usize,
    draft: &str,
) -> Result<(), ShaderEditError> {
    let body = selected_shader(state, index)?;
    let summary = ShaderFillSummary::of(body);
    let param = summary
        .parameters
        .get(row)
        .ok_or(ShaderEditError::MissingFill)?;
    if param.draft() == draft {
        return Ok(());
    }
    let mut next = body.clone();
    if param.is_texture() && draft.trim().eq_ignore_ascii_case("Unbound") {
        if let Some(uniforms) = &mut next.uniforms {
            uniforms.remove(&param.name);
            if uniforms.is_empty() {
                next.uniforms = None;
            }
        }
    } else {
        let value = param.parse(draft)?;
        next.uniforms
            .get_or_insert_with(BTreeMap::new)
            .insert(param.name.clone(), value);
    }
    replace(state, index, next)
}

fn selected_fill(state: &EditorState, index: usize) -> Result<&PenFill, ShaderEditError> {
    state
        .selected_node()
        .and_then(op_editor_core::fills::node_fills)
        .and_then(|fills| fills.get(index))
        .ok_or(ShaderEditError::MissingFill)
}

fn selected_shader(state: &EditorState, index: usize) -> Result<&ShaderFillBody, ShaderEditError> {
    match selected_fill(state, index)? {
        PenFill::Shader(body) => Ok(body),
        _ => Err(ShaderEditError::MissingFill),
    }
}

fn replace(
    state: &mut EditorState,
    index: usize,
    body: ShaderFillBody,
) -> Result<(), ShaderEditError> {
    let fill = PenFill::Shader(body);
    if selected_fill(state, index)? == &fill {
        return Ok(());
    }
    state
        .apply(EditorCommand::ReplaceNodeFill {
            node_id: state.selection.anchor.clone(),
            index,
            fill: Box::new(fill),
        })
        .then_some(())
        .ok_or(ShaderEditError::MissingFill)
}
