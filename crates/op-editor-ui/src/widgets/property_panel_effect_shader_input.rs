//! Pointer, text draft, and keyboard ownership for the Shader Effect card.

use op_editor_core::inner_shadow::ShaderTextureMode;
use op_editor_core::pen_glsl::ParameterKind;

use super::shader_card::{authored_label, body, FONT as SOURCE_FONT, INSET as SOURCE_INSET};
use super::shader_geometry::{Element, Part};
use super::shader_loaded;
use super::*;
use crate::widgets::property_panel_action::ShaderEffectTarget;
use crate::widgets::property_panel_dispatch::PropertyActionOutcome;
use crate::widgets::text_input;

/// A parameter commit may advance the revision without changing its
/// reflection. A source commit can change what the same slot would mean.
pub(super) struct BlurScope(ShaderEffectTarget, bool);

impl BlurScope {
    pub(super) fn capture(state: &EditorState) -> Option<Self> {
        let target = ShaderEffectTarget::capture(state)?;
        let parameter_edit = matches!(state.ui.property_focus,
            Some(PropertyFocus::ShaderEffectParameter(effect, _)) if effect == target.effect());
        Some(Self(target, parameter_edit))
    }

    pub(super) fn allows(&self, state: &EditorState) -> bool {
        self.0.is_current(state) || (self.1 && self.0.is_same_row(state))
    }
}

pub(super) fn text_focused(state: &EditorState, element: Element) -> bool {
    match (state.ui.property_focus, element) {
        (Some(PropertyFocus::ShaderEffectSource(i)), Element::Source) => {
            model::index(state) == Some(i)
        }
        (
            Some(PropertyFocus::ShaderEffectParameter(effect, parameter)),
            Element::Parameter(i, Part::Value | Part::ImageReference),
        ) => parameter == i && model::index(state) == Some(effect),
        _ => false,
    }
}

pub(super) fn clear_focus(state: &mut EditorState) {
    if let Some(owner) = state.ui.inner_shadow_inspector.as_mut() {
        owner.shader_picker.focus = None;
    }
}

pub(super) fn focused(state: &EditorState, element: Element) -> bool {
    text_focused(state, element)
        || (element != Element::Source
            && state
                .ui
                .inner_shadow_inspector
                .as_ref()
                .is_some_and(|owner| owner.shader_picker.focus == Some(element.key())))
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
    if !text_focused(state, Element::Source) {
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

fn focus_parameter(
    state: &mut EditorState,
    target: &ShaderEffectTarget,
    i: usize,
    now: u64,
) -> bool {
    if !target.is_current(state) {
        return false;
    }
    let part = match model::shader_texture_mode(state, i) {
        Some(ShaderTextureMode::Image) => Part::ImageReference,
        Some(_) => return false,
        None => Part::Value,
    };
    let element = Element::Parameter(i, part);
    if text_focused(state, element) {
        return true;
    }
    let Some(initial) = model::shader_parameter_draft(state, i) else {
        return false;
    };
    clear_header_focus(state);
    take_header_focus(state);
    if let Some(owner) = state.ui.inner_shadow_inspector.as_mut() {
        owner.shader_picker.focus = Some(element.key());
    }
    crate::widgets::property_panel_commit::seed_workspace_input(
        state,
        PropertyFocus::ShaderEffectParameter(target.effect(), i),
        initial,
        now,
    );
    state.ui.property_input.select_all();
    state.ui.property_draft_select_all = true;
    true
}

pub(crate) fn apply(state: &mut EditorState, action: &A, now: u64) -> PropertyActionOutcome {
    match action {
        A::FocusShaderEffectSource(target) => {
            focus_source(state, target, now);
        }
        A::FocusShaderEffectParameter { target, parameter } => {
            focus_parameter(state, target, *parameter, now);
        }
        A::ImportShaderEffectImage { target, parameter } => {
            super::shader_image::request(state, target, *parameter);
        }
        A::SetShaderEffectTextureMode {
            target,
            parameter,
            mode,
        } if target.is_current(state) => {
            model::set_shader_texture_mode(state, *parameter, *mode);
        }
        _ => {}
    }
    PropertyActionOutcome::Handled
}

fn focus(host: &mut (impl NavigationHost + ?Sized), layout: Layout, element: Element) -> bool {
    let state = host.navigation_state();
    if model::kind(state) != Some(Kind::Shader) {
        return false;
    }
    let view = body(state, layout);
    if !view.elements().contains(&element) || !element.interactive() {
        return false;
    }
    let offset = view.reveal(element);
    if element == Element::Source || shader_loaded::input_rect(&view, element).is_some() {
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
    shader_range::cancel(host);
    if !focus(host, layout, element) {
        return false;
    }
    if focus_only {
        return true;
    }
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    match element {
        Element::Source => {}
        Element::Swatch(row) => shader_color::open(state, row),
        Element::Parameter(i, Part::Value | Part::ImageReference) => {
            let view = body(state, layout);
            if view.parameter(i).kind == ParameterKind::Boolean {
                let toggled = if shader_loaded::checked(state, i) {
                    "false"
                } else {
                    "true"
                };
                if let Some(action) = element.action(state) {
                    host.navigation_property_action(action);
                }
                let state = host.navigation_state();
                if text_focused(state, element) {
                    state.ui.property_input.set_text(toggled);
                    op_editor_core::host_keyboard_transitions::mirror_property_input_legacy(
                        state, false, now,
                    );
                    host.navigation_blur();
                }
            }
        }
        _ => {
            if let Some(action) = element.action(state) {
                host.navigation_property_action(action);
            }
        }
    }
    true
}

pub(super) fn hit(state: &EditorState, layout: Layout, point: Point2D) -> Option<Element> {
    let view = body(state, layout);
    view.elements()
        .iter()
        .copied()
        .find(|&el| el.interactive() && view.at(el, point))
}

pub(crate) fn commit_draft(state: &mut EditorState, focus: PropertyFocus, draft: &str) -> bool {
    match focus {
        PropertyFocus::ShaderEffectColor(effect, field) => {
            model::set_shader_color_field(state, effect, field, draft);
        }
        PropertyFocus::ShaderEffectParameter(effect, row) => {
            if model::index(state) == Some(effect) {
                model::set_shader_parameter(state, row, draft);
            }
        }
        _ => return false,
    }
    true
}

fn input_box(view: &shader_loaded::View, element: Element) -> Option<(Rect, f32, f32)> {
    if element == Element::Source {
        Some((view.control(element), SOURCE_FONT, SOURCE_INSET))
    } else {
        Some((
            shader_loaded::input_rect(view, element)?,
            shader_loaded::FONT,
            shader_loaded::INSET,
        ))
    }
}

fn position_caret(
    state: &mut EditorState,
    layout: Layout,
    element: Element,
    point: Point2D,
    now: u64,
) {
    let view = body(state, layout);
    let Some((rect, font, inset)) = input_box(&view, element) else {
        return;
    };
    if let Some(byte) =
        text_input::single_line_byte_offset_at(&state.ui.property_input, rect, point, font, inset)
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
    let Some(element) = hit(state, layout, point).filter(|&element| text_focused(state, element))
    else {
        return false;
    };
    let view = body(state, layout);
    if shader_range::number_rect(&view, element).is_some()
        && !input_box(&view, element).is_some_and(|(rect, _, _)| rect.contains(point))
    {
        return false;
    }
    position_caret(state, layout, element, point, now);
    true
}

pub(super) fn press(
    host: &mut (impl NavigationHost + ?Sized),
    layout: Layout,
    before_blur: Option<Element>,
    point: Point2D,
    now: u64,
) {
    let state = host.navigation_state();
    if let Some(element) = before_blur.filter(|&el| hit(state, layout, point) == Some(el)) {
        let view = body(state, layout);
        if shader_range::press(state, &view, element, point) {
            return;
        }
        if activate(host, layout, element, false) && element == Element::Source {
            position_caret(host.navigation_state(), layout, element, point, now);
        }
    }
}

pub(super) fn ime_rect(state: &EditorState, layout: Layout) -> Option<Rect> {
    let view = body(state, layout);
    let element = view
        .elements()
        .iter()
        .copied()
        .find(|&element| text_focused(state, element))?;
    let (rect, _, inset) = input_box(&view, element)?;
    view.visible_box(Rect::xywh(
        rect.origin.x + inset,
        rect.origin.y,
        1.5,
        rect.size.y,
    ))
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
    let Some(target) = BlurScope::capture(state) else {
        return false;
    };
    let view = body(state, layout);
    let order: Vec<_> = std::iter::once(None)
        .chain(
            view.elements()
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
    if !target.allows(host.navigation_state()) {
        return true;
    }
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
    let view = body(state, layout);
    let active = view
        .elements()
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
            host.navigation_blur();
            host.navigation_invalidate();
            Some(true)
        }
        (Element::Source, _) => None,
        (Element::Parameter(_, Part::Value | Part::ImageReference), "Escape")
            if text_focused(state, active) =>
        {
            op_editor_core::host_escape_transitions::escape_property_focus(state);
            clear_focus(state);
            host.navigation_invalidate();
            Some(true)
        }
        (Element::Parameter(_, Part::Value | Part::ImageReference), "Enter")
            if text_focused(state, active) =>
        {
            host.navigation_blur();
            clear_focus(host.navigation_state());
            host.navigation_invalidate();
            Some(true)
        }
        (Element::Parameter(_, Part::Value | Part::ImageReference), _)
            if text_focused(state, active) =>
        {
            None
        }
        (_, "Enter" | " " | "Space") => Some(activate(host, layout, active, false)),
        _ => None,
    }
}
