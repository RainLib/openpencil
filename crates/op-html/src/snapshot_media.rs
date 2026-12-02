//! Raster media and editable SVG leaves in a live snapshot.

use jian_ops_schema::node::image::{ImageFitMode, ImageNode};
use jian_ops_schema::node::path::{PathFillRule, PathNode};
use jian_ops_schema::node::{GroupNode, ImageSrc};
use jian_ops_schema::style::{BlendMode, PenEffect};
use op_editor_core::PenNodeExt;

use super::*;

impl SnapshotCtx<'_> {
    /// Map a live SVG as editable layers or an explicitly labeled crop.
    /// Older browser payloads still use the original `d` / `src` contract.
    pub(super) fn map_vector_or_image(
        &mut self,
        object: &Map<String, Value>,
        rect: Rect,
        parent_rect: Rect,
    ) -> Option<PenNode> {
        if let Some(tag @ ("svg" | "img")) = object.get("tag").and_then(Value::as_str) {
            match object.get("svgCapture").and_then(Value::as_str) {
                Some("vector") => {
                    let frame = self.map_captured_svg(object, rect, parent_rect, tag);
                    if frame.is_some() {
                        return frame;
                    }
                    self.warn_once(ImportWarning::SnapshotSvgUnavailable);
                    return None;
                }
                Some("rasterized") => {
                    let src = object.get("src").and_then(Value::as_str);
                    if let Some(src) = src.filter(|src| src.starts_with("data:image/png;base64,")) {
                        self.warn_once(ImportWarning::SnapshotSvgRasterized);
                        // This PNG already contains the page's actual paint.
                        // Do not apply the SVG element's filter or opacity again.
                        let fields = Map::from_iter([("src".into(), Value::String(src.into()))]);
                        let mut image = self.map_image(&fields, rect, parent_rect)?;
                        image.base_mut().name = Some("SVG (raster capture)".into());
                        return Some(image);
                    }
                    self.warn_once(ImportWarning::SnapshotSvgUnavailable);
                    return None;
                }
                Some("isolated-raster") => {
                    if object
                        .get("src")
                        .and_then(Value::as_str)
                        .is_some_and(|src| src.starts_with("data:image/png;base64,"))
                    {
                        self.warn_once(ImportWarning::SnapshotSvgRasterized);
                        // The isolated PNG has only the SVG's own content.
                        // Its outer CSS opacity, blend and filter still apply.
                        let mut image = self.map_image(object, rect, parent_rect)?;
                        image.base_mut().name = Some("SVG (raster capture)".into());
                        return Some(image);
                    }
                    self.warn_once(ImportWarning::SnapshotSvgUnavailable);
                    return None;
                }
                Some("raster" | "unavailable") => {
                    self.warn_once(ImportWarning::SnapshotSvgUnavailable);
                    return None;
                }
                _ => {}
            }
        }
        self.map_vector(object, rect, parent_rect)
            .or_else(|| self.map_image(object, rect, parent_rect))
    }

    fn map_captured_svg(
        &mut self,
        object: &Map<String, Value>,
        rect: Rect,
        parent_rect: Rect,
        tag: &str,
    ) -> Option<PenNode> {
        let svg = object.get("svgMarkup")?.as_str()?;
        let clip = object
            .get("svgClip")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let PenNode::Frame(mut frame) = op_editor_core::svg_import::captured_svg_frame(svg, clip)?
        else {
            return None;
        };
        // The normalized SVG was measured at the capture rect, not an
        // independent source size. Do not expand a mismatched payload.
        if (rect.w > 16_000.0 || rect.h > 16_000.0)
            || frame.container.width != Some(SizingBehavior::Number(rect.w))
            || frame.container.height != Some(SizingBehavior::Number(rect.h))
        {
            return None;
        }
        for child in frame.children.iter_mut().flatten() {
            self.reassign_svg_ids(child)?;
        }
        let id = self.allocate_id()?;
        let styles = style_map(object);
        frame.base = self.base(id, Some(tag.into()), rect, Some(parent_rect));
        self.apply_opacity(&mut frame.base, &styles);
        frame.container = self.container_from_styles(&styles, rect, false);
        frame.container.layout = Some(LayoutMode::None);
        frame.container.width = Some(SizingBehavior::Number(rect.w));
        frame.container.height = Some(SizingBehavior::Number(rect.h));
        frame.container.clip_content = Some(clip);
        // Drop-shadow on a transparent SVG uses the rendered alpha rather
        // than its viewport rectangle. A group with the same box and paths
        // requests an alpha-cast shadow in the scene painter.
        if !styles.contains_key("box-shadow")
            && frame.container.effects.as_ref().is_some_and(|effects| {
                effects
                    .iter()
                    .any(|effect| matches!(effect, PenEffect::Shadow(_)))
            })
        {
            return Some(PenNode::Group(GroupNode {
                base: frame.base,
                container: frame.container,
                children: frame.children,
                state: None,
                bindings: None,
                events: None,
                lifecycle: None,
                semantics: None,
                gestures: None,
                route: None,
            }));
        }
        Some(PenNode::Frame(frame))
    }

    fn reassign_svg_ids(&mut self, node: &mut PenNode) -> Option<()> {
        node.base_mut().id = self.allocate_id()?;
        for child in node.children_mut().into_iter().flatten() {
            self.reassign_svg_ids(child)?;
        }
        Some(())
    }

    fn map_image(
        &mut self,
        object: &Map<String, Value>,
        rect: Rect,
        parent_rect: Rect,
    ) -> Option<PenNode> {
        let id = self.allocate_id()?;
        let styles = style_map(object);
        let visual = self.container_from_styles(&styles, rect, false);
        let object_fit = match styles.get("object-fit").map(String::as_str) {
            Some("cover") => Some(ImageFitMode::Crop),
            Some("contain") => Some(ImageFitMode::Fit),
            // A snapshot only records `object-fit` when it differs from the
            // CSS initial value, and an `<svg>` / `<canvas>` node has no such
            // property at all: both mean "paint into the whole box".
            _ => Some(ImageFitMode::Fill),
        };
        let blend_mode = match styles
            .get("mix-blend-mode")
            .and_then(|value| crate::mapper::map_blend_mode(value))
        {
            Some(BlendMode::Normal) | None => None,
            Some(mode) => Some(mode),
        };
        if styles
            .get("mix-blend-mode")
            .is_some_and(|value| crate::mapper::map_blend_mode(value).is_none())
        {
            self.warn_once(ImportWarning::ImageMixBlendModeUnsupported);
        }
        if object
            .get("tainted")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            self.tainted_images += 1;
        }
        let mut base = self.base(
            id,
            object
                .get("tag")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| Some("img".into())),
            rect,
            Some(parent_rect),
        );
        self.apply_opacity(&mut base, &styles);
        base.blend_mode = blend_mode;
        Some(PenNode::Image(ImageNode {
            limits: Default::default(),
            base,
            src: ImageSrc::from(
                object
                    .get("src")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ),
            object_fit,
            width: Some(SizingBehavior::Number(rect.w)),
            height: Some(SizingBehavior::Number(rect.h)),
            corner_radius: visual.corner_radius,
            effects: visual.effects,
            exposure: None,
            contrast: None,
            saturation: None,
            temperature: None,
            tint: None,
            highlights: None,
            shadows: None,
            image_prompt: None,
            image_search_query: None,
            video: None,
            state: None,
            bindings: None,
            events: None,
            lifecycle: None,
            semantics: None,
            gestures: None,
            route: None,
        }))
    }

    /// An inline `<svg>` the capture reduced to a single filled path.
    ///
    /// Skia has no SVG codec, so the data-URI image the capture falls back to
    /// paints as an undecodable placeholder — which is what turned every
    /// icon button into an empty box. A `path` node is painted natively, and
    /// the renderer fits path data to the node box *by its bounds*, so the
    /// node has to be the artwork's own bounding box (`vectorRect`) rather
    /// than the element's used box (`rect`, which is what the image fallback
    /// needs). An `<svg>` sized larger than its art — an icon in a padded
    /// button, or Material's full-viewBox sizing rect — differs between the
    /// two by exactly the amount the glyph would be stretched.
    fn map_vector(
        &mut self,
        object: &Map<String, Value>,
        rect: Rect,
        parent_rect: Rect,
    ) -> Option<PenNode> {
        let data = object.get("d").and_then(Value::as_str)?.trim().to_string();
        if data.is_empty() {
            return None;
        }
        let rect = Rect::from_field(object, "vectorRect")
            .filter(|rect| rect.w > 0.0 && rect.h > 0.0)
            .unwrap_or(rect);
        let id = self.allocate_id()?;
        let styles = style_map(object);
        let mut base = self.base(id, Some("svg".into()), rect, Some(parent_rect));
        // Opacity only, deliberately: `rect` came out of the capture's root
        // CTM, which already carries every transform between the artwork and
        // the page. Re-applying the element's CSS `transform` on top would
        // rotate geometry that is already in its final place. (The capture
        // only vectorizes an axis-aligned CTM, so there is no rotation left to
        // carry either way.)
        self.apply_opacity(&mut base, &styles);
        let fill = object
            .get("fill")
            .and_then(Value::as_str)
            .and_then(parse_css_color)
            .map(|color| vec![solid_fill(color)]);
        let fill_rule = match object.get("fillRule").and_then(Value::as_str) {
            Some("evenodd") => Some(PathFillRule::Evenodd),
            _ => None,
        };
        Some(PenNode::Path(PathNode {
            base,
            icon_id: None,
            d: Some(data),
            anchors: None,
            closed: None,
            fill_rule,
            mask: None,
            width: Some(SizingBehavior::Number(rect.w)),
            height: Some(SizingBehavior::Number(rect.h)),
            limits: Default::default(),
            fill,
            stroke: None,
            effects: None,
            state: None,
            bindings: None,
            events: None,
            lifecycle: None,
            semantics: None,
            gestures: None,
            route: None,
        }))
    }
}
