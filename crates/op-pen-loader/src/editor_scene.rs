//! Editor-state scene builders.
//!
//! The full builder remains available for export, MCP, and preview consumers.
//! Interactive hosts use the active-page builder so inactive pages do not pay
//! ref/token expansion, layout, payload, or scene-allocation costs.

use jian_ops_schema::style::ShaderTexture;
use jian_scene::layout_scene::{
    stable_image_source_id, LayoutScene, SceneFillLayer, SceneNode, ScenePage, SceneShader,
};
use op_editor_core::canvas_line_box::CanvasLineBoxes;
use op_editor_core::project_images::ProjectImages;
use op_editor_core::scene_vars::VariableTable;

use crate::editor_state_var_table;
use crate::payload::DocPayload;

#[cfg(test)]
#[path = "editor_scene_variants_tests.rs"]
mod variants_tests;

/// Build a paint-only [`LayoutScene`] from every page in an editor state.
pub fn editor_state_to_layout_scene(state: &op_editor_core::EditorState) -> LayoutScene {
    full_scene(
        state,
        state.editor_ui.workspace.visible,
        normal_presentation(state),
    )
}
pub fn editor_state_to_export_layout_scene(state: &op_editor_core::EditorState) -> LayoutScene {
    full_scene(state, true, state.editor_ui.workspace.visible)
}
/// Normal mode is a reading surface; Preview keeps its authored device viewport.
pub(crate) fn normal_presentation(state: &op_editor_core::EditorState) -> bool {
    state.editor_ui.workspace.visible && !state.editor_ui.preview.mode
}

fn full_scene(state: &op_editor_core::EditorState, paged: bool, full_content: bool) -> LayoutScene {
    let mut prepared = std::borrow::Cow::Borrowed(&state.doc);
    if op_editor_core::ref_resolve::document_has_refs(&prepared) {
        prepared = std::borrow::Cow::Owned(op_editor_core::ref_resolve::resolve_refs_for_canvas(
            &prepared,
        ));
    }
    if op_editor_core::variables_resolve::document_has_tokens(&prepared) {
        prepared = std::borrow::Cow::Owned(
            op_editor_core::variables_resolve::resolve_document_for_scene(
                &prepared,
                &state.ui.variables.active_theme,
            ),
        );
    }
    let root_snapshot = crate::table_default_snapshot::roots(&prepared.children, &state.doc, paged);
    let page_snapshots: Vec<_> = prepared
        .pages
        .as_ref()
        .into_iter()
        .flatten()
        .map(|page| crate::table_default_snapshot::roots(&page.children, &state.doc, paged))
        .collect();
    if root_snapshot.is_some() || page_snapshots.iter().any(Option::is_some) {
        let mut snapshot = prepared.into_owned();
        if let Some(nodes) = root_snapshot {
            snapshot.children = nodes;
        }
        if let Some(pages) = &mut snapshot.pages {
            for (page, nodes) in pages.iter_mut().zip(page_snapshots) {
                if let Some(nodes) = nodes {
                    page.children = nodes;
                }
            }
        }
        prepared = std::borrow::Cow::Owned(snapshot);
    }
    if full_content && !state.editor_ui.preserve_authored_geometry {
        let mut snapshot = prepared.into_owned();
        let original = snapshot.clone();
        prepare_presentation(&mut snapshot.children, &original, None);
        if let Some(pages) = &mut snapshot.pages {
            for page in pages {
                prepare_presentation(&mut page.children, &original, Some(&page.id));
            }
        }
        prepared = std::borrow::Cow::Owned(snapshot);
    }
    let payload: DocPayload = if state.editor_ui.preserve_authored_geometry {
        crate::adapter::pen_document_to_payload_preserving_geometry(&prepared).payload
    } else {
        crate::adapter::pen_document_to_payload(&prepared).payload
    };
    let var_table: VariableTable = editor_state_var_table(state);

    let mut scene = LayoutScene {
        pages: payload
            .pages
            .iter()
            .map(|page| ScenePage {
                id: page.id.clone(),
                name: page.name.clone(),
                children: page
                    .children
                    .iter()
                    .map(|node| crate::layout_scene::node_payload_to_scene(node, &var_table, 1.0))
                    .collect(),
            })
            .collect(),
        active_page_index: state
            .ui
            .active_page_index
            .min(payload.pages.len().saturating_sub(1)),
    };
    apply_project_images(&mut scene, &state.project_images);
    scene
}

/// Build the interactive editor scene for only the active page.
///
/// Page metadata stays in document order and `active_page_index` keeps its
/// canonical index, but inactive [`ScenePage`] entries have no render children.
pub fn editor_state_to_active_page_layout_scene(
    state: &op_editor_core::EditorState,
) -> LayoutScene {
    active_canvas_scene(
        state,
        None,
        &mut CanvasLineBoxes::new(),
        None,
        #[cfg(target_os = "macos")]
        None,
    )
}

pub(crate) fn active_canvas_scene(
    state: &op_editor_core::EditorState,
    canvas_text_measure: Option<&crate::CanvasTextMeasure>,
    canvas_line_boxes: &mut CanvasLineBoxes,
    draft_roots: Option<&[jian_ops_schema::node::PenNode]>,
    #[cfg(target_os = "macos")] layout_measure: Option<&NativeLayoutMeasure>,
) -> LayoutScene {
    active_scene(
        state,
        state.editor_ui.workspace.visible,
        normal_presentation(state),
        canvas_text_measure.map(|measure| (measure, canvas_line_boxes)),
        draft_roots,
        #[cfg(target_os = "macos")]
        layout_measure,
    )
}
pub fn editor_state_to_active_page_export_layout_scene(
    state: &op_editor_core::EditorState,
) -> LayoutScene {
    active_export_scene(state, state.editor_ui.workspace.visible)
}

/// Build a static, full-content presentation of vertical screens and scroll areas.
///
/// Only an ephemeral export snapshot grows. The editable document, ordinary
/// professional canvas, and Preview retain their authored viewport and fixed chrome.
pub fn editor_state_to_active_page_full_content_export_layout_scene(
    state: &op_editor_core::EditorState,
) -> LayoutScene {
    active_export_scene(state, true)
}

fn active_export_scene(state: &op_editor_core::EditorState, full_content: bool) -> LayoutScene {
    let scene = active_scene(
        state,
        true,
        full_content,
        None,
        None,
        #[cfg(target_os = "macos")]
        None,
    );
    if state.selection_count() == 1
        && state.selection.anchor.is_real()
        && scene
            .active_page()
            .is_some_and(|page| page.find(state.selection.anchor.as_str()).is_none())
    {
        // A specifically selected record remains exportable outside page one.
        active_scene(
            state,
            false,
            full_content,
            None,
            None,
            #[cfg(target_os = "macos")]
            None,
        )
    } else {
        scene
    }
}

#[cfg(target_os = "macos")]
type NativeLayoutMeasure = std::rc::Rc<dyn jian_core::layout::measure::MeasureBackend>;

fn active_scene(
    state: &op_editor_core::EditorState,
    paged: bool,
    full_content: bool,
    canvas_text_measure: Option<(&crate::CanvasTextMeasure, &mut CanvasLineBoxes)>,
    draft_roots: Option<&[jian_ops_schema::node::PenNode]>,
    #[cfg(target_os = "macos")] layout_measure: Option<&NativeLayoutMeasure>,
) -> LayoutScene {
    let (mut pages, active_page_index, roots): (
        Vec<ScenePage>,
        usize,
        &[jian_ops_schema::node::PenNode],
    ) = if let Some(doc_pages) = state.doc.pages.as_ref() {
        if doc_pages.is_empty() {
            return LayoutScene::default();
        }
        let active_page_index = state
            .ui
            .active_page_index
            .min(doc_pages.len().saturating_sub(1));
        let pages = doc_pages
            .iter()
            .map(|page| ScenePage {
                id: page.id.clone(),
                name: page.name.clone(),
                children: Vec::new(),
            })
            .collect();
        (
            pages,
            active_page_index,
            &doc_pages[active_page_index].children,
        )
    } else {
        let (id, name) = if state.doc.children.is_empty() {
            ("n1".to_string(), "Page 1".to_string())
        } else {
            (
                "page-1".to_string(),
                state.doc.name.as_deref().unwrap_or("Page 1").to_string(),
            )
        };
        (
            vec![ScenePage {
                id,
                name,
                children: Vec::new(),
            }],
            0,
            state.doc.children.as_slice(),
        )
    };

    let roots = draft_roots.unwrap_or(roots);
    let mut prepared = std::borrow::Cow::Borrowed(roots);
    if op_editor_core::ref_resolve::roots_have_refs(prepared.as_ref()) {
        prepared = std::borrow::Cow::Owned(if state.document_revision() == 0 {
            // A freshly loaded/imported state's registry was built from this
            // exact document. Reusing it avoids indexing every inactive page
            // on each switch. Once any canonical edit has happened the
            // registry may be a stale prototype snapshot, so preserve the old
            // live-document semantics by taking the full lookup path instead.
            op_editor_core::ref_resolve::resolve_refs_for_canvas_roots_with_components(
                prepared.as_ref(),
                &state.components,
                &state.doc,
            )
        } else {
            op_editor_core::ref_resolve::resolve_refs_for_canvas_roots(
                prepared.as_ref(),
                &state.doc,
            )
        });
    }
    if op_editor_core::variables_resolve::roots_have_tokens(prepared.as_ref()) {
        let mut owned = prepared.into_owned();
        op_editor_core::variables_resolve::resolve_roots_for_scene(
            &mut owned,
            &state.doc,
            &state.ui.variables.active_theme,
        );
        prepared = std::borrow::Cow::Owned(owned);
    }

    if let Some(nodes) = crate::table_default_snapshot::roots(prepared.as_ref(), &state.doc, paged)
    {
        prepared = std::borrow::Cow::Owned(nodes);
    }
    if full_content && !state.editor_ui.preserve_authored_geometry {
        let mut nodes = prepared.into_owned();
        let page_id = state
            .doc
            .pages
            .as_ref()
            .map(|_| pages[active_page_index].id.as_str());
        prepare_presentation(&mut nodes, &state.doc, page_id);
        prepared = std::borrow::Cow::Owned(nodes);
    }
    let active_meta = &pages[active_page_index];
    // Measure the authored nodes, not Ref projections or resolved bindings.
    let measurements = canvas_text_measure.map(|(measure, line_boxes)| {
        let measurements = crate::canvas_text_metrics::collect(roots, measure);
        line_boxes.extend(measurements.iter().filter_map(|(id, m)| {
            m.line_box
                .clone()
                .map(|line_box| ((*id).to_owned(), line_box))
        }));
        measurements
    });
    let measurements = measurements.as_ref().filter(|sizes| !sizes.is_empty());
    #[cfg(target_os = "macos")]
    let payload = match layout_measure {
        Some(measure) if !state.editor_ui.preserve_authored_geometry => {
            Some(crate::adapter::build_page_with_canvas_text(
                &active_meta.id,
                &active_meta.name,
                prepared.as_ref(),
                measure.clone(),
                measurements,
            ))
        }
        _ => None,
    };
    #[cfg(not(target_os = "macos"))]
    let payload: Option<crate::payload::PagePayload> = None;
    let payload = payload.unwrap_or_else(|| match measurements {
        Some(measurements) => crate::adapter::build_page_with_canvas_text(
            &active_meta.id,
            &active_meta.name,
            prepared.as_ref(),
            crate::adapter::layout_measure_backend(),
            Some(measurements),
        ),
        None => crate::adapter::pen_roots_to_page_payload(
            &active_meta.id,
            &active_meta.name,
            prepared.as_ref(),
            active_page_index,
            state.editor_ui.preserve_authored_geometry,
        ),
    });
    let var_table = editor_state_var_table(state);
    pages[active_page_index].children = payload
        .children
        .iter()
        .map(|node| crate::layout_scene::node_payload_to_scene(node, &var_table, 1.0))
        .collect();

    let mut scene = LayoutScene {
        pages,
        active_page_index,
    };
    apply_project_images(&mut scene, &state.project_images);
    scene
}

/// Bind only paint-ready sources, after Ref descendants have been projected.
/// Keep the authored URL in the document, and use the content id of the
/// bound bytes so two documents with the same path never share a stale raster.
fn apply_project_images(scene: &mut LayoutScene, images: &ProjectImages) {
    if images.is_empty() {
        return;
    }
    let mut pending: Vec<&mut SceneNode> = scene
        .pages
        .iter_mut()
        .flat_map(|page| &mut page.children)
        .collect();
    while let Some(node) = pending.pop() {
        if let Some(image) = node
            .image_src
            .as_deref()
            .and_then(|source| images.get(source))
        {
            node.image_src_id = stable_image_source_id(image.as_str());
            node.image_src = Some(image.as_arc());
        }
        for fill in &mut node.fill_layers {
            match fill {
                SceneFillLayer::Image { src, src_id, .. } => {
                    if let Some(image) = images.get(src) {
                        *src_id = stable_image_source_id(image.as_str());
                        *src = image.as_arc();
                    }
                }
                SceneFillLayer::Shader { shader, .. } => bind_shader_images(shader, images),
                _ => {}
            }
        }
        if let Some(shader) = node.shader.as_mut() {
            bind_shader_images(shader, images);
        }
        for stage in &mut node.effect_stack {
            if let Some(shader) = stage.shader_mut() {
                bind_shader_images(shader, images);
            }
        }
        pending.extend(&mut node.children);
    }
}

fn bind_shader_images(shader: &mut SceneShader, images: &ProjectImages) {
    for texture in &mut shader.textures {
        let ShaderTexture::Image { url } = &mut texture.input else {
            continue;
        };
        if let Some(image) = images.get(url.as_str()) {
            texture.image_id = stable_image_source_id(image.as_str());
            *url = image.clone();
        }
    }
}

fn prepare_presentation(
    roots: &mut Vec<jian_ops_schema::node::PenNode>,
    doc: &jian_ops_schema::PenDocument,
    page_id: Option<&str>,
) {
    crate::initial_text_snapshot::apply(roots, doc, page_id);
    if let Some(nodes) = crate::full_content_snapshot::roots(roots) {
        *roots = nodes;
    }
}
