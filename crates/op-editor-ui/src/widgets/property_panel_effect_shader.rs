//! Selection-owned Shader Effect card. Layout is pure screen geometry. The
//! guarded core row owns the source; the host resolves files, URLs and samples.

use jian_ops_schema::style::{PenEffect, ShaderEffectBody};

use super::shader_geometry::{self as geometry, Element, Part};
use super::shader_loaded::{self as loaded, View};
use super::*;
use crate::widgets::property_panel_action::ShaderEffectTarget;
use crate::widgets::{canvas_text_wrap, text_metrics};

#[cfg(test)]
pub(super) use super::shader_input::focus_source;
pub(super) use super::shader_input::{
    activate, clear_focus, focused, hover, ime_rect, key, press, press_focused, scroll, tab,
    text_focused,
};

pub(super) const INSET: f32 = 8.0;
pub(super) const FONT: f32 = 12.0;
const RADIUS: f32 = 6.0;

struct Sample {
    name: (&'static str, &'static str),
    id: Option<&'static str>,
}

// The other four cells are informational: no imported Pen poster/program,
// no preview button, and no route to a look-alike legacy preset.
const SAMPLES: [Sample; geometry::SUGGESTION_COUNT] = [
    Sample {
        name: (
            "effects.shaderSampleAsciiAlternate",
            "ASCII Echo — Alternate palette",
        ),
        id: Some("ascii_echo_alternate"),
    },
    Sample {
        name: ("effects.shaderSampleFrostAlternate", "Frost — Alternate"),
        id: None,
    },
    Sample {
        name: (
            "effects.shaderSampleLiquidGlass",
            "Liquid Glass — Photo controls",
        ),
        id: None,
    },
    Sample {
        name: ("effects.shaderSampleRimGlass", "Rim Glass — Detail"),
        id: None,
    },
    Sample {
        name: ("effects.shaderSampleAsciiOnly", "ASCII Echo — Shader only"),
        id: Some("ascii_echo_shader_only"),
    },
    Sample {
        name: ("effects.shaderSampleSmoke", "Smoke — Original smoke"),
        id: None,
    },
];

const EMPTY_CONTROLS: [Element; 10] = [
    Element::Source,
    Element::ChooseFile,
    Element::Suggestion(0),
    Element::Suggestion(1),
    Element::Suggestion(2),
    Element::Suggestion(3),
    Element::Suggestion(4),
    Element::Suggestion(5),
    Element::Gallery,
    Element::Tip,
];
const LOADED_CONTROLS: [Element; 3] = [Element::Source, Element::ChooseFile, Element::SourceStatus];

impl Element {
    /// Core `shader_picker` view IDs. The trigger continues to use `type_picker`.
    pub(super) fn key(self) -> usize {
        match self {
            Self::Source => 0,
            Self::ChooseFile => 1,
            Self::Suggestion(slot) => 2 + usize::from(slot),
            Self::Gallery => 8,
            Self::Tip => 9,
            Self::SourceStatus => 10,
            Self::SourceCaption => 11,
            Self::SourceReference => 12,
            Self::Parameter(i, Part::ImageChooseFile) => (1usize << (usize::BITS - 2)) | (i * 2),
            Self::Parameter(i, Part::ImageLocate) => (1usize << (usize::BITS - 2)) | (i * 2 + 1),
            Self::Parameter(i, part) => 16 + i * 8 + part.slot(),
            Self::Swatch(i) => 2048 + i,
        }
    }

    pub(super) fn interactive(self) -> bool {
        match self {
            Self::Suggestion(slot) => SAMPLES[usize::from(slot)].id.is_some(),
            Self::Tip | Self::SourceStatus | Self::SourceCaption | Self::SourceReference => false,
            Self::Parameter(_, part) => {
                matches!(
                    part,
                    Part::Value | Part::Mode(_) | Part::ImageReference | Part::ImageChooseFile
                )
            }
            _ => true,
        }
    }

    pub(super) fn label<'a>(self, state: &'a EditorState, view: &'a View) -> &'a str {
        match self {
            Self::Source => copy(state, "effects.shaderSourcePath", "Shader path or URL"),
            Self::ChooseFile => copy(state, "effects.shaderChooseFile", "Choose shader file"),
            Self::Suggestion(slot) => {
                let (key, english) = SAMPLES[usize::from(slot)].name;
                copy(state, key, english)
            }
            Self::Gallery => copy(state, "effects.shaderGallery", "Shader Gallery…"),
            Self::Tip => notice(state).map_or_else(
                || copy(state, "effects.shaderTip", "Tip: You can ask an agent to draft a shader from your description or find more shaders in Goodies."),
                |notice| notice.message.as_str(),
            ),
            Self::SourceStatus => status(state).0,
            Self::SourceCaption => copy(state, "effects.shaderUsedInFile", "Used in this file"),
            Self::SourceReference => {
                let url = url(state);
                let path = url.split(['?', '#']).next().unwrap_or(url);
                path.rsplit(['/', '\\']).find(|segment| !segment.is_empty()).unwrap_or(path)
            }
            Self::Parameter(_, Part::Mode(mode)) => loaded::mode_label(state, mode),
            Self::Parameter(i, Part::Preview) if view.mode(i) == Some(model::ShaderTextureMode::Image) => super::shader_image::preview_label(state, i),
            Self::Parameter(i, Part::Preview) => view.mode(i).map_or("", |mode| loaded::description(state, mode)),
            Self::Parameter(_, Part::ImageReference) => loaded::image_reference_label(state),
            Self::Parameter(_, Part::ImageChooseFile) => super::shader_image::choose_label(state),
            Self::Parameter(_, Part::ImageLocate) => super::shader_image::locate_label(state),
            Self::Parameter(i, _) => loaded::name(view.parameter(i)),
            Self::Swatch(i) => loaded::name(view.parameter(i)),
        }
    }

    pub(super) fn action(self, state: &EditorState) -> Option<A> {
        let target = ShaderEffectTarget::capture(state)?;
        Some(match self {
            Self::Source => A::FocusShaderEffectSource(target),
            Self::ChooseFile => A::ImportShaderEffectFile(target),
            Self::Suggestion(slot) => A::SelectShaderEffectSample {
                target,
                id: SAMPLES[usize::from(slot)].id?,
            },
            Self::Gallery => A::OpenShaderEffectGallery(target),
            Self::Parameter(parameter, Part::Value | Part::ImageReference) => {
                A::FocusShaderEffectParameter { target, parameter }
            }
            Self::Parameter(parameter, Part::Mode(mode)) => A::SetShaderEffectTextureMode {
                target,
                parameter,
                mode,
            },
            Self::Parameter(parameter, Part::ImageChooseFile) => {
                A::ImportShaderEffectImage { target, parameter }
            }
            _ => return None,
        })
    }
}

pub(super) fn copy(state: &EditorState, key: &'static str, english: &'static str) -> &'static str {
    let value = tr(state, key);
    if value == key {
        english
    } else {
        value
    }
}

pub(super) fn unavailable(state: &EditorState) -> &'static str {
    copy(state, "effects.shaderSampleUnavailable", "Unavailable")
}

fn active_shader(state: &EditorState) -> Option<&ShaderEffectBody> {
    let index = model::index(state)?;
    match op_editor_core::fills::node_effects(state.selected_node()?).get(index)? {
        PenEffect::Shader(body) => Some(body),
        _ => None,
    }
}

pub(super) fn url(state: &EditorState) -> &str {
    active_shader(state)
        .and_then(|body| body.pen_shader.as_ref())
        .map_or("", |s| s.url.as_str())
}

pub(super) fn has_body(state: &EditorState) -> bool {
    active_shader(state)
        .and_then(|body| body.pen_shader.as_ref())
        .and_then(|source| source.glsl.as_deref())
        .is_some_and(|source| !source.trim().is_empty())
}

pub(crate) fn can_add(state: &EditorState) -> bool {
    use op_editor_core::{
        CollabDocumentMutation as D, CollabEditSource, CollabGateAction as G,
        CollabUnsupportedFeature as U,
    };
    state.editor_ui.professional_canvas_visible()
        && state.property_panel_visible()
        && state.selection_count() == 1
        && state.selection.anchor.is_real()
        && state.is_editable(&state.selection.anchor)
        && state
            .selected_node()
            .is_some_and(op_editor_core::fills::node_supports_effects)
        && state
            .editor_ui
            .collab
            .gate(
                G::Document(D::Unsupported(U::Effects)),
                CollabEditSource::User,
            )
            .is_ok()
}

pub(super) fn notice(state: &EditorState) -> Option<&op_editor_core::ui_draft::ShaderFillNotice> {
    let index = model::index(state)?;
    state.editor_ui.shader_effect_notice.as_ref().filter(|n| {
        n.node == state.selection.anchor
            && n.revision == state.document_revision()
            && n.index == index
    })
}

pub(super) fn empty(state: &EditorState) -> bool {
    url(state).trim().is_empty()
        && active_shader(state).is_some_and(|body| {
            body.preset.is_none()
                && body
                    .sksl
                    .as_deref()
                    .is_none_or(|text| text.trim().is_empty())
        })
}

fn status(state: &EditorState) -> (&str, bool) {
    if let Some(notice) = notice(state) {
        return (&notice.message, true);
    }
    match active_shader(state).and_then(|body| body.pen_shader.as_ref()) {
        Some(source) if !source.url.trim().is_empty() => {
            if has_body(state) {
                (
                    copy(state, "effects.shaderSourceLoaded", "Shader source loaded"),
                    false,
                )
            } else {
                (
                    copy(
                        state,
                        "effects.shaderSourceUnresolved",
                        "Shader source not loaded",
                    ),
                    true,
                )
            }
        }
        _ => (
            copy(
                state,
                "effects.shaderLegacySource",
                "Embedded shader source",
            ),
            false,
        ),
    }
}

pub(super) fn authored_label(state: &EditorState) -> &str {
    notice(state)
        .and_then(|n| n.source_draft.as_deref())
        .unwrap_or_else(|| url(state))
}

pub(super) fn source_value(state: &EditorState) -> &str {
    if text_focused(state, Element::Source) {
        state.ui.property_input.text()
    } else {
        authored_label(state)
    }
}

pub(super) fn content_height(empty: bool) -> f32 {
    if empty {
        geometry::EMPTY_HEIGHT
    } else {
        geometry::SOURCE_HEIGHT
    }
}

pub(super) fn body(state: &EditorState, layout: Layout) -> View {
    let offset = state
        .ui
        .inner_shadow_inspector
        .as_ref()
        .map_or(0.0, |owner| owner.shader_picker.scroll);
    let fallback: &[Element] = if layout.empty_shader {
        &EMPTY_CONTROLS
    } else {
        &LOADED_CONTROLS
    };
    View::new(state, layout, fallback, offset)
}

pub(super) fn palette(theme: &Theme) -> Theme {
    if theme.background.r >= 0.5 {
        return *theme;
    }
    let neutral = |r: f32, b: f32| Color {
        r: r / 255.0,
        g: r / 255.0,
        b: b / 255.0,
        a: 1.0,
    };
    Theme {
        popover: neutral(39.0, 42.0),
        border: neutral(32.0, 32.0),
        muted: neutral(55.0, 58.0),
        ..*theme
    }
}

pub(super) fn centered(cx: &mut PaintCx<'_>, text: &str, r: Rect, size: f32, ink: Color) {
    let text = text_metrics::fit_chrome(cx.backend, text, (r.size.x - 12.0).max(0.0), size);
    let x = text_metrics::centered_text_x(cx.backend, &text, size, r);
    let y = jian_widgets::centered_text_baseline_y(r, size);
    cx.backend.draw_text(
        &TextLayout::single_run(&text, "system-ui", size, ink.to_jian(), Point2D::ZERO),
        Point2D::new(x, y),
    );
}

pub(super) fn wrap(cx: &mut PaintCx<'_>, text: &str, r: Rect, ink: Color) {
    let lines = canvas_text_wrap::wrap_lines_with_width(text, r.size.x, |line| {
        text_metrics::measure_chrome(cx.backend, line, 11.0)
    });
    let max = ((r.size.y - 13.0).max(0.0) / 16.0) as usize + 1;
    for (i, line) in lines.into_iter().take(max).enumerate() {
        super::label(
            cx,
            &line,
            r.origin.x,
            r.origin.y + 13.0 + i as f32 * 16.0,
            ink,
        );
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    layout: Layout,
    now: u64,
) {
    let body = body(state, layout);
    let hover = state
        .ui
        .inner_shadow_inspector
        .as_ref()
        .and_then(|owner| owner.shader_picker.hover);
    cx.backend.save();
    cx.backend.clip_rect(body.clip());
    if let Some(r) = body.divider() {
        cx.backend.fill_rect(r, theme.border);
    }
    loaded::outline_textures(cx, theme, &body);
    for &element in body.elements() {
        if body.visible(element).is_none() {
            continue;
        }
        let r = body.control(element);
        match element {
            Element::Source => {
                cx.backend.fill_round_rect(r, RADIUS, theme.muted);
                let active = text_focused(state, element);
                let fallback;
                let input = if active {
                    &state.ui.property_input
                } else {
                    fallback =
                        jian_core::text_input::TextInputState::with_text(authored_label(state));
                    &fallback
                };
                let baseline = jian_widgets::centered_text_baseline_y(r, FONT);
                crate::widgets::property_panel_text_input::paint_text_input_view(
                    cx,
                    theme,
                    input,
                    r,
                    FONT,
                    INSET,
                    baseline,
                    now,
                    element.label(state, &body),
                    active,
                );
            }
            Element::ChooseFile | Element::Gallery | Element::Suggestion(_) => {
                let hovered = hover == Some(element.key()) && element.interactive();
                cx.backend.fill_round_rect(r, RADIUS, theme.muted);
                if hovered {
                    cx.backend.fill_round_rect(r, RADIUS, theme.button_hover);
                }
                if element == Element::ChooseFile {
                    draw_icon(
                        cx.backend,
                        Icon::Upload,
                        center(r) - Point2D::new(7.0, 7.0),
                        14.0,
                        theme.foreground,
                        1.4,
                    );
                } else if element.interactive() {
                    centered(cx, element.label(state, &body), r, 11.0, theme.foreground);
                } else {
                    let title = Rect::xywh(
                        r.origin.x,
                        r.origin.y + r.size.y * 0.5 - 14.0,
                        r.size.x,
                        16.0,
                    );
                    centered(
                        cx,
                        element.label(state, &body),
                        title,
                        11.0,
                        theme.muted_foreground,
                    );
                    let badge =
                        Rect::xywh(r.origin.x, title.origin.y + title.size.y, r.size.x, 14.0);
                    centered(cx, unavailable(state), badge, 10.0, theme.muted_foreground);
                }
            }
            Element::Tip => {
                let (icon, ink) = if notice(state).is_some() {
                    (Icon::Info, theme.destructive)
                } else {
                    (Icon::HelpCircle, theme.muted_foreground)
                };
                draw_icon(cx.backend, icon, r.origin, 13.0, ink, 1.3);
                wrap(
                    cx,
                    element.label(state, &body),
                    Rect::xywh(r.origin.x + 19.0, r.origin.y, r.size.x - 19.0, r.size.y),
                    ink,
                );
            }
            Element::SourceStatus => {
                let (text, error) = status(state);
                wrap(
                    cx,
                    text,
                    r,
                    if error {
                        theme.destructive
                    } else {
                        theme.muted_foreground
                    },
                );
            }
            Element::SourceCaption | Element::SourceReference => {
                let reference = element == Element::SourceReference;
                let inset = if reference { INSET } else { 0.0 };
                if reference {
                    cx.backend.fill_round_rect(r, RADIUS, theme.muted);
                }
                let text = text_metrics::fit_chrome(
                    cx.backend,
                    element.label(state, &body),
                    r.size.x - 2.0 * inset,
                    11.0,
                );
                label(
                    cx,
                    &text,
                    r.origin.x + inset,
                    jian_widgets::centered_text_baseline_y(r, 11.0),
                    if reference {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    },
                );
            }
            Element::Parameter(..) => loaded::paint(
                cx,
                state,
                theme,
                &body,
                element,
                r,
                text_focused(state, element),
                now,
            ),
            Element::Swatch(_) => continue,
        }
        if focused(state, element) {
            crate::workspace_accessibility::paint_focus(cx.backend, r, RADIUS, theme);
        }
    }
    cx.backend.restore();
    shader_color::draw(cx, state, theme, layout, &body, now);
}
