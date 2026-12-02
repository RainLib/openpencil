//! Paint-walk inputs (`PaintNodeOptions`) and outputs (`PaintNodeHits`)
//! for the canvas painter, split out of `canvas_viewport_paint.rs` to
//! keep that spine under the repository's 800-line cap.

use super::{
    content::painted_children, mask::mask_type, node_pivot, node_reaches_painter, node_world_rect,
    visible_reveal, wireframe_elapsed, RevealSchedule,
};
use crate::layout_scene::SceneNode;
use crate::widgets::canvas_overlay_transform::OverlayTransform;
use crate::widgets::canvas_viewport::{CanvasPaintDetails, EditCaret};
use crate::{Color, Point2D, Rect};
use std::cell::RefCell;
use std::collections::HashSet;
pub(super) struct PaintNodeOptions<'a, 'generation> {
    pub(super) details: CanvasPaintDetails<'generation>,
    pub(super) viewport_origin: Point2D,
    pub(super) zoom: f32,
    pub(super) edit_caret: Option<EditCaret>,
    pub(super) cull: Rect,
    pub(super) reveals: Option<RevealSchedule<'a>>,
    pub(super) hovered: Option<&'a str>,
    pub(super) selected: Option<&'a str>,
    pub(super) pen: Option<&'a str>,
    pub(super) hidden: Option<&'a str>,
    pub(super) now_ms: u64,
    pub(super) generating_descendant_ids: Option<&'generation HashSet<String>>,
    pub(super) generation_accent: Option<Color>,
    /// Queued empty shells: the skeleton shows, but as a quiet wireframe —
    /// only the on-deck shell gets the active radar (see
    /// `canvas_generation_scan::GenerationPaintSets::queued`).
    pub(super) queued_shell_ids: Option<&'generation HashSet<String>>,
    /// True while rendering a deferred mask source. Editor-only animation and
    /// image placeholder art must not contribute coverage to the mask.
    pub(super) mask_source: bool,
    /// Whether the editor-only video play badge should be painted. Preview
    /// hosts render the poster without chrome; the web host adds a real DOM
    /// video element over it instead.
    pub(super) show_video_badge: bool,
    /// The deferred mask root is already being used as a DstIn/luminance
    /// source, so its own node-level blend must not composite again. Exact id
    /// matching suppresses only that root; blended descendants still render.
    pub(super) suppress_node_composite_id: Option<&'a str>,
    /// True while a pan/zoom gesture is active: effect save-layers
    /// (shadow / blur / backdrop) and sub-pixel leaves skip so the
    /// interactive frame stays cheap; the gesture-end repaint restores
    /// full quality (Figma-style interactive degrade).
    pub(super) fast_interaction: bool,
    /// Suppress editor-only draws that could be observed by child shaders.
    pub(super) clean_scene: bool,
    /// Full pre-effect paint uses the detached crop, without editor
    /// LOD or missing-image placeholder marks contributing to alpha.
    pub(super) detached_effect_source: bool,
    /// Exact child clips to replay on a compatible mask surface. A surface
    /// allocated from the backend only inherits the current device clip AABB.
    pub(super) child_clips: &'generation RefCell<Vec<super::shapes::ChildClip>>,
}

impl PaintNodeOptions<'_, '_> {
    pub(super) fn show_image_placeholder(&self) -> bool {
        !self.mask_source && !self.detached_effect_source
    }
}

#[derive(Default)]
pub struct PaintNodeHits<'a> {
    pub(crate) hover_rect: Option<Rect>,
    /// Root→node transform chain active where the hovered node paints;
    /// empty when `hover_rect` is `None` or the chain is identity.
    pub(crate) hover_transforms: Vec<OverlayTransform>,
    /// Direct visible children of the hovered focus node. Each child
    /// keeps the transform chain active at its own paint site so the
    /// dashed hierarchy hint follows rotated/flipped descendants.
    pub(crate) hover_child_rects: Vec<(Rect, Vec<OverlayTransform>)>,
    pub(crate) selected_node: Option<&'a SceneNode>,
    pub(crate) selected_transforms: Vec<OverlayTransform>,
    pub(crate) pen_node: Option<&'a SceneNode>,
    pub(crate) edit_text_chrome: Option<(&'a SceneNode, Vec<OverlayTransform>)>,
}

impl<'a> PaintNodeHits<'a> {
    pub(super) fn for_node(
        node: &'a SceneNode,
        options: &PaintNodeOptions<'_, '_>,
        transforms: &[OverlayTransform],
        parent_hovered: bool,
    ) -> Self {
        let is_hovered = options.hovered == Some(node.id.as_str());
        let outline_rect = (is_hovered || parent_hovered)
            .then(|| node_outline_rect(node, options))
            .flatten();
        let hover_rect = is_hovered.then_some(outline_rect).flatten();
        let selected_node = (options.selected == Some(node.id.as_str())).then_some(node);
        Self {
            hover_transforms: if hover_rect.is_some() {
                transforms.to_vec()
            } else {
                Vec::new()
            },
            hover_rect,
            hover_child_rects: if parent_hovered {
                outline_rect
                    .map(|rect| vec![(rect, transforms.to_vec())])
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
            selected_transforms: if selected_node.is_some() {
                transforms.to_vec()
            } else {
                Vec::new()
            },
            selected_node,
            pen_node: (options.pen == Some(node.id.as_str())).then_some(node),
            edit_text_chrome: (options.clean_scene
                && node.kind == crate::layout_scene::NodeKind::Text
                && options
                    .edit_caret
                    .as_ref()
                    .is_some_and(|caret| caret.editing == node.id))
            .then(|| (node, transforms.to_vec())),
        }
    }

    pub(crate) fn merge_missing(&mut self, child: Self) {
        if self.hover_rect.is_none() {
            self.hover_rect = child.hover_rect;
            self.hover_transforms = child.hover_transforms;
        }
        self.hover_child_rects.extend(child.hover_child_rects);
        if self.selected_node.is_none() {
            self.selected_node = child.selected_node;
            self.selected_transforms = child.selected_transforms;
        }
        if self.pen_node.is_none() {
            self.pen_node = child.pen_node;
        }
        if self.edit_text_chrome.is_none() {
            self.edit_text_chrome = child.edit_text_chrome;
        }
    }

    /// Successful shader replacement can paint none or several detached
    /// copies of a child. Publish the editor hits once, with the original
    /// cull and overlay transform chain, without painting a second copy.
    pub(super) fn collect_effect_children(
        &mut self,
        node: &'a SceneNode,
        options: &PaintNodeOptions<'_, '_>,
        transforms: &mut Vec<OverlayTransform>,
        is_hovered: bool,
        dpi: f32,
    ) {
        if options.hovered.is_none()
            && options.selected.is_none()
            && options.pen.is_none()
            && options.edit_caret.is_none()
        {
            return;
        }
        for child in painted_children(node).iter().rev() {
            // Match the sibling-mask walk's own hit policy. The mask
            // subtree is not traversed as ordinary visible content.
            if mask_type(child).is_some() {
                if !child.hidden && options.hidden != Some(child.id.as_str()) {
                    self.merge_missing(Self::for_node(child, options, transforms, is_hovered));
                }
                continue;
            }
            let Some(reveal) = visible_reveal(child, options) else {
                continue;
            };
            let rect = node_world_rect(child, options.viewport_origin, options.zoom);
            if wireframe_elapsed(options, reveal, rect).is_some()
                || !node_reaches_painter(child, rect, options, transforms, || dpi)
            {
                continue;
            }
            let moved = child.flip_x || child.flip_y || child.rotation.abs() > f32::EPSILON;
            if moved {
                transforms.push(OverlayTransform {
                    rotation: child.rotation,
                    flip_x: child.flip_x,
                    flip_y: child.flip_y,
                    pivot: node_pivot(child, options.viewport_origin, options.zoom),
                });
            }
            self.merge_missing(Self::for_node(child, options, transforms, is_hovered));
            self.collect_effect_children(
                child,
                options,
                transforms,
                options.hovered == Some(child.id.as_str()),
                dpi,
            );
            if moved {
                transforms.pop();
            }
        }
    }
}

/// The path whose outline a static artwork blit may draw without repainting.
/// Mask runs and effect-driven branches stay with the ordinary paint walk.
pub(crate) fn static_hover_path<'a>(
    roots: &'a [SceneNode],
    id: &str,
) -> Option<Vec<&'a SceneNode>> {
    fn find<'a>(siblings: &'a [SceneNode], id: &str, path: &mut Vec<&'a SceneNode>) -> bool {
        for node in siblings.iter().filter(|node| !node.hidden) {
            path.push(node);
            if node.id == id || find(painted_children(node), id, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    fn has_mask(nodes: &[SceneNode]) -> bool {
        nodes
            .iter()
            .any(|node| !node.hidden && mask_type(node).is_some())
    }
    let mut path = Vec::new();
    if !find(roots, id, &mut path) {
        return None;
    }
    let mut siblings = roots;
    for node in &path {
        if has_mask(siblings)
            || node.shader.is_some()
            || node.needs_shader_backdrop
            || !node.effect_stack.is_empty()
        {
            return None;
        }
        siblings = painted_children(node);
    }
    (!has_mask(siblings)).then_some(path)
}

/// Reuse the paint walk's cull, visibility, transform and LOD rules, but
/// visit just the focus path and its direct children and draw no artwork.
pub(crate) fn static_hover_hits<'a>(
    path: &[&'a SceneNode],
    origin: Point2D,
    zoom: f32,
    dpi: f32,
    cull: Rect,
    selected: Option<&str>,
) -> PaintNodeHits<'a> {
    let Some(&focus) = path.last() else {
        return PaintNodeHits::default();
    };
    let child_clips = RefCell::default();
    let options = PaintNodeOptions {
        details: Default::default(),
        viewport_origin: origin,
        zoom,
        edit_caret: None,
        cull,
        reveals: None,
        hovered: Some(focus.id.as_str()),
        selected,
        pen: None,
        hidden: None,
        now_ms: 0,
        generating_descendant_ids: None,
        generation_accent: None,
        queued_shell_ids: None,
        mask_source: false,
        show_video_badge: true,
        suppress_node_composite_id: None,
        fast_interaction: false,
        clean_scene: true,
        detached_effect_source: false,
        child_clips: &child_clips,
    };
    fn prefix_transform(
        node: &SceneNode,
        options: &PaintNodeOptions<'_, '_>,
        chain: &mut Vec<OverlayTransform>,
        dpi: f32,
    ) -> Option<bool> {
        visible_reveal(node, options)?;
        let rect = node_world_rect(node, options.viewport_origin, options.zoom);
        if !node_reaches_painter(node, rect, options, chain, || dpi) {
            return None;
        }
        let moved = node.flip_x || node.flip_y || node.rotation.abs() > f32::EPSILON;
        if moved {
            chain.push(OverlayTransform {
                rotation: node.rotation,
                flip_x: node.flip_x,
                flip_y: node.flip_y,
                pivot: node_pivot(node, options.viewport_origin, options.zoom),
            });
        }
        Some(moved)
    }
    let mut chain = Vec::new();
    for node in path {
        if prefix_transform(node, &options, &mut chain, dpi).is_none() {
            return PaintNodeHits::default();
        }
    }
    let mut hits = PaintNodeHits::for_node(focus, &options, &chain, false);
    for child in painted_children(focus).iter().rev() {
        if let Some(moved) = prefix_transform(child, &options, &mut chain, dpi) {
            hits.merge_missing(PaintNodeHits::for_node(child, &options, &chain, true));
            if moved {
                chain.pop();
            }
        }
    }
    hits
}

fn node_outline_rect(node: &SceneNode, options: &PaintNodeOptions<'_, '_>) -> Option<Rect> {
    let bounds = node.aggregate_bounds();
    if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
        return None;
    }
    Some(Rect {
        origin: Point2D::new(
            options.viewport_origin.x + bounds.origin.x * options.zoom,
            options.viewport_origin.y + bounds.origin.y * options.zoom,
        ),
        size: Point2D::new(bounds.size.x * options.zoom, bounds.size.y * options.zoom),
    })
}
