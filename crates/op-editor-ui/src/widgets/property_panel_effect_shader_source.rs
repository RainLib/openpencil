//! Stamped intents shared by both platform source brokers.

use super::{model, shader_card, EditorState, PropertyFocus, A};
use crate::widgets::property_panel_action::ShaderEffectTarget;

/// Read the intent before generic property commit clears the focused draft.
/// A stale draft is consumed without redirecting it to another row.
pub fn take_shader_effect_source_action(state: &mut EditorState) -> Option<A> {
    let Some(PropertyFocus::ShaderEffectSource(index)) = state.ui.property_focus else {
        return None;
    };
    let target = ShaderEffectTarget::capture(state).filter(|target| target.effect() == index);
    let source = state.ui.property_input.text().trim().to_owned();
    let unchanged =
        source == shader_card::url(state) && (source.is_empty() || shader_card::has_body(state));
    op_editor_core::host_escape_transitions::escape_property_focus(state);
    shader_card::clear_focus(state);
    if unchanged {
        return None;
    }
    Some(A::SetShaderEffectSource {
        target: target?,
        source,
    })
}

pub(crate) fn commit_shader_effect_source(state: &mut EditorState) {
    if let Some(A::SetShaderEffectSource { target, source }) =
        take_shader_effect_source_action(state)
    {
        if target.is_current(state) {
            model::request_shader_source(state, model::ShaderSourceKind::Reference(source));
        }
    }
}

/// Shared Goodies navigation for the host's targeted gallery mode. `scope`
/// must bind the request in the gallery, not in the currently selected row.
/// Never fall back to the normal fill/append gallery if it can't be bound.
pub fn show_targeted_shader_gallery(
    state: &mut EditorState,
    target: &ShaderEffectTarget,
    now: u64,
    scope: impl FnOnce(
        &mut op_editor_core::editor_ui_state::SceneTemplateCenterState,
        &ShaderEffectTarget,
    ) -> bool,
) -> bool {
    use op_editor_core::editor_ui_state::{AssetCenterFocus, AssetCenterTab};
    if !target.is_current(state) {
        return false;
    }
    state.editor_ui.open_goodies(now);
    let gallery = &mut state.editor_ui.scene_template_center;
    if !scope(gallery, target) {
        state.editor_ui.close_scene_template_center();
        return false;
    }
    gallery.select_tab(AssetCenterTab::Shaders);
    gallery.chrome_focus = AssetCenterFocus::Tab(AssetCenterTab::Shaders);
    op_editor_core::pen_shader_catalog::request();
    true
}

/// Resolve the shared stamped intents to a core request. The hosts only
/// choose how the bytes arrive, not which row or history entry they change.
pub fn apply_shader_source_action(state: &mut EditorState, action: &A, now: u64) -> Option<bool> {
    use model::{request_shader_source, ShaderGalleryScope, ShaderSample, ShaderSourceKind};
    let (target, kind) = match action {
        A::SetShaderEffectSource { target, source } => {
            (target, Some(ShaderSourceKind::Reference(source.clone())))
        }
        A::ImportShaderEffectFile(target) => (target, Some(ShaderSourceKind::File)),
        A::SelectShaderEffectSample { target, id } => (
            target,
            Some(ShaderSourceKind::Sample(match ShaderSample::from_id(id) {
                Some(sample) => sample,
                None => return Some(false),
            })),
        ),
        A::OpenShaderEffectGallery(target) => (target, None),
        _ => return None,
    };
    if !target.is_current(state) {
        return Some(false);
    }
    if let Some(kind) = kind {
        return Some(request_shader_source(state, kind));
    }
    let scope = ShaderGalleryScope::capture(state);
    Some(show_targeted_shader_gallery(
        state,
        target,
        now,
        |center, _| {
            center.shader_effect_scope = scope;
            center.shader_effect_scope.is_some()
        },
    ))
}
