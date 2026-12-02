//! The editable node builder shared by SVG file import, paste, and generation.

use glam::{DAffine2, DVec2};
use jian_ops_schema::node::container::ContainerProps;
use jian_ops_schema::node::{GroupNode, NumberOrExpression};

use super::affine::{length, transform};
use super::shapes::Shape;
use super::*;

pub(super) struct Builder<'a> {
    pub user_size: DVec2,
    pub layout: SvgLayout,
    pub placement: SvgLinearPlacement,
    pub gradients: super::gradients::Gradients<'a>,
    pub allocator: &'a mut dyn IdAllocator,
    pub taken: &'a mut std::collections::HashSet<NodeId>,
    pub invalid_capture: bool,
}

impl Builder<'_> {
    pub fn siblings(
        &mut self,
        tree: &[SvgTree],
        style: &StyleCtx,
        world: DAffine2,
    ) -> Result<Vec<PenNode>, IdAllocError> {
        let mut nodes = Vec::new();
        for el in tree {
            let Some((style, world)) = context(el, style, world) else {
                continue;
            };
            if self.layout == SvgLayout::Browser && el.attr("data-op-svg-mask").is_some() {
                if let Some(node) = self.captured_mask(el, &style, world)? {
                    nodes.push(node);
                } else {
                    self.invalid_capture = true;
                }
            } else if self.layout != SvgLayout::Group
                && el.tag == "g"
                && opacity(&el.attrs, "opacity").is_none()
            {
                // Pen's file import bakes geometry-only SVG groups into the
                // frame's layer list. Preserve compositing isolation when a
                // group has its own opacity.
                let children = self.siblings(&el.children, &style, world)?;
                nodes.extend(children.into_iter().rev());
            } else if let Some(node) = self.element(el, &style, world)? {
                nodes.push(node);
            }
        }
        // SVG paints last-on-top. The document stores frontmost first.
        nodes.reverse();
        Ok(nodes)
    }

    fn element(
        &mut self,
        el: &SvgTree,
        style: &StyleCtx,
        world: DAffine2,
    ) -> Result<Option<PenNode>, IdAllocError> {
        let local_opacity = opacity(&el.attrs, "opacity");
        let name = el.attr("id");
        let mut node = if matches!(el.tag.as_str(), "g" | "svg") {
            let mut children = self.siblings(&el.children, style, world)?;
            match children.len() {
                0 => return Ok(None),
                1 if name.is_none() && local_opacity.is_none() => return Ok(children.pop()),
                _ => group(
                    self.allocator.allocate(self.taken)?,
                    name.unwrap_or("Group"),
                    children,
                ),
            }
        } else {
            let Some(shape) = Shape::parse(el, self.user_size) else {
                return Ok(None);
            };
            let Some(mut node) = shape.node(self.allocator.allocate(self.taken)?, name, world)
            else {
                return Ok(None);
            };
            if let PenNode::Path(path) = &mut node {
                path.fill_rule = style.fill_rule;
            }
            let gradient = style.fill.as_deref().and_then(|raw| {
                super::gradients::local_reference(raw)?;
                let bounds = shape.bounds()?;
                self.gradients.fill(
                    raw,
                    bounds,
                    crate::geometry::own_bounds(&node),
                    world,
                    self.user_size,
                    style.fill_opacity,
                )
            });
            let fill = gradient.or_else(|| {
                resolve_svg_fill_hex(style).map(|hex| {
                    let mut fill = solid_fill(&hex);
                    if let PenFill::Solid(body) = &mut fill {
                        body.opacity = style.fill_opacity;
                    }
                    fill
                })
            });
            if let Some(fill) = fill {
                if let Some(fills) = crate::fills::node_fills_mut(&mut node) {
                    *fills = vec![fill];
                }
            } else {
                clear_node_fill(&mut node);
            }
            if let Some(stroke) = style.stroke.resolve(
                self.user_size.length() / std::f64::consts::SQRT_2,
                world.matrix2.determinant().abs().sqrt(),
                self.placement,
            ) {
                set_node_stroke(&mut node, stroke);
            }
            node
        };
        set_opacity(&mut node, local_opacity);
        Ok(Some(node))
    }
}

fn context(
    el: &SvgTree,
    parent_style: &StyleCtx,
    parent: DAffine2,
) -> Option<(StyleCtx, DAffine2)> {
    let world = parent * transform(extract_style_or_attr(&el.attrs, "transform").as_deref());
    if !world.is_finite()
        || world.matrix2.determinant() == 0.0
        || extract_style_or_attr(&el.attrs, "display").as_deref() == Some("none")
    {
        return None;
    }
    Some((merge_style_ctx(parent_style, &el.attrs), world))
}

pub(super) fn opacity(attrs: &[(String, String)], key: &str) -> Option<f32> {
    extract_style_or_attr(attrs, key)
        .as_deref()
        .and_then(|v| length(v, 1.0))
        .map(|v| v.clamp(0.0, 1.0) as f32)
}

pub(super) fn set_opacity(node: &mut PenNode, value: Option<f32>) {
    if let Some(value) = value {
        node.base_mut().opacity = Some(NumberOrExpression::Number(f64::from(value)));
    }
}

pub(super) fn group(id: NodeId, name: &str, children: Vec<PenNode>) -> PenNode {
    PenNode::Group(GroupNode {
        base: PenNodeBase {
            id: id.into(),
            name: Some(name.to_owned()),
            ..Default::default()
        },
        container: ContainerProps::default(),
        children: Some(children),
        state: None,
        bindings: None,
        events: None,
        lifecycle: None,
        semantics: None,
        gestures: None,
        route: None,
    })
}

pub(super) fn file_frame(
    id: &NodeId,
    name: &str,
    children: Vec<PenNode>,
    size: DVec2,
    offset: (f64, f64),
) -> PenNode {
    let Some(PenNode::Frame(mut frame)) = build_leaf_node("frame", id.as_str(), name, 0, 0, 1, 1)
    else {
        unreachable!("the frame builder accepts the canonical kind")
    };
    frame.base.x = Some(offset.0);
    frame.base.y = Some(offset.1);
    frame.container.width = Some(SizingBehavior::Number(size.x));
    frame.container.height = Some(SizingBehavior::Number(size.y));
    frame.container.fill = None;
    frame.container.clip_content = Some(true);
    frame.children = Some(children);
    PenNode::Frame(frame)
}

pub(super) fn path_node_from_anchors(
    id: NodeId,
    name: &str,
    pts: &[(f64, f64)],
    closed: bool,
) -> Option<PenNode> {
    let anchors: Vec<PenPathAnchor> = pts
        .iter()
        .map(|&(x, y)| PenPathAnchor {
            x,
            y,
            handle_in: None,
            handle_out: None,
            point_type: None,
        })
        .collect();
    if anchors.len() < 2 {
        return None;
    }
    let (x, y, max_x, max_y) = crate::svg_path_bounds::path_anchor_bounds(&anchors, closed);
    let b = crate::svg_path_data::SvgPathBounds {
        x,
        y,
        w: max_x - x,
        h: max_y - y,
    };
    let mut node = blank_path(id, name, b);
    node.anchors = Some(anchors);
    node.closed = Some(closed);
    Some(PenNode::Path(node))
}

pub(super) fn path_node_from_geometry(
    id: NodeId,
    name: &str,
    d: String,
    bounds: crate::svg_path_data::SvgPathBounds,
) -> PenNode {
    let mut node = blank_path(id, name, bounds);
    node.closed = Some(d.contains('Z'));
    node.d = Some(d);
    PenNode::Path(node)
}

fn blank_path(id: NodeId, name: &str, b: crate::svg_path_data::SvgPathBounds) -> PathNode {
    PathNode {
        base: PenNodeBase {
            id: id.into(),
            name: Some(name.to_owned()),
            x: Some(b.x),
            y: Some(b.y),
            ..Default::default()
        },
        icon_id: None,
        d: None,
        anchors: None,
        closed: None,
        fill_rule: None,
        mask: None,
        width: Some(SizingBehavior::Number(b.w)),
        height: Some(SizingBehavior::Number(b.h)),
        fill: None,
        stroke: None,
        effects: None,
        state: None,
        bindings: None,
        events: None,
        lifecycle: None,
        semantics: None,
        gestures: None,
        route: None,
        limits: Default::default(),
    }
}
