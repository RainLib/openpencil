//! Authored Scale eligibility and uniformly scaled dimensional properties.

use super::{checked, fits_scene};
use crate::pen_node_ext::PenNodeExt;
use jian_ops_schema::node::base::NumberOrExpression;
use jian_ops_schema::node::container::{ContainerProps, CornerRadius, LayoutMode, Padding};
use jian_ops_schema::node::text::{TextContent, TextGrowth};
use jian_ops_schema::node::PenNode;
use jian_ops_schema::sizing::{SizeLimits, SizingBehavior};
use jian_ops_schema::style::{PenEffect, PenFill, PenStroke, StrokeThickness};

pub(super) fn authored_box(node: &PenNode) -> bool {
    !matches!(node, PenNode::Text(_))
        && node.width_px().is_some_and(|w| w > 0.0)
        && node.height_px().is_some_and(|h| h > 0.0)
}

pub(super) fn supports_parent_plane(node: &PenNode) -> bool {
    // Parent bounds and origin must not depend on this child's size.
    let b = node.base();
    base_supported(node, false)
        && b.visible != Some(false)
        && b.flip_x != Some(true)
        && b.flip_y != Some(true)
        && match node {
            PenNode::Frame(n) if n.reusable != Some(true) && n.bindings.is_none() => {
                free_fixed(&n.container)
            }
            PenNode::Rectangle(n) if n.bindings.is_none() => free_fixed(&n.container),
            _ => false,
        }
}

fn base_supported(node: &PenNode, allow_rotation: bool) -> bool {
    let b = node.base();
    b.locked != Some(true)
        && b.rotation
            .is_none_or(|r| r == 0.0 || (allow_rotation && fits_scene(r)))
        && b.constraints.is_none()
        && b.pin != Some(true)
        && b.mask_type.is_none()
        && b.enabled.is_none()
        && b.animations.as_ref().is_none_or(Vec::is_empty)
        && b.transition.is_none()
        && b.x.is_none_or(fits_scene)
        && b.y.is_none_or(fits_scene)
}

pub(super) fn supports_node(node: &PenNode, selected_root: bool) -> bool {
    base_supported(node, selected_root)
        && match node {
            PenNode::Frame(n) => {
                n.reusable != Some(true)
                    && n.bindings.is_none()
                    && supports_container(&n.container, false)
            }
            PenNode::Group(n) => n.bindings.is_none() && supports_container(&n.container, true),
            PenNode::Rectangle(n) => {
                n.bindings.is_none() && supports_container(&n.container, false)
            }
            PenNode::Ellipse(n) => {
                n.bindings.is_none()
                    && supported_shape(&n.width, &n.height, &n.limits, &n.fill, &n.stroke)
            }
            PenNode::Polygon(n) => {
                n.bindings.is_none()
                    && supported_shape(&n.width, &n.height, &n.limits, &n.fill, &n.stroke)
            }
            PenNode::Path(n) => {
                n.mask != Some(true)
                    && n.bindings.is_none()
                    && supported_shape(&n.width, &n.height, &n.limits, &n.fill, &n.stroke)
            }
            PenNode::Text(n) => {
                matches!(n.content, TextContent::Plain(_))
                    && n.font_size_px().is_some_and(|v| fits_scene(v) && v > 0.0)
                    && n.letter_spacing.is_none_or(fits_scene)
                    && numeric_or_auto(&n.width)
                    && numeric_or_auto(&n.height)
                    && (!matches!(
                        n.text_growth,
                        Some(TextGrowth::FixedWidth | TextGrowth::FixedWidthHeight)
                    ) || n.width.as_ref().is_some_and(positive_numeric))
                    && (!matches!(n.text_growth, Some(TextGrowth::FixedWidthHeight))
                        || n.height.as_ref().is_some_and(positive_numeric))
                    && n.limits == SizeLimits::default()
                    && n.bindings.is_none()
                    && supports_paint(&n.fill)
            }
            _ => false,
        }
        && node
            .children()
            .is_none_or(|children| children.iter().all(|node| supports_node(node, false)))
}

fn free_fixed(c: &ContainerProps) -> bool {
    matches!(c.layout, None | Some(LayoutMode::None))
        && fixed(&c.width, &c.height)
        && c.limits == SizeLimits::default()
        && c.padding.is_none()
        && c.gap.is_none()
}

fn supports_container(c: &ContainerProps, derived_group: bool) -> bool {
    (fixed(&c.width, &c.height)
        || (derived_group
            && matches!(c.layout, None | Some(LayoutMode::None))
            && c.width.is_none()
            && c.height.is_none()))
        && c.limits == SizeLimits::default()
        && !matches!(c.padding, Some(Padding::Expression(_)))
        && !matches!(c.gap, Some(NumberOrExpression::Expression(_)))
        && c.sticky_children.as_ref().is_none_or(Vec::is_empty)
        && !matches!(c.corner_radius, Some(CornerRadius::Expression(_)))
        && c.stroke.as_ref().is_none_or(|s| supports_paint(&s.fill))
        && supports_paint(&c.fill)
}

fn supported_shape(
    width: &Option<SizingBehavior>,
    height: &Option<SizingBehavior>,
    limits: &SizeLimits,
    fill: &Option<Vec<PenFill>>,
    stroke: &Option<PenStroke>,
) -> bool {
    fixed(width, height)
        && *limits == SizeLimits::default()
        && supports_paint(fill)
        && stroke.as_ref().is_none_or(|s| supports_paint(&s.fill))
}

fn fixed(width: &Option<SizingBehavior>, height: &Option<SizingBehavior>) -> bool {
    width.as_ref().is_some_and(positive_numeric) && height.as_ref().is_some_and(positive_numeric)
}

fn supports_paint(fill: &Option<Vec<PenFill>>) -> bool {
    fill.as_ref().is_none_or(|layers| {
        layers.iter().all(|fill| {
            matches!(
                fill,
                PenFill::Solid(_)
                    | PenFill::LinearGradient(_)
                    | PenFill::RadialGradient(_)
                    | PenFill::MeshGradient(_)
            )
        })
    })
}

fn positive_numeric(size: &SizingBehavior) -> bool {
    matches!(size, SizingBehavior::Number(n) if fits_scene(*n) && *n > 0.0)
}

fn numeric_or_auto(size: &Option<SizingBehavior>) -> bool {
    size.as_ref()
        .is_none_or(|size| matches!(size, SizingBehavior::Number(n) if fits_scene(*n) && *n >= 0.0))
}

pub(super) fn scale_node(
    node: &mut PenNode,
    factor: f64,
    root_delta: Option<(f64, f64)>,
) -> Option<()> {
    let base = node.base_mut();
    if let Some((dx, dy)) = root_delta {
        if dx != 0.0 {
            base.x = Some(checked(base.x.unwrap_or_default() + dx)?);
        }
        if dy != 0.0 {
            base.y = Some(checked(base.y.unwrap_or_default() + dy)?);
        }
    } else {
        scale_optional(&mut base.x, factor)?;
        scale_optional(&mut base.y, factor)?;
    }
    if factor == 1.0 {
        return Some(());
    }
    match node {
        PenNode::Frame(n) => scale_container(&mut n.container, factor)?,
        PenNode::Group(n) => scale_container(&mut n.container, factor)?,
        PenNode::Rectangle(n) => scale_container(&mut n.container, factor)?,
        PenNode::Ellipse(n) => {
            scale_optional(&mut n.corner_radius, factor)?;
            scale_shape(
                &mut n.width,
                &mut n.height,
                &mut n.stroke,
                &mut n.effects,
                factor,
            )?;
        }
        PenNode::Polygon(n) => {
            scale_optional(&mut n.corner_radius, factor)?;
            scale_shape(
                &mut n.width,
                &mut n.height,
                &mut n.stroke,
                &mut n.effects,
                factor,
            )?;
        }
        PenNode::Path(n) => {
            // Anchors and SVG data are fitted to the authored path box by
            // the renderer. Scaling those too would alter the path geometry.
            scale_shape(
                &mut n.width,
                &mut n.height,
                &mut n.stroke,
                &mut n.effects,
                factor,
            )?;
        }
        PenNode::Text(n) => {
            scale_dimension(&mut n.width, factor)?;
            scale_dimension(&mut n.height, factor)?;
            let size = checked(n.font_size_px()? * factor)?;
            if (size as f32) <= 0.0 {
                return None;
            }
            n.font_size = Some(size.into());
            scale_optional(&mut n.letter_spacing, factor)?;
            scale_effects(&mut n.effects, factor)?;
            // The canonical line-height is already unitless.
        }
        _ => return None,
    }
    if let Some(children) = node.children_mut() {
        for child in children {
            scale_node(child, factor, None)?;
        }
    }
    Some(())
}

fn scale_optional(value: &mut Option<f64>, factor: f64) -> Option<()> {
    if let Some(value) = value {
        *value = checked(*value * factor)?;
    }
    Some(())
}

fn scale_dimension(dimension: &mut Option<SizingBehavior>, factor: f64) -> Option<()> {
    match dimension {
        Some(SizingBehavior::Number(v)) => {
            let scaled = checked(*v * factor)?;
            if *v > 0.0 && (scaled as f32) <= 0.0 {
                return None;
            }
            *v = scaled;
        }
        None => (),
        _ => return None,
    }
    Some(())
}

fn scale_container(container: &mut ContainerProps, factor: f64) -> Option<()> {
    scale_shape(
        &mut container.width,
        &mut container.height,
        &mut container.stroke,
        &mut container.effects,
        factor,
    )?;
    match container.corner_radius.as_mut() {
        Some(CornerRadius::Uniform(r)) => *r = checked(*r * factor)?,
        Some(CornerRadius::PerCorner(radii)) => {
            for r in radii {
                *r = checked(*r * factor)?;
            }
        }
        Some(CornerRadius::Expression(_)) => return None,
        None => (),
    }
    match container.gap.as_mut() {
        Some(NumberOrExpression::Number(gap)) => *gap = checked(*gap * factor)?,
        Some(NumberOrExpression::Expression(_)) => return None,
        None => (),
    }
    match container.padding.as_mut() {
        Some(Padding::Uniform(value)) => *value = checked(*value * factor)?,
        Some(Padding::XY(values)) => {
            for value in values {
                *value = checked(*value * factor)?;
            }
        }
        Some(Padding::LtrB(values)) => {
            for value in values {
                *value = checked(*value * factor)?;
            }
        }
        Some(Padding::Expression(_)) => return None,
        None => (),
    }
    Some(())
}

fn scale_shape(
    width: &mut Option<SizingBehavior>,
    height: &mut Option<SizingBehavior>,
    stroke: &mut Option<PenStroke>,
    effects: &mut Option<Vec<PenEffect>>,
    factor: f64,
) -> Option<()> {
    scale_dimension(width, factor)?;
    scale_dimension(height, factor)?;
    if let Some(stroke) = stroke {
        scale_stroke(stroke, factor)?;
    }
    scale_effects(effects, factor)
}

fn scale_effects(effects: &mut Option<Vec<PenEffect>>, factor: f64) -> Option<()> {
    for effect in effects.iter_mut().flatten() {
        let scale = |value: &mut f32| {
            *value = checked(f64::from(*value) * factor)? as f32;
            Some(())
        };
        match effect {
            PenEffect::Blur(blur) | PenEffect::BackgroundBlur(blur) => scale(&mut blur.radius)?,
            PenEffect::Shadow(shadow) => {
                for value in [
                    &mut shadow.offset_x,
                    &mut shadow.offset_y,
                    &mut shadow.blur,
                    &mut shadow.spread,
                ] {
                    scale(value)?;
                }
            }
            PenEffect::Shader(_) => {}
        }
    }
    Some(())
}

fn scale_stroke(stroke: &mut PenStroke, factor: f64) -> Option<()> {
    let scale = |v: &mut f32| {
        *v = checked(f64::from(*v) * factor)? as f32;
        Some(())
    };
    match &mut stroke.thickness {
        StrokeThickness::Uniform(v) => scale(v)?,
        StrokeThickness::PerSide(sides) => {
            for v in sides {
                scale(v)?;
            }
        }
        StrokeThickness::Sided(s) => {
            for v in [&mut s.top, &mut s.right, &mut s.bottom, &mut s.left]
                .into_iter()
                .flatten()
            {
                scale(v)?;
            }
        }
    }
    if let Some(dashes) = &mut stroke.dash_pattern {
        for dash in dashes {
            scale(dash)?;
        }
    }
    if let Some(offset) = &mut stroke.dash_offset {
        scale(offset)?;
    }
    Some(())
}
