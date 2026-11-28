//! File/Inspector SVG only. Keep clipboard and code generation on their existing path.

use super::{
    active_page_svg, layer_blur::LayerBlur, node_svg, CanvasStrokeGeometry, LayerBlurs,
    SelectionClip, SvgExportError,
};
use crate::layout_scene::{
    stable_image_source_id, LayoutScene, NodeKind, SceneFillLayer, SceneFillType, SceneGradient,
    SceneImageFit, SceneNode,
};
use crate::{ImageBlendMode, Point2D, Rect};
use base64::{engine::general_purpose::STANDARD, Engine as _};

const PNG_PREFIX: &str = "data:image/png;base64,";
const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const MAX_PATCH_EDGE: u32 = 4096;
const MAX_SOURCE_EDGE: u32 = 8192;
const MAX_SOURCE_PIXELS: u64 = 8 * 1024 * 1024;
const MAX_TOTAL_PIXELS: u64 = 8 * 1024 * 1024;
const MAX_SOURCE_BASE64_BYTES: usize = 12 * 1024 * 1024;

/// One isolated paint on a transparent 1x raster surface. No surrounding
/// artwork, editor overlays, or file access is needed by either renderer.
pub struct SvgBitmap<'a> {
    pub node: &'a SceneNode,
    pub bounds: Rect,
    pub size: (u32, u32),
    pub source_id: u64,
    pub png: &'a [u8],
}

struct FilePlan {
    remaining_pixels: u64,
    filters: LayerBlurs,
}

/// Write vector SVG with admitted layer filters and self-contained PNG patches
/// in paint order. Requiring a paintable PNG at this seam prevents exporting
/// an unresolved URI, a thumbnail, or the painter's placeholder as the image.
pub fn serialize_file_svg(
    scene: LayoutScene,
    selected: Option<&str>,
    rasterize: impl FnMut(SvgBitmap<'_>) -> Result<Vec<u8>, SvgExportError>,
) -> Result<String, SvgExportError> {
    serialize_file(scene, selected, None, rasterize)
}

/// Editor File/Inspector export. Only the whole page receives the authored
/// join projection; selected SVGs keep their existing crop and writer.
pub fn serialize_editor_file_svg(
    state: &op_editor_core::EditorState,
    scene: LayoutScene,
    rasterize: impl FnMut(SvgBitmap<'_>) -> Result<Vec<u8>, SvgExportError>,
) -> Result<String, SvgExportError> {
    let selected = (state.selection_count() == 1 && state.selection.anchor.is_real())
        .then(|| state.selection.anchor.as_str());
    let stroke_geometry = if selected.is_none() {
        scene.active_page().map(|page| {
            CanvasStrokeGeometry::for_whole_page_output(
                &state.doc,
                state.ui.active_page_index,
                page,
            )
        })
    } else {
        None
    };
    serialize_file(scene, selected, stroke_geometry.as_ref(), rasterize)
}

fn serialize_file(
    mut scene: LayoutScene,
    selected: Option<&str>,
    stroke_geometry: Option<&CanvasStrokeGeometry>,
    mut rasterize: impl FnMut(SvgBitmap<'_>) -> Result<Vec<u8>, SvgExportError>,
) -> Result<String, SvgExportError> {
    let page = scene
        .pages
        .get_mut(scene.active_page_index)
        .ok_or(SvgExportError::NoActivePage)?;
    let mut plan = FilePlan {
        remaining_pixels: MAX_TOTAL_PIXELS,
        filters: LayerBlurs::new(),
    };
    if let Some(id) = selected {
        let path = selection_path(&page.children, id)
            .ok_or_else(|| SvgExportError::NodeNotFound(id.to_string()))?;
        let direct_frame =
            matches!(path.as_slice(), [root, _] if isolation_frame(&page.children[*root]));
        let mut clip = SelectionClip::Contextual;
        let mut nodes = &mut page.children[..];
        for (depth, &index) in path.iter().enumerate() {
            // Paint order is back-to-front. The nearest mask behind this
            // branch owns the run, unless that mask is itself hidden.
            if let Some(mask) = nodes[index + 1..].iter().find(|node| is_mask(node)) {
                if !mask.hidden {
                    return Err(mask_error(mask));
                }
            }
            let node = &mut nodes[index];
            if depth + 1 == path.len() {
                prepare_node(node, &mut plan, &mut rasterize)?;
                if direct_frame && isolated_vector_leaf(node, plan.filters.contains_key(id)) {
                    clip = SelectionClip::IsolatedLeaf;
                }
                break;
            }
            if validate_operations(node)?.is_some() {
                return Err(unsupported(node, "an ancestor Layer Blur"));
            }
            if node.composite_opacity != 1.0 {
                return Err(unsupported(node, "ancestor isolation opacity"));
            }
            nodes = visible_children_mut(node);
        }
        node_svg(&scene, id, &plan.filters, clip)
    } else {
        prepare_nodes(&mut page.children, &mut plan, &mut rasterize)?;
        active_page_svg(&scene, &plan.filters, stroke_geometry)
    }
}

fn isolation_frame(node: &SceneNode) -> bool {
    matches!(node.kind, NodeKind::Frame)
        && node.clip_content
        && node.widget.is_none()
        && node.corner_radius == 0.0
        && node.corner_radii.is_none_or(|radii| radii == [0.0; 4])
        && node.rotation.is_finite()
        && !node.flip_x
        && !node.flip_y
}

fn isolated_vector_leaf(node: &SceneNode, blur: bool) -> bool {
    if !node.children.is_empty() || node.widget.is_some() || node.flip_x || node.flip_y {
        return false;
    }
    // Pen's observed slice: an unstroked solid rectangle or a whole ellipse
    // with an admitted Layer Blur. After preparation, a PNG is an image,
    // not a rectangle candidate, and unsupported effects have failed.
    match node.kind {
        NodeKind::Ellipse => blur,
        NodeKind::Rect => {
            !blur
                && node.fill.is_some()
                && node.gradient.is_none()
                && node.stroke.is_none()
                && node.image_src.is_none()
                && node.fill_type == SceneFillType::Solid
                && matches!(
                    node.fill_layers.as_slice(),
                    [] | [SceneFillLayer::Solid { .. }]
                )
                && node
                    .corner_radii
                    .is_none_or(|radii| radii.iter().all(|&radius| radius == radii[0]))
        }
        _ => false,
    }
}

fn selection_path(nodes: &[SceneNode], id: &str) -> Option<Vec<usize>> {
    for (index, node) in nodes.iter().enumerate().filter(|(_, node)| !node.hidden) {
        if node.id == id {
            return Some(vec![index]);
        }
        if let Some(mut path) = selection_path(node.visible_children(), id) {
            path.insert(0, index);
            return Some(path);
        }
    }
    None
}

fn visible_children_mut(node: &mut SceneNode) -> &mut [SceneNode] {
    match active_tab(node) {
        Some(index) => node
            .children
            .get_mut(index)
            .map(std::slice::from_mut)
            .unwrap_or_default(),
        None => &mut node.children,
    }
}

fn active_tab(node: &SceneNode) -> Option<usize> {
    node.widget
        .as_ref()
        .filter(|widget| widget.kind == "tabs")
        .map(|widget| widget.active_tab_index())
}

fn prepare_nodes(
    nodes: &mut [SceneNode],
    plan: &mut FilePlan,
    rasterize: &mut impl FnMut(SvgBitmap<'_>) -> Result<Vec<u8>, SvgExportError>,
) -> Result<(), SvgExportError> {
    for node in nodes.iter_mut() {
        prepare_node(node, plan, rasterize)?;
    }
    // LayoutScene is front-to-back. SVG paints elements in markup order.
    // Reverse only this File export snapshot, never the clipboard serializer.
    nodes.reverse();
    Ok(())
}

fn prepare_node(
    node: &mut SceneNode,
    plan: &mut FilePlan,
    rasterize: &mut impl FnMut(SvgBitmap<'_>) -> Result<Vec<u8>, SvgExportError>,
) -> Result<(), SvgExportError> {
    if node.hidden {
        discard_unpainted_defs(node);
        return Ok(());
    }
    if let Some(blur) = validate_operations(node)? {
        plan.filters.insert(node.id.clone(), blur);
        return Ok(());
    }
    if let Some((src, source_id)) = bitmap_source(node)? {
        let png = parse_png(node, src)?;
        let (bounds, size) = patch_geometry(node, &mut plan.remaining_pixels)?;
        let output = rasterize(SvgBitmap {
            node,
            bounds,
            size,
            source_id,
            png: &png,
        })?;
        if png_dimensions(&output) != Some(size) {
            return Err(SvgExportError::FileRasterFailed(node.id.clone()));
        }
        let mut patch = SceneNode::leaf(node.id.clone(), NodeKind::Other("image".into()));
        patch.bounds = bounds;
        patch.image_fit = SceneImageFit::Stretch;
        patch.image_src = Some(format!("{PNG_PREFIX}{}", STANDARD.encode(output)).into());
        *node = patch;
        return Ok(());
    }
    if let Some(index) = active_tab(node) {
        for (i, child) in node.children.iter_mut().enumerate() {
            if i == index {
                prepare_node(child, plan, rasterize)?;
            } else {
                discard_unpainted_defs(child);
            }
        }
        Ok(())
    } else {
        prepare_nodes(&mut node.children, plan, rasterize)
    }
}

// The legacy vector writer also emits definitions for non-painting children.
// Drop their media from the owned File snapshot so even an unused pattern
// cannot serialize an unresolved URL.
fn discard_unpainted_defs(node: &mut SceneNode) {
    node.hidden = true;
    node.children.clear();
    node.image_src = None;
}

fn bitmap_source(node: &SceneNode) -> Result<Option<(&str, u64)>, SvgExportError> {
    let image_fill = node
        .fill_layers
        .iter()
        .any(|layer| matches!(layer, SceneFillLayer::Image { .. }));
    if !image_fill && node.image_src.is_none() && node.fill_type != SceneFillType::Image {
        return Ok(None);
    }
    if !node.children.is_empty()
        || node.widget.is_some()
        || node.stroke.is_some()
        || node.rotation != 0.0
        || node.flip_x
        || node.flip_y
    {
        return Err(unsupported(
            node,
            "an image with children, stroke, or a local transform",
        ));
    }
    let (src, id) = match (&node.kind, node.fill_layers.as_slice()) {
        (NodeKind::Rect, []) => (node.image_src.as_deref(), node.image_src_id),
        (NodeKind::Rect, [SceneFillLayer::Image { src, src_id, .. }]) => {
            (Some(src.as_ref()), *src_id)
        }
        _ => return Err(unsupported(node, "this type of image-fill stack")),
    };
    let src = src.ok_or_else(|| SvgExportError::FileImageUnavailable(node.id.clone()))?;
    Ok(Some((
        src,
        if id == 0 {
            stable_image_source_id(src)
        } else {
            id
        },
    )))
}

fn validate_operations(node: &SceneNode) -> Result<Option<LayerBlur>, SvgExportError> {
    if is_mask(node) {
        return Err(mask_error(node));
    }
    if node.effect_stack.iter().any(|stage| stage.reads_backdrop())
        || node
            .effects
            .iter()
            .any(|effect| matches!(effect, crate::layout_scene::Effect::BackgroundBlur { .. }))
        || node
            .shader
            .iter()
            .chain(node.fill_layers.iter().filter_map(|layer| match layer {
                SceneFillLayer::Shader { shader, .. } => Some(shader),
                _ => None,
            }))
            .any(|shader| {
                shader.textures.iter().any(|texture| {
                    matches!(
                        texture.input,
                        jian_ops_schema::style::ShaderTexture::Backdrop
                    )
                })
            })
    {
        return Err(unsupported(node, "backdrop sampling"));
    }
    if !node.effect_stack.is_empty()
        || node.shader.is_some()
        || node.fill_type == SceneFillType::Shader
        || node
            .fill_layers
            .iter()
            .any(|layer| matches!(layer, SceneFillLayer::Shader { .. }))
    {
        return Err(SvgExportError::ShaderTextureUnsupported(node.id.clone()));
    }
    let blur = LayerBlur::plan(node).map_err(|reason| unsupported(node, reason))?;
    if node.blend_mode != ImageBlendMode::Normal
        || node.image_blend_mode != ImageBlendMode::Normal
        || node
            .fill_layers
            .iter()
            .any(|layer| layer.blend_mode() != ImageBlendMode::Normal)
    {
        return Err(unsupported(node, "a non-source-over blend"));
    }
    if node.clip_content
        && !node.children.is_empty()
        && node
            .corner_radii
            .is_some_and(|r| r.iter().any(|&v| v != r[0]))
    {
        return Err(unsupported(node, "a per-corner container clip"));
    }
    if node.video.is_some() || matches!(node.gradient, Some(SceneGradient::Mesh { .. })) {
        return Err(unsupported(node, "video or mesh gradient paint"));
    }
    Ok(blur)
}

fn is_mask(node: &SceneNode) -> bool {
    node.is_mask || node.mask_type.is_some()
}

fn mask_error(node: &SceneNode) -> SvgExportError {
    SvgExportError::SiblingMaskUnsupported(node.id.clone())
}

fn unsupported(node: &SceneNode, reason: &'static str) -> SvgExportError {
    SvgExportError::FileLayerUnsupported {
        id: node.id.clone(),
        reason,
    }
}

fn parse_png(node: &SceneNode, src: &str) -> Result<Vec<u8>, SvgExportError> {
    let missing = || SvgExportError::FileImageUnavailable(node.id.clone());
    let data = src.strip_prefix(PNG_PREFIX).ok_or_else(missing)?;
    if data.len() > MAX_SOURCE_BASE64_BYTES {
        return Err(SvgExportError::FileBitmapLimit(node.id.clone()));
    }
    let png = STANDARD.decode(data).map_err(|_| missing())?;
    let (width, height) = png_dimensions(&png).ok_or_else(missing)?;
    if width > MAX_SOURCE_EDGE
        || height > MAX_SOURCE_EDGE
        || u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS
    {
        return Err(SvgExportError::FileBitmapLimit(node.id.clone()));
    }
    // APNG is not a static source. Require an end chunk and leave full pixel
    // decoding to the actual renderer before allowing an output patch.
    let mut rest = png.get(8..).ok_or_else(missing)?;
    while rest.len() >= 12 {
        let length = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        let chunk = &rest[4..8];
        rest = rest
            .get(12..)
            .and_then(|bytes| bytes.get(length..))
            .ok_or_else(missing)?;
        if chunk == b"acTL" {
            return Err(unsupported(node, "an animated PNG"));
        }
        if chunk == b"IEND" && length == 0 && rest.is_empty() {
            return Ok(png);
        }
    }
    Err(missing())
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if !bytes.starts_with(PNG_HEADER) {
        return None;
    }
    let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

fn patch_geometry(
    node: &SceneNode,
    remaining: &mut u64,
) -> Result<(Rect, (u32, u32)), SvgExportError> {
    let r = node.bounds;
    let origin = Point2D::new(r.origin.x.floor(), r.origin.y.floor());
    let width = (r.origin.x + r.size.x).ceil() - origin.x;
    let height = (r.origin.y + r.size.y).ceil() - origin.y;
    if r.size.x <= 0.0 || r.size.y <= 0.0 || !(width > 0.0 && height > 0.0) {
        return Err(SvgExportError::NodePaintsNothing(node.id.clone()));
    }
    if width > MAX_PATCH_EDGE as f32 || height > MAX_PATCH_EDGE as f32 {
        return Err(SvgExportError::FileBitmapLimit(node.id.clone()));
    }
    let size = (width as u32, height as u32);
    *remaining = remaining
        .checked_sub(u64::from(size.0) * u64::from(size.1))
        .ok_or_else(|| SvgExportError::FileBitmapLimit(node.id.clone()))?;
    Ok((
        Rect {
            origin,
            size: Point2D::new(width, height),
        },
        size,
    ))
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
