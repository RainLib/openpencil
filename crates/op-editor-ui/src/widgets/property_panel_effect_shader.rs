//! Selection-owned Shader Effect card. Layout is pure screen geometry. The
//! guarded core row owns the source; the host resolves files, URLs and samples.

use jian_ops_schema::style::{PenEffect, ShaderEffectBody};

use super::shader_geometry::{self as geometry, Body, Element};
use super::*;
use crate::widgets::property_panel_action::ShaderEffectTarget;
use crate::widgets::{canvas_text_wrap, text_input, text_metrics};

const INSET: f32 = 8.0;
const FONT: f32 = 12.0;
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
        }
    }

    pub(super) fn interactive(self) -> bool {
        match self {
            Self::Suggestion(slot) => SAMPLES[usize::from(slot)].id.is_some(),
            Self::Tip | Self::SourceStatus => false,
            _ => true,
        }
    }

    pub(super) fn label(self, state: &EditorState) -> &str {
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
        }
    }

    fn action(self, state: &EditorState) -> Option<A> {
        let target = ShaderEffectTarget::capture(state)?;
        Some(match self {
            Self::Source => A::FocusShaderEffectSource(target),
            Self::ChooseFile => A::ImportShaderEffectFile(target),
            Self::Suggestion(slot) => A::SelectShaderEffectSample {
                target,
                id: SAMPLES[usize::from(slot)].id?,
            },
            Self::Gallery => A::OpenShaderEffectGallery(target),
            _ => return None,
        })
    }
}

fn copy(state: &EditorState, key: &'static str, english: &'static str) -> &'static str {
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

fn authored_label(state: &EditorState) -> &str {
    notice(state)
        .and_then(|n| n.source_draft.as_deref())
        .unwrap_or_else(|| url(state))
}

pub(super) fn source_value(state: &EditorState) -> &str {
    if source_focused(state) {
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

pub(super) fn body(state: &EditorState, layout: Layout) -> Body {
    let offset = state
        .ui
        .inner_shadow_inspector
        .as_ref()
        .map_or(0.0, |owner| owner.shader_picker.scroll);
    Body::new(layout.bounds, content_height(layout.empty_shader), offset)
}

pub(super) fn elements(layout: Layout) -> &'static [Element] {
    if layout.empty_shader {
        &EMPTY_CONTROLS
    } else {
        &LOADED_CONTROLS
    }
}

fn source_focused(state: &EditorState) -> bool {
    matches!(state.ui.property_focus, Some(PropertyFocus::ShaderEffectSource(i)) if model::index(state) == Some(i))
}

pub(super) fn clear_focus(state: &mut EditorState) {
    if let Some(owner) = state.ui.inner_shadow_inspector.as_mut() {
        owner.shader_picker.focus = None;
    }
}

pub(super) fn focused(state: &EditorState, element: Element) -> bool {
    if element == Element::Source {
        return source_focused(state);
    }
    state
        .ui
        .inner_shadow_inspector
        .as_ref()
        .is_some_and(|owner| owner.shader_picker.focus == Some(element.key()))
}

pub(crate) fn focus_source(state: &mut EditorState, target: &ShaderEffectTarget, now: u64) -> bool {
    if !target.is_current(state) {
        return false;
    }
    clear_header_focus(state);
    take_header_focus(state);
    if let Some(owner) = state.ui.inner_shadow_inspector.as_mut() {
        owner.shader_picker.focus = Some(Element::Source.key());
    }
    if !source_focused(state) {
        let value = authored_label(state).to_owned();
        crate::widgets::property_panel_commit::seed_workspace_input(
            state,
            PropertyFocus::ShaderEffectSource(target.effect()),
            value,
            now,
        );
    }
    true
}

fn focus(host: &mut (impl NavigationHost + ?Sized), layout: Layout, element: Element) -> bool {
    let state = host.navigation_state();
    if model::kind(state) != Some(Kind::Shader)
        || !elements(layout).contains(&element)
        || !element.interactive()
    {
        return false;
    }
    let offset = body(state, layout).reveal(element);
    if element == Element::Source {
        if let Some(owner) = state.ui.inner_shadow_inspector.as_mut() {
            owner.shader_picker.scroll = offset;
        }
        if let Some(action) = element.action(state) {
            host.navigation_property_action(action);
        }
    } else {
        clear_header_focus(state);
        take_header_focus(state);
        if let Some(owner) = state.ui.inner_shadow_inspector.as_mut() {
            owner.shader_picker.focus = Some(element.key());
            owner.shader_picker.scroll = offset;
        }
    }
    host.navigation_invalidate();
    true
}

pub(super) fn activate(
    host: &mut (impl NavigationHost + ?Sized),
    layout: Layout,
    element: Element,
    focus_only: bool,
) -> bool {
    if !focus(host, layout, element) {
        return false;
    }
    if !focus_only && element != Element::Source {
        if let Some(action) = element.action(host.navigation_state()) {
            host.navigation_property_action(action);
        }
    }
    true
}

fn hit(state: &EditorState, layout: Layout, point: Point2D) -> Option<Element> {
    let body = body(state, layout);
    elements(layout)
        .iter()
        .copied()
        .find(|&el| el.interactive() && body.at(el, point))
}

fn position_caret(state: &mut EditorState, layout: Layout, point: Point2D, now: u64) {
    let rect = body(state, layout).control(Element::Source);
    if let Some(byte) =
        text_input::single_line_byte_offset_at(&state.ui.property_input, rect, point, FONT, INSET)
    {
        state.ui.property_input.set_caret(byte, now);
        op_editor_core::host_keyboard_transitions::mirror_property_input_legacy(state, false, now);
    }
}

/// Repeated pointer placement in the field must not commit the live draft.
pub(super) fn press_focused(
    state: &mut EditorState,
    layout: Layout,
    point: Point2D,
    now: u64,
) -> bool {
    if !source_focused(state) || hit(state, layout, point) != Some(Element::Source) {
        return false;
    }
    position_caret(state, layout, point, now);
    true
}

pub(super) fn press(
    host: &mut (impl NavigationHost + ?Sized),
    layout: Layout,
    point: Point2D,
    now: u64,
) {
    if let Some(element) = hit(host.navigation_state(), layout, point) {
        if activate(host, layout, element, false) && element == Element::Source {
            position_caret(host.navigation_state(), layout, point, now);
        }
    }
}

pub(super) fn ime_rect(state: &EditorState, layout: Layout) -> Option<Rect> {
    let rect = body(state, layout).visible(Element::Source)?;
    source_focused(state)
        .then(|| Rect::xywh(rect.origin.x + INSET, rect.origin.y, 1.5, rect.size.y))
}

pub(super) fn hover(state: &mut EditorState, layout: Layout, point: Point2D) -> bool {
    let next = hit(state, layout, point).map(Element::key);
    let Some(owner) = state.ui.inner_shadow_inspector.as_mut() else {
        return false;
    };
    std::mem::replace(&mut owner.shader_picker.hover, next) != next
}

pub(super) fn scroll(state: &mut EditorState, layout: Layout, delta: f32) -> bool {
    let body = body(state, layout);
    let next = (body.offset() - delta).clamp(0.0, body.max_scroll());
    let Some(owner) = state.ui.inner_shadow_inspector.as_mut() else {
        return false;
    };
    if next == body.offset() {
        return false;
    }
    owner.shader_picker.scroll = next;
    owner.shader_picker.hover = None;
    true
}

pub(super) fn tab(
    host: &mut (impl NavigationHost + ?Sized),
    layout: Layout,
    backward: bool,
) -> bool {
    let state = host.navigation_state();
    let order: Vec<_> = std::iter::once(None)
        .chain(
            elements(layout)
                .iter()
                .copied()
                .filter(|el| el.interactive())
                .map(Some),
        )
        .collect();
    let current = order.iter().position(|el| {
        el.map_or(type_picker::mode(state) != Picker::Idle, |el| {
            focused(state, el)
        })
    });
    let next = match (current, backward) {
        (Some(i), false) => (i + 1) % order.len(),
        (Some(i), true) => (i + order.len() - 1) % order.len(),
        (None, false) => 0,
        (None, true) => order.len() - 1,
    };
    host.navigation_blur();
    match order[next] {
        Some(element) => focus(host, layout, element),
        None => {
            type_picker::take_header_focus(host.navigation_state(), Picker::Trigger);
            host.navigation_invalidate();
            true
        }
    }
}

pub(super) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    layout: Layout,
    key: &str,
    modified: bool,
) -> Option<bool> {
    let state = host.navigation_state();
    if modified {
        return None;
    }
    let active = elements(layout)
        .iter()
        .copied()
        .find(|&el| el.interactive() && focused(state, el))?;
    match (active, key) {
        (Element::Source, "Escape") => {
            op_editor_core::host_escape_transitions::escape_property_focus(state);
            clear_focus(state);
            host.navigation_invalidate();
            Some(true)
        }
        (Element::Source, "Enter") => {
            if let Some(action) = super::take_shader_effect_source_action(state) {
                host.navigation_property_action(action);
            }
            host.navigation_invalidate();
            Some(true)
        }
        (Element::Source, _) => None,
        (_, "Enter" | " " | "Space") => Some(activate(host, layout, active, false)),
        _ => None,
    }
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

fn centered(cx: &mut PaintCx<'_>, text: &str, r: Rect, size: f32, ink: Color) {
    let text = text_metrics::fit_chrome(cx.backend, text, (r.size.x - 12.0).max(0.0), size);
    let x = text_metrics::centered_text_x(cx.backend, &text, size, r);
    let y = jian_widgets::centered_text_baseline_y(r, size);
    cx.backend.draw_text(
        &TextLayout::single_run(&text, "system-ui", size, ink.to_jian(), Point2D::ZERO),
        Point2D::new(x, y),
    );
}

fn wrap(cx: &mut PaintCx<'_>, text: &str, r: Rect, ink: Color) {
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
    for &element in elements(layout) {
        if body.visible(element).is_none() {
            continue;
        }
        let r = body.control(element);
        match element {
            Element::Source => {
                cx.backend.fill_round_rect(r, RADIUS, theme.muted);
                let active = source_focused(state);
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
                    element.label(state),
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
                    centered(cx, element.label(state), r, 11.0, theme.foreground);
                } else {
                    let title = Rect::xywh(
                        r.origin.x,
                        r.origin.y + r.size.y * 0.5 - 14.0,
                        r.size.x,
                        16.0,
                    );
                    centered(
                        cx,
                        element.label(state),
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
                    element.label(state),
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
        }
        if focused(state, element) {
            crate::workspace_accessibility::paint_focus(cx.backend, r, RADIUS, theme);
        }
    }
    cx.backend.restore();
}
