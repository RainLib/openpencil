//! Import SVG files and generated sources into the canonical editable document.
//!
//! The SVG current transform is baked into geometry. Axis-aligned shapes stay
//! parametric, and compound paths, local paint servers, and source paint order
//! survive import. A small document-local CSS paint cascade is baked into the
//! same editable fields as presentation attributes. Named file imports use a
//! fixed viewport frame. Generated SVGs and MCP inserts keep the group and anchor.
//!
//! This is a bounded vector importer, not an SVG browser. External assets,
//! code, animation and filters are not executed. Only the normalized live
//! Browser path can carry its measured mask geometry into editable layers.

mod affine;
mod captured_mask;
mod gradients;
mod lexer;
mod nodes;
mod shapes;
mod stroke;
mod style;
mod stylesheet;
mod xml;

#[cfg(test)]
mod css_tests;
#[cfg(test)]
mod placement_tests;
#[cfg(test)]
mod radial_tests;
#[cfg(test)]
mod stroke_tests;

use lexer::*;
use nodes::*;
use style::*;
use xml::*;

use crate::command_node::build_leaf_node;
use crate::id_allocator::{IdAllocError, IdAllocator, SequentialIdAllocator};
use crate::node_id::NodeId;
use crate::pen_node_ext::PenNodeExt;
use crate::state::EditorState;
use jian_ops_schema::node::path::PathFillRule;
use jian_ops_schema::node::{PathNode, PenNode, PenNodeBase, PenPathAnchor};
use jian_ops_schema::sizing::SizingBehavior;
use jian_ops_schema::style::{PenFill, PenStroke, SolidFillBody, StrokeThickness};

/// One parsed SVG element — tag name + raw attribute pairs.
struct SvgElement {
    tag: String,
    attrs: Vec<(String, String)>,
}

/// SVG paint inherited from a parent viewport or group.
#[derive(Debug, Clone, Default)]
struct StyleCtx {
    fill: Option<String>,
    stroke: stroke::SvgStroke,
    fill_rule: Option<PathFillRule>,
    fill_opacity: Option<f32>,
}

/// Tree element with parsed attrs + child elements (the recursive
/// `<g>` case the old flat `parse_svg_elements` could not handle).
struct SvgTree {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<SvgTree>,
}

impl SvgTree {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Unsupported or non-shape subtrees discarded before conversion.
const SKIP_TAGS: &[&str] = &[
    "title",
    "desc",
    "metadata",
    "clippath",
    "mask",
    "filter",
    "symbol",
    "marker",
    "pattern",
    "script",
    "foreignobject",
    "animate",
    "animatetransform",
    "animatemotion",
    "set",
];

/// Existing vector import size cap in document pixels.
const SVG_MAX_DIM: f64 = 400.0;

/// How a supported SVG Linear is represented in an editable node's box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgLinearPlacement {
    /// Match the SVG color field after the transforms have been baked.
    SvgAppearance,
    /// Match Pen's file picker, whose handles follow the transformed
    /// endpoints and whose imported dash pattern starts at phase zero.
    PenEndpoints,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SvgLayout {
    Group,
    File,
    Browser,
}

impl EditorState {
    /// Parse `svg` and insert the resulting nodes onto the active page,
    /// translated by `offset` doc-px. Returns the count of nodes
    /// inserted; `0` (no history pushed) when the SVG yields nothing.
    /// One history snapshot is pushed when ≥ 1 node lands.
    pub fn import_svg(&mut self, next_id: &mut u64, svg: &str, offset: (f64, f64)) -> usize {
        self.import_svg_named(next_id, svg, offset, None)
    }

    /// With a filename, preserve the SVG viewport as a fixed frame.
    /// Without one, retain the existing grouped source insertion.
    /// Both layouts preserve SVG paint by default.
    pub fn import_svg_named(
        &mut self,
        next_id: &mut u64,
        svg: &str,
        offset: (f64, f64),
        name: Option<&str>,
    ) -> usize {
        self.import_svg_named_with_placement(
            next_id,
            svg,
            offset,
            name,
            SvgLinearPlacement::SvgAppearance,
        )
    }

    /// Same import and layout as [`Self::import_svg_named`], with an explicit
    /// Linear placement policy selected by the caller, not the filename.
    pub fn import_svg_named_with_placement(
        &mut self,
        next_id: &mut u64,
        svg: &str,
        offset: (f64, f64),
        name: Option<&str>,
        placement: SvgLinearPlacement,
    ) -> usize {
        let Ok(mut allocator) = SequentialIdAllocator::for_document(&self.doc, *next_id) else {
            return 0;
        };
        let result = self.import_svg_with_policy(&mut allocator, svg, offset, name, placement);
        *next_id = allocator.next_counter();
        result.unwrap_or(0)
    }

    /// Parse and import an SVG using a session-owned document allocator.
    pub fn import_svg_with_allocator(
        &mut self,
        allocator: &mut dyn IdAllocator,
        svg: &str,
        offset: (f64, f64),
    ) -> Result<usize, IdAllocError> {
        self.import_svg_named_with_allocator(allocator, svg, offset, None)
    }

    /// Named allocator-aware form of [`Self::import_svg_named`].
    pub fn import_svg_named_with_allocator(
        &mut self,
        allocator: &mut dyn IdAllocator,
        svg: &str,
        offset: (f64, f64),
        group_name: Option<&str>,
    ) -> Result<usize, IdAllocError> {
        self.import_svg_with_policy(
            allocator,
            svg,
            offset,
            group_name,
            SvgLinearPlacement::SvgAppearance,
        )
    }

    fn import_svg_with_policy(
        &mut self,
        allocator: &mut dyn IdAllocator,
        svg: &str,
        offset: (f64, f64),
        group_name: Option<&str>,
        placement: SvgLinearPlacement,
    ) -> Result<usize, IdAllocError> {
        let (layout, local) = if group_name.is_some() {
            (SvgLayout::File, (0.0, 0.0))
        } else {
            (SvgLayout::Group, offset)
        };
        let mut taken = self.collect_node_ids();
        let Some(scene) = project_svg(
            svg,
            local,
            Some(SVG_MAX_DIM),
            placement,
            layout,
            allocator,
            &mut taken,
        )?
        else {
            return Ok(0);
        };
        let count = scene.children.len();
        let group_id = allocator.allocate(&mut taken)?;
        let mut node = match group_name {
            Some(name) => file_frame(&group_id, name, scene.children, scene.size, offset),
            None => group(group_id.clone(), "Imported SVG", scene.children),
        };
        set_opacity(&mut node, scene.opacity);
        let pre = self.snapshot_for_history();
        if layout == SvgLayout::File {
            // File drops follow the canvas creation order and must not land
            // underneath a pre-existing, opaque board.
            self.active_children_mut().insert(0, node);
        } else {
            self.active_children_mut().push(node);
        }
        self.set_single_selection(group_id);
        self.history_push_past(pre);
        Ok(count)
    }
}

struct ProjectedSvg {
    children: Vec<PenNode>,
    size: glam::DVec2,
    opacity: Option<f32>,
}

fn project_svg(
    svg: &str,
    local: (f64, f64),
    viewport_limit: Option<f64>,
    placement: SvgLinearPlacement,
    layout: SvgLayout,
    allocator: &mut dyn IdAllocator,
    taken: &mut std::collections::HashSet<NodeId>,
) -> Result<Option<ProjectedSvg>, IdAllocError> {
    let Some((body, mut root_attrs)) = extract_svg_root(svg) else {
        return Ok(None);
    };
    let mut stylesheet = stylesheet::Stylesheet::default();
    let Some(mut tree) = parse_svg_tree(body, 64, &mut stylesheet) else {
        return Ok(None);
    };
    stylesheet.apply("svg", &mut root_attrs);
    if extract_style_or_attr(&root_attrs, "display").as_deref() == Some("none") {
        return Ok(None);
    }
    let Some(view) = affine::root_viewport(&root_attrs, local, viewport_limit) else {
        return Ok(None);
    };
    stylesheet.apply_tree(&mut tree);
    let style = merge_style_ctx(&StyleCtx::default(), &root_attrs);
    let root = affine::transform(extract_style_or_attr(&root_attrs, "transform").as_deref());
    let origin = glam::DAffine2::from_translation(glam::DVec2::new(local.0, local.1));
    let world = origin * root * origin.inverse() * view.world;
    let mut builder = Builder {
        user_size: view.user_size,
        layout,
        placement,
        gradients: gradients::Gradients::from_tree(&tree, placement),
        allocator,
        taken,
        invalid_capture: false,
    };
    let children = builder.siblings(&tree, &style, world)?;
    Ok(
        (!children.is_empty() && !builder.invalid_capture).then_some(ProjectedSvg {
            children,
            size: view.frame_size,
            opacity: opacity(&root_attrs, "opacity"),
        }),
    )
}

/// Project a bounded, normalized SVG captured from a browser's live DOM. The
/// caller assigns final document IDs and positions the returned viewport.
/// Unlike ordinary SVG file drops, the captured viewport keeps its CSS size.
pub fn captured_svg_frame(svg: &str, clip: bool) -> Option<PenNode> {
    if svg.len() > 128 * 1024 {
        return None;
    }
    let mut allocator = SequentialIdAllocator::new(1);
    let mut taken = std::collections::HashSet::new();
    let scene = project_svg(
        svg,
        (0.0, 0.0),
        None,
        SvgLinearPlacement::SvgAppearance,
        SvgLayout::Browser,
        &mut allocator,
        &mut taken,
    )
    .ok()??;
    let id = allocator.allocate(&mut taken).ok()?;
    let mut frame = file_frame(&id, "SVG", scene.children, scene.size, (0.0, 0.0));
    let PenNode::Frame(body) = &mut frame else {
        unreachable!("the SVG viewport is a frame");
    };
    body.container.clip_content = Some(clip);
    set_opacity(&mut frame, scene.opacity);
    Some(frame)
}
