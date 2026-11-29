//! Import SVG files and generated sources into the canonical editable document.
//!
//! The SVG current transform is baked into geometry. Axis-aligned shapes stay
//! parametric, and compound paths, local paint servers, and source paint order
//! survive import. Named file imports use a fixed, transparent viewport frame.
//! Generated SVGs and MCP inserts keep the ordinary group and caller anchor.
//!
//! This is a bounded vector importer, not an SVG browser. External assets,
//! code, animation, filters, and local clip-path references are not executed.

mod affine;
mod gradients;
mod lexer;
mod nodes;
mod shapes;
mod style;
mod xml;

#[cfg(test)]
mod placement_tests;
#[cfg(test)]
mod radial_tests;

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

/// Inherited style context — propagates `fill` / `stroke` /
/// `stroke-width` from `<g>` parents to children, mirroring the TS
/// `StyleCtx` (`packages/pen-engine/src/core/svg-parser.ts`). `None`
/// means "no inherited value, use the renderer default".
#[derive(Debug, Clone)]
struct StyleCtx {
    fill: Option<String>,
    stroke: Option<String>,
    stroke_width: f64,
    fill_rule: Option<PathFillRule>,
    fill_opacity: Option<f32>,
}

impl Default for StyleCtx {
    fn default() -> Self {
        Self {
            fill: None,
            stroke: None,
            stroke_width: 1.0,
            fill_rule: None,
            fill_opacity: None,
        }
    }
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
    "style",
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
    /// Match the editor import whose handles follow the transformed endpoints.
    PenEndpoints,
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
        let Some((body, root_attrs)) = extract_svg_root(svg) else {
            return Ok(0);
        };
        if extract_style_or_attr(&root_attrs, "display").as_deref() == Some("none") {
            return Ok(0);
        }
        let file_layout = group_name.is_some();
        let local = if file_layout { (0.0, 0.0) } else { offset };
        let Some(view) = affine::root_viewport(&root_attrs, local) else {
            return Ok(0);
        };
        let Some(tree) = parse_svg_tree(body, 64) else {
            return Ok(0);
        };
        let style = merge_style_ctx(&StyleCtx::default(), &root_attrs);
        let root = affine::transform(extract_style_or_attr(&root_attrs, "transform").as_deref());
        let origin = glam::DAffine2::from_translation(glam::DVec2::new(local.0, local.1));
        let world = origin * root * origin.inverse() * view.world;
        let mut taken = self.collect_node_ids();
        let mut builder = Builder {
            user_size: view.user_size,
            file_layout,
            gradients: gradients::Gradients::from_tree(&tree, placement),
            allocator,
            taken: &mut taken,
        };
        let children = builder.siblings(&tree, &style, world)?;
        let count = children.len();
        if count == 0 {
            return Ok(0);
        }
        let group_id = allocator.allocate(&mut taken)?;
        let mut node = match group_name {
            Some(name) => file_frame(&group_id, name, children, view.frame_size, offset),
            None => group(group_id.clone(), "Imported SVG", children),
        };
        set_opacity(&mut node, opacity(&root_attrs, "opacity"));
        let pre = self.snapshot_for_history();
        if file_layout {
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
