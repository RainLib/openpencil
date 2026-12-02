//! Inspection data for the frozen raster, not an editable document payload.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use jian_ops_schema::{variable::VariableScalar, PenDocument};
use op_editor_core::variables_resolve::{effective_theme, resolve_variable_ref};
use op_editor_ui::layout_scene::{NodeKind, SceneNode, ScenePage};
use op_editor_ui::scene_bounds::{node_transform, BoundsAcc};
use op_editor_ui::{Point2D, Rect};
use serde::Serialize;
use serde_json::{Map, Value};

const MAX_LAYERS: usize = 640;
const MAX_VARIABLES: usize = 128;

#[derive(Clone, Default, Serialize)]
pub(super) struct CanvasProjection {
    layers: Vec<Layer>,
    variables: Vec<Variable>,
}

#[derive(Clone, Serialize)]
struct Layer {
    /// A snapshot-local identity. Never return authored edit handles.
    id: usize,
    name: String,
    bounds: LayerBounds,
}

#[derive(Clone, Serialize)]
struct LayerBounds {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Serialize)]
struct Variable {
    name: String,
    value: VariableScalar,
}

struct Raster {
    crop: Rect,
    pixels: Point2D,
    scale: f32,
}

impl Raster {
    fn from_preview(crop: Rect, scale: f32, png: &[u8]) -> Option<Self> {
        // Use the actual raster extent, including Skia's final rounding.
        let dimensions = png.get(16..24)?;
        let width = u32::from_be_bytes(dimensions[..4].try_into().ok()?);
        let height = u32::from_be_bytes(dimensions[4..].try_into().ok()?);
        (width > 0 && height > 0).then_some(Self {
            crop,
            pixels: Point2D::new(width as f32, height as f32),
            scale,
        })
    }

    fn project(&self, clipped: Rect) -> Option<LayerBounds> {
        let start = ((clipped.origin - self.crop.origin) * self.scale / self.pixels)
            .clamp(Point2D::ZERO, Point2D::ONE);
        let end = ((clipped.origin + clipped.size - self.crop.origin) * self.scale / self.pixels)
            .clamp(Point2D::ZERO, Point2D::ONE);
        let size = end - start;
        (start.is_finite() && size.is_finite() && size.x > 0.0 && size.y > 0.0).then_some(
            LayerBounds {
                x: start.x,
                y: start.y,
                width: size.x,
                height: size.y,
            },
        )
    }
}

pub(super) fn for_preview(
    document: &PenDocument,
    raw: &Value,
    page: &ScenePage,
    active_theme: &BTreeMap<String, String>,
    crop: Rect,
    scale: f32,
    png: &[u8],
) -> CanvasProjection {
    let Some(raster) = Raster::from_preview(crop, scale, png) else {
        return CanvasProjection::default();
    };

    let raw_page = raw
        .get("pages")
        .and_then(Value::as_array)
        .filter(|pages| !pages.is_empty())
        .map(|pages| {
            pages.iter().find(|candidate| {
                candidate.get("id").and_then(Value::as_str) == Some(page.id.as_str())
            })
        })
        .unwrap_or(Some(raw));
    let mut walk = Walk {
        raster,
        authored: HashMap::new(),
        layers: Vec::new(),
        colors: BTreeSet::new(),
    };
    if let Some(root) = raw_page {
        index_authored(root, &mut walk.authored);
    }
    walk.layers(&page.children, &|point| point, crop);
    let theme = effective_theme(document, active_theme);
    let variables = walk
        .colors
        .into_iter()
        .filter_map(|reference| {
            let VariableScalar::Str(color) =
                resolve_variable_ref(reference, document.variables.as_ref(), &theme)?
            else {
                return None;
            };
            // A declared string token in a color field is only informative if
            // that fill really resolves to a color. Do not publish arbitrary
            // string variable contents as inspection data.
            let value = op_util::css_color::parse_css_color(&color)?;
            Some(Variable {
                name: reference[1..].chars().take(160).collect(),
                value: VariableScalar::Str(value),
            })
        })
        .take(MAX_VARIABLES)
        .collect();
    CanvasProjection {
        layers: walk.layers,
        variables,
    }
}

struct Walk<'a> {
    raster: Raster,
    authored: HashMap<&'a str, Option<&'a Map<String, Value>>>,
    layers: Vec<Layer>,
    colors: BTreeSet<&'a str>,
}

impl Walk<'_> {
    fn layers(&mut self, nodes: &[SceneNode], to_world: &dyn Fn(Point2D) -> Point2D, clip: Rect) {
        for node in nodes {
            if self.layers.len() == MAX_LAYERS {
                break;
            }
            if node.hidden
                || node.effective_opacity() <= 0.0
                || node.is_mask
                || node.mask_type.is_some()
            {
                continue;
            }
            let transform = node_transform(node);
            let map = |point| to_world(transform.transform_point2(point));
            let source_bounds = if node.bounds.size.min_element() > 0.0 {
                node.bounds
            } else {
                node.visual_bounds()
            };
            // The authoring renderer still owns pick geometry. This outline
            // indexes basic transformed bounds for the fixed snapshot.
            let world = transformed(source_bounds, &map);
            let relative = intersect(world, clip).and_then(|bounds| self.raster.project(bounds));
            if let Some(bounds) = relative {
                let raw = self.authored.get(node.id.as_str()).copied().flatten();
                let name = raw
                    .and_then(|raw| raw.get("name"))
                    .and_then(Value::as_str)
                    .map(|name| name.trim().chars().take(160).collect::<String>())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| fallback_name(&node.kind).into());
                self.layers.push(Layer {
                    id: self.layers.len() + 1,
                    name,
                    bounds,
                });
                if let Some(raw) = raw {
                    if let Some(fill) = raw.get("fill") {
                        collect_colors(fill, &mut self.colors);
                    }
                    if let Some(fill) = raw.get("stroke").and_then(|stroke| stroke.get("fill")) {
                        collect_colors(fill, &mut self.colors);
                    }
                }
            }
            let child_clip = if node.clip_content {
                intersect(transformed(node.bounds, &map), clip)
            } else {
                Some(clip)
            };
            if let Some(child_clip) = child_clip {
                self.layers(node.visible_children(), &map, child_clip);
            }
        }
    }
}

fn index_authored<'a>(
    value: &'a Value,
    entries: &mut HashMap<&'a str, Option<&'a Map<String, Value>>>,
) {
    if let Some(children) = value.get("children").and_then(Value::as_array) {
        for node in children {
            if let Some(fields) = node.as_object() {
                if let Some(id) = fields.get("id").and_then(Value::as_str) {
                    // An ambiguous ID may not take another layer's metadata.
                    entries
                        .entry(id)
                        .and_modify(|known| *known = None)
                        .or_insert(Some(fields));
                }
                index_authored(node, entries);
            }
        }
    }
}

fn collect_colors<'a>(fill: &'a Value, colors: &mut BTreeSet<&'a str>) {
    match fill {
        Value::String(token) if op_util::is_variable_ref(token) => {
            colors.insert(token);
        }
        Value::Array(fills) => {
            for fill in fills {
                collect_colors(fill, colors);
            }
        }
        Value::Object(fields)
            if fields.get("enabled").and_then(Value::as_bool) != Some(false)
                && fields.get("opacity").and_then(Value::as_f64) != Some(0.0) =>
        {
            for key in ["color", "colors", "stops"] {
                if let Some(value) = fields.get(key) {
                    collect_colors(value, colors);
                }
            }
        }
        _ => {}
    }
}

fn transformed(rect: Rect, to_world: &dyn Fn(Point2D) -> Point2D) -> Rect {
    let mut bounds = BoundsAcc::new();
    for point in [
        rect.origin,
        rect.origin + Point2D::new(rect.size.x, 0.0),
        rect.origin + Point2D::new(0.0, rect.size.y),
        rect.origin + rect.size,
    ] {
        let world = to_world(point);
        bounds.add(world.x, world.y, world.x, world.y);
    }
    bounds.into_rect().unwrap_or(Rect::ZERO)
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let start = a.origin.max(b.origin);
    let end = (a.origin + a.size).min(b.origin + b.size);
    let size = end - start;
    (size.x > 0.0 && size.y > 0.0).then_some(Rect {
        origin: start,
        size,
    })
}

fn fallback_name(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Frame => "Frame",
        NodeKind::Group => "Group",
        NodeKind::Text => "Text",
        NodeKind::Rect => "Rectangle",
        NodeKind::Ellipse => "Ellipse",
        NodeKind::Polygon => "Polygon",
        NodeKind::Line => "Line",
        NodeKind::Path => "Path",
        NodeKind::Other(_) => "Layer",
    }
}
