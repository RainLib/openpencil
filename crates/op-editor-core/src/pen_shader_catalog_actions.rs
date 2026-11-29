//! Action contracts for the reviewed Pen Shader catalogue. IO brokers receive
//! only a stamped intent and its static GET plan. The document is written
//! once, after both the fragment adapter and the host compiler accept it.

use std::sync::Arc;

use jian_ops_schema::{
    node::PenNode,
    style::{PenEffect, PenShaderSource, ShaderEffectBody},
};
use serde_json::json;

use crate::editor_toast::EditorToastLevel;
use crate::inner_shadow::{self, ShaderGalleryScope};
use crate::pen_shader_catalog::{self as catalog, Tile};
use crate::{
    fills, pen_glsl, walkers, AssetCenterTab, CollabDocumentMutation, CollabEditSource,
    CollabGateAction, CollabUnsupportedFeature, EditorState, NodeId, PenNodeExt, Point2D,
    SelectionState,
};

#[path = "pen_shader_catalog_clipboard.rs"]
mod clipboard;
#[path = "pen_shader_catalog_example.rs"]
mod example;
pub use clipboard::{
    copy_html, finish_copy, paste_property, take_copy_request, CopyRequest, MIME as COPY_MIME,
};

pub const MAX_EXAMPLE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogAction {
    UseExample,
    AddFill,
    ApplyEffect,
    CopyFill,
}

#[derive(Debug, Clone)]
enum Edit {
    Example(Point2D),
    Frame { center: Point2D, effect: bool },
    Fill(Vec<NodeId>),
    Effect(Vec<NodeId>),
    Replace,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Draft {
    pending: Option<SourceRequest>,
    ticket: Option<Arc<()>>,
    clipboard: clipboard::Draft,
}

#[derive(Debug, Clone)]
struct Target {
    generation: u64,
    revision: u64,
    revision_counter: u64,
    page: usize,
    selection: SelectionState,
}

impl Target {
    fn capture(state: &EditorState) -> Self {
        Self {
            generation: state.document_generation(),
            revision: state.document_revision(),
            revision_counter: state.revision_counter,
            page: state.ui.active_page_index,
            selection: state.selection.clone(),
        }
    }

    fn is_current(&self, state: &EditorState) -> bool {
        self.generation == state.document_generation()
            && self.revision == state.document_revision()
            && self.revision_counter == state.revision_counter
            && self.page == state.ui.active_page_index
            && self.selection == state.selection
    }
}

#[derive(Debug, Clone)]
pub struct SourceRequest {
    ticket: Arc<()>,
    target: Target,
    index: usize,
    edit: Edit,
    gallery: bool,
    active_shader: Option<ShaderGalleryScope>,
}

pub struct SourcePlan {
    pub glsl_url: String,
    pub example_url: Option<String>,
}

pub struct Assets {
    pub glsl: String,
    pub example: Option<String>,
}

/// Start an intent from a live Shader tab. A tile-body click is UseExample:
/// selection converts it to AddFill, including inside the dedicated gallery.
/// The optional viewport is the usable viewport's **document-space centre**,
/// resolved by the UI before it opens the selection-dependent Inspector.
/// True means accepted for host IO, not that it already authored or copied.
pub fn activate(
    state: &mut EditorState,
    flat_index: usize,
    action: CatalogAction,
    viewport: Option<Point2D>,
) -> bool {
    if !gallery_open(state) || catalog::tile(flat_index).is_none() {
        return false;
    }
    if action == CatalogAction::CopyFill {
        return clipboard::queue(state, flat_index);
    }
    let Some((edit, active_shader)) = action_edit(state, action, viewport) else {
        return false;
    };
    queue_source(state, flat_index, edit, true, active_shader)
}

/// Shared availability for pointer, keyboard and the semantic tree. Document
/// ownership, validation and dispatch still run again on activation.
pub fn can_activate(state: &EditorState, flat_index: usize, action: CatalogAction) -> bool {
    gallery_open(state)
        && catalog::tile(flat_index).is_some()
        && (action == CatalogAction::CopyFill
            || action_edit(state, action, Some(Point2D::ZERO))
                .is_some_and(|(edit, _)| allowed(state, &edit)))
}

fn action_edit(
    state: &EditorState,
    action: CatalogAction,
    viewport: Option<Point2D>,
) -> Option<(Edit, Option<ShaderGalleryScope>)> {
    let active_shader = ShaderGalleryScope::capture(state);
    if state
        .editor_ui
        .scene_template_center
        .shader_effect_scope
        .as_ref()
        .is_some_and(|scope| active_shader.as_ref() != Some(scope))
        || (active_shader.is_some() && !inner_shadow::catalog_row_idle(state))
    {
        return None;
    }
    let edit = if state.selection.is_empty() && !state.selection.anchor.is_real() {
        let center = viewport.filter(|center| center.is_finite())?;
        match action {
            CatalogAction::UseExample => Edit::Example(center),
            CatalogAction::AddFill => Edit::Frame {
                center,
                effect: false,
            },
            CatalogAction::ApplyEffect => Edit::Frame {
                center,
                effect: true,
            },
            CatalogAction::CopyFill => return None,
        }
    } else if active_shader.is_some() && action == CatalogAction::ApplyEffect {
        Edit::Replace
    } else {
        let effect = action == CatalogAction::ApplyEffect;
        let ids = selected_targets(state, effect)?;
        if effect {
            Edit::Effect(ids)
        } else {
            Edit::Fill(ids)
        }
    };
    Some((edit, active_shader))
}

fn gallery_open(state: &EditorState) -> bool {
    let center = &state.editor_ui.scene_template_center;
    center.open && center.tab == AssetCenterTab::Shaders
}

fn queue_source(
    state: &mut EditorState,
    index: usize,
    edit: Edit,
    gallery: bool,
    active_shader: Option<ShaderGalleryScope>,
) -> bool {
    if !allowed(state, &edit) {
        return false;
    }
    let ticket = Arc::new(());
    let request = SourceRequest {
        ticket: ticket.clone(),
        target: Target::capture(state),
        index,
        edit,
        gallery,
        active_shader,
    };
    state.ui.shader_catalog.ticket = Some(ticket.clone());
    state.ui.shader_catalog.pending = Some(request);
    if gallery {
        state.editor_ui.scene_template_center.shader_catalog_ticket = Some(ticket);
    }
    true
}

fn allowed(state: &EditorState, edit: &Edit) -> bool {
    use CollabUnsupportedFeature as F;
    let feature = match edit {
        Edit::Example(_) | Edit::Frame { .. } => F::ExternalAssets,
        Edit::Fill(_) => F::UnsupportedNodeProperty,
        Edit::Effect(_) | Edit::Replace => F::Effects,
    };
    !state.editor_ui.preview.mode
        && state
            .editor_ui
            .collab
            .gate(
                CollabGateAction::Document(CollabDocumentMutation::Unsupported(feature)),
                CollabEditSource::User,
            )
            .is_ok()
}

fn selected_targets(state: &EditorState, effect: bool) -> Option<Vec<NodeId>> {
    let ids = &state.selection.set;
    if ids.last() != Some(&state.selection.anchor) {
        return None;
    }
    let mut targets = Vec::with_capacity(ids.len());
    for id in ids {
        let node = unlocked_target(state.active_children(), id)?;
        let supported = if effect {
            fills::node_supports_effects(node)
        } else {
            match node {
                PenNode::Group(_) => continue,
                PenNode::Frame(_)
                | PenNode::Rectangle(_)
                | PenNode::Ellipse(_)
                | PenNode::Polygon(_)
                | PenNode::Path(_)
                | PenNode::Text(_) => true,
                _ => false,
            }
        };
        if !supported {
            return None;
        }
        if !targets.contains(id) {
            targets.push(id.clone());
        }
    }
    (!targets.is_empty()).then_some(targets)
}

fn unlocked_target<'a>(nodes: &'a [PenNode], id: &NodeId) -> Option<&'a PenNode> {
    nodes.iter().find_map(|node| {
        let base = node.base();
        if base.locked == Some(true) {
            return None;
        }
        if node.id_str() == id.as_str() {
            return Some(node);
        }
        if base.visible == Some(false) {
            return None;
        }
        unlocked_target(node.children()?, id)
    })
}

impl SourceRequest {
    pub fn is_current(&self, state: &EditorState) -> bool {
        self.target.is_current(state)
            && state
                .ui
                .shader_catalog
                .ticket
                .as_ref()
                .is_some_and(|ticket| Arc::ptr_eq(ticket, &self.ticket))
            && (!self.gallery
                || (gallery_open(state)
                    && state
                        .editor_ui
                        .scene_template_center
                        .shader_catalog_ticket
                        .as_ref()
                        .is_some_and(|ticket| Arc::ptr_eq(ticket, &self.ticket))))
            && self.active_shader == ShaderGalleryScope::capture(state)
            && (self.active_shader.is_none() || inner_shadow::catalog_row_idle(state))
            && allowed(state, &self.edit)
    }

    /// The transport cannot substitute a user URL or resolve asset names
    /// from the contents of a downloaded document.
    pub fn plan(&self) -> Result<SourcePlan, String> {
        let (_, tile) = catalog::tile(self.index).ok_or("Unknown catalogue tile.")?;
        if tile.has_bitmaps {
            return Err(
                "This catalogue program needs companion bitmaps. No layers were changed.".into(),
            );
        }
        Ok(SourcePlan {
            glsl_url: tile.source_url(),
            example_url: matches!(self.edit, Edit::Example(_)).then(|| tile.example_url()),
        })
    }
}

pub fn take_source_request(state: &mut EditorState) -> Option<SourceRequest> {
    let request = state.ui.shader_catalog.pending.take()?;
    request.is_current(state).then_some(request)
}

/// Revalidate all ownership after IO. The regular Pen document loader
/// supplies `load_example`, and Skia or CanvasKit supplies `validate`.
/// None of those callbacks can touch the live document.
pub fn finish_source(
    state: &mut EditorState,
    request: SourceRequest,
    result: Result<Assets, String>,
    now_ms: u64,
    validate: impl FnOnce(&str) -> Result<(), String>,
    load_example: impl FnOnce(&str) -> Result<PenNode, String>,
) -> bool {
    if !request.is_current(state) {
        return false;
    }
    state.ui.shader_catalog.ticket = None;
    let Some((family, tile)) = catalog::tile(request.index) else {
        return false;
    };
    let name = format!("{} — {}", family.family, tile.variant);
    let prepared = result.and_then(|assets| {
        request.plan()?;
        let program = pen_glsl::compile(&assets.glsl).map_err(|err| err.to_string())?;
        if matches!(request.edit, Edit::Example(_)) {
            // The example's sparse inputs are checked separately while
            // preparing the tree. Do not send a compiler-only program to
            // the host as a renderable catalogue item in the meantime.
            program.validate_runtime_inputs(std::iter::empty::<&str>())?;
        } else {
            let effect = matches!(
                request.edit,
                Edit::Effect(_) | Edit::Replace | Edit::Frame { effect: true, .. }
            );
            pen_glsl::catalog_fill::validate_inputs(&program, &tile.uniforms, effect)?;
        }
        validate(&program.sksl)?;
        if matches!(request.edit, Edit::Example(_)) != assets.example.is_some() {
            return Err("The catalogue returned the wrong asset type.".into());
        }
        author(state, &request, tile, &name, assets, &program, load_example)
    });
    match prepared {
        Ok(changed_layers) => {
            if request.gallery {
                state.editor_ui.close_scene_template_center();
            }
            if let Some(count) = changed_layers {
                state.editor_ui.show_toast(
                    if count == 1 {
                        "shaderCatalog.appliedOne"
                    } else {
                        "shaderCatalog.appliedMany"
                    },
                    vec![("name".into(), name), ("count".into(), count.to_string())],
                    EditorToastLevel::Info,
                    now_ms,
                );
            }
        }
        Err(message) => warn(state, message, now_ms),
    }
    true
}

fn author(
    state: &mut EditorState,
    request: &SourceRequest,
    tile: &Tile,
    name: &str,
    assets: Assets,
    program: &pen_glsl::Program,
    load_example: impl FnOnce(&str) -> Result<PenNode, String>,
) -> Result<Option<usize>, String> {
    let source = PenShaderSource {
        url: tile.document_reference(),
        glsl: Some(assets.glsl),
    };
    let fill = || pen_glsl::catalog_fill::make(&source, program, tile.uniforms.clone());
    let effect = || ShaderEffectBody {
        visible: None,
        preset: None,
        sksl: None,
        uniforms: Some(tile.uniforms.clone()),
        pen_shader: Some(source.clone()),
    };
    match &request.edit {
        Edit::Example(center) => {
            let example =
                example::prepare(assets.example.as_deref().unwrap(), tile, &source, program)?;
            let mut node = load_example(&example)?;
            example::materialize_effects(&mut node, &source);
            insert(state, node, name, *center, tile.size)?;
        }
        Edit::Frame {
            center,
            effect: is_effect,
        } => {
            let mut data = json!({
                "type": "frame", "id": "catalog-frame", "layout": "none",
                "width": tile.size[0], "height": tile.size[1],
            });
            if *is_effect {
                data["fill"] = json!([{ "type": "solid", "color": "#ffffff" }]);
                data["effects"] = json!([PenEffect::Shader(effect())]);
            } else {
                data["fill"] = json!([fill()]);
            }
            let node = serde_json::from_value(data).map_err(|err| err.to_string())?;
            insert(state, node, name, *center, tile.size)?;
        }
        Edit::Replace => {
            if !inner_shadow::replace_catalog_shader(state, effect()) {
                return Err("The Shader row is no longer available.".into());
            }
            return Ok(Some(1));
        }
        Edit::Fill(ids) | Edit::Effect(ids) => {
            let adding_effect = matches!(request.edit, Edit::Effect(_));
            // Preflight the complete list again before taking the snapshot.
            if selected_targets(state, adding_effect).as_deref() != Some(ids.as_slice()) {
                return Err("The selected layers can no longer take this Shader.".into());
            }
            let before = state.snapshot_for_history();
            let previous = state.document_revision();
            let new_fill = (!adding_effect).then(fill);
            let new_effect = adding_effect.then(|| PenEffect::Shader(effect()));
            for id in ids {
                let node = walkers::find_node_mut(state.active_children_mut(), id)
                    .expect("preflight found all targets");
                if let Some(effect) = &new_effect {
                    fills::node_effects_mut(node)
                        .expect("preflight checked effects")
                        .push(effect.clone());
                } else {
                    fills::node_fills_mut(node)
                        .expect("preflight checked fills")
                        .push(new_fill.as_ref().unwrap().clone());
                }
            }
            state.history_push_past(before);
            // Appending a fill did not change the live Shader Effect row.
            if request.active_shader.is_some() {
                inner_shadow::accept_write(state, previous);
            }
            return Ok(Some(ids.len()));
        }
    }
    Ok(None)
}

fn insert(
    state: &mut EditorState,
    mut node: PenNode,
    name: &str,
    center: Point2D,
    size: [u32; 2],
) -> Result<(), String> {
    let base = node.base_mut();
    base.name = Some(name.into());
    base.x = Some(f64::from(center.x) - f64::from(size[0]) * 0.5);
    base.y = Some(f64::from(center.y) - f64::from(size[1]) * 0.5);

    let before = state.snapshot_for_history();
    let ids = state
        .insert_subtree_preserving_roots(vec![node], &NodeId::NONE)
        .ok_or("Could not insert the Shader frame.")?;
    state.set_single_selection(NodeId::new(ids[0].as_str()));
    state.history_push_past(before);
    Ok(())
}

fn warn(state: &mut EditorState, message: String, now_ms: u64) {
    let reason = message
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("Shader catalogue action failed.")
        .chars()
        .take(240)
        .collect();
    state.editor_ui.show_toast(
        "shaderCatalog.failed",
        vec![("reason".into(), reason)],
        EditorToastLevel::Warn,
        now_ms,
    );
}

#[cfg(test)]
#[path = "pen_shader_catalog_actions_tests.rs"]
mod tests;
