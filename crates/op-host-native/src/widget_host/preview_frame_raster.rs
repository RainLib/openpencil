//! Bounded, device-pixel raster bands for settled Phone/Desktop Play.
//! Scroll moves the sampled region, not the scene; only newly exposed
//! bands walk the layer tree. Chrome and pinned content still paint live.

use std::ops::Range;
use std::rc::Rc;

use op_editor_ui::layout_scene::{Effect, SceneFillLayer, SceneNode};
use op_editor_ui::widgets::canvas_viewport_paint::cached_subtree_visual_bounds;
use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_preview_core::{PinnedPaint, PreviewSession, StaticFramedScene};

use crate::backend::NativeFrameBackend;

#[cfg(all(test, not(target_os = "windows")))]
#[path = "preview_frame_raster_tests.rs"]
mod tests;

const BAND_PX: i32 = 768;
const MAX_SURFACE_PIXELS: i64 = 10 * 1024 * 1024;
const MAX_RETAINED_PIXELS: i64 = 16 * 1024 * 1024;

pub(super) struct FrameRasterInput<'a> {
    pub root_id: &'a str,
    pub clip: Rect,
    pub origin: Point2D,
    pub fit: f32,
    pub bezel: Color,
    pub scroll: f32,
    pub scroll_extent: f32,
    pub bottom: Option<&'a PinnedPaint>,
    pub top: Option<&'a PinnedPaint>,
}

#[derive(PartialEq)]
struct GeometryKey {
    clip: Rect,
    origin: Point2D,
    fit: f32,
    bezel: Color,
    dpi: f32,
    images: u64,
    fonts: u64,
}

#[derive(Default)]
pub(super) struct PreviewFrameRaster {
    state: Option<RasterState>,
    #[cfg(target_os = "macos")]
    browser_fonts: op_editor_core::browser_fonts::BrowserFonts,
}

struct RasterState {
    geometry: GeometryKey,
    scene: Rc<()>,
    root_id: String,
    skip_node: Option<String>,
    content: Option<RasterContent>,
}

struct RasterContent {
    guard_px: i32,
    filter_windows: Vec<Range<i32>>,
    bands: Vec<Band>,
}

struct Band {
    range: Range<i32>,
    image: skia_safe::Image,
}

impl PreviewFrameRaster {
    #[cfg(target_os = "macos")]
    pub(super) fn set_browser_fonts(
        &mut self,
        fonts: &op_editor_core::browser_fonts::BrowserFonts,
    ) {
        if !self.browser_fonts.same_snapshot(fonts) {
            self.state = None;
            self.browser_fonts = fonts.clone();
        }
    }

    pub(super) fn paint(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        session: &PreviewSession,
        input: FrameRasterInput<'_>,
    ) -> bool {
        let Some(scene) = session.static_framed_scene() else {
            self.state = None;
            return false;
        };
        let dpi = frame.dpi_scale();
        if input.scroll_extent * dpi < 1.0
            || input.bezel.a != 1.0
            || !dpi.is_finite()
            || dpi <= 0.0
            || !input.fit.is_finite()
            || input.fit <= 0.0
            || input.clip.size.min_element() <= 0.0
        {
            self.state = None;
            return false;
        }
        let geometry = GeometryKey {
            clip: input.clip,
            origin: input.origin,
            fit: input.fit,
            bezel: input.bezel,
            dpi,
            images: frame.raster_generation(),
            fonts: jian_skia::font_generation(),
        };
        let skip_node = input.bottom.map(|pin| pin.node_id.as_str());
        if !self.state.as_ref().is_some_and(|state| {
            state.geometry == geometry
                && Rc::ptr_eq(&state.scene, scene.revision)
                && state.root_id == input.root_id
                && state.skip_node.as_deref() == skip_node
        }) {
            let grid = PixelGrid::new(&input, dpi);
            let content = scene
                .page
                .children
                .iter()
                .find(|node| node.id == input.root_id)
                .and_then(|root| RasterContent::new(root, &input, &grid));
            self.state = Some(RasterState {
                geometry,
                scene: Rc::clone(scene.revision),
                root_id: input.root_id.to_owned(),
                skip_node: skip_node.map(str::to_owned),
                content,
            });
        }
        let Some(content) = self.state.as_mut().and_then(|state| state.content.as_mut()) else {
            return false;
        };
        let grid = PixelGrid::new(&input, dpi);
        if !content.fill_visible(frame, &scene, &input, &grid) {
            return false;
        }
        frame.save();
        frame.clip_rect(input.clip);
        for band in content
            .bands
            .iter()
            .filter(|b| intersects(&b.range, &grid.view))
        {
            let start = band.range.start.max(grid.view.start);
            let height = band.range.end.min(grid.view.end) - start;
            frame.draw_offscreen_band(
                &band.image,
                start - band.range.start,
                height,
                grid.rect(start - grid.view.start, height),
            );
        }
        frame.restore();
        for pin in [input.bottom, input.top].into_iter().flatten() {
            scene.paint_pin(frame, pin, input.fit);
        }
        true
    }
}

impl RasterContent {
    fn new(root: &SceneNode, input: &FrameRasterInput<'_>, grid: &PixelGrid) -> Option<Self> {
        let mut filter_regions = Vec::new();
        let (layer, backdrop) = blur_support(root, false, &mut filter_regions)?;
        let scale = input.fit * grid.dpi;
        let guard_px = ((layer + backdrop) * scale).ceil() as i32;
        let filter_windows = filter_regions
            .into_iter()
            .map(|region| match region {
                Some((bounds, is_backdrop)) => {
                    let map = |y: f32| (input.origin.y + y * input.fit) * grid.dpi - grid.y as f32;
                    let pad = if is_backdrop { guard_px } else { 2 };
                    (map(bounds.origin.y).floor() as i32).saturating_sub(pad)
                        ..(map(bounds.origin.y + bounds.size.y).ceil() as i32).saturating_add(pad)
                }
                None => i32::MIN..i32::MAX,
            })
            .collect();
        Some(Self {
            guard_px,
            filter_windows,
            bands: Vec::new(),
        })
    }

    fn guard_at(&self, boundary: i32) -> i32 {
        if self
            .filter_windows
            .iter()
            .any(|window| window.contains(&boundary))
        {
            self.guard_px
        } else {
            0
        }
    }

    fn fill_visible(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        scene: &StaticFramedScene<'_>,
        input: &FrameRasterInput<'_>,
        grid: &PixelGrid,
    ) -> bool {
        if grid.width <= 0 {
            return false;
        }
        let near = grid.view.start.saturating_sub(BAND_PX)..grid.view.end.saturating_add(BAND_PX);
        self.bands.retain(|band| intersects(&band.range, &near));
        let mut cursor = grid.view.start;
        while cursor < grid.view.end {
            if let Some(band) = self.bands.iter().find(|b| b.range.contains(&cursor)) {
                cursor = band.range.end;
                continue;
            }
            let next = self
                .bands
                .iter()
                .filter_map(|b| (b.range.start > cursor).then_some(b.range.start))
                .min()
                .unwrap_or(grid.end);
            let capture_top = cursor.saturating_sub(self.guard_at(cursor)).max(0);
            let visible_end = grid.view.end.min(next);
            // Seed a little past the first viewport so the first wheel
            // step can scroll immediately. Prefer an edge beyond a
            // nearby filter, avoiding two captures of the same blur.
            let desired_end = if cursor == 0 {
                visible_end.saturating_add(BAND_PX)
            } else {
                visible_end.max(cursor.saturating_add(BAND_PX))
            };
            let max_prefetch = desired_end.saturating_add(BAND_PX);
            let mut end = desired_end.min(next);
            while let Some(edge) = self
                .filter_windows
                .iter()
                .filter(|window| window.contains(&end) && window.end <= max_prefetch)
                .map(|window| window.end)
                .max()
            {
                if end == next {
                    break;
                }
                end = edge.min(next);
            }
            let capture_end_for = |end: i32| end.saturating_add(self.guard_at(end)).min(grid.end);
            if i64::from(grid.width) * i64::from(capture_end_for(end) - capture_top)
                > MAX_SURFACE_PIXELS
            {
                end = visible_end;
            }
            let capture_end = capture_end_for(end);
            let height = capture_end - capture_top;
            if end <= cursor || i64::from(grid.width) * i64::from(height) > MAX_SURFACE_PIXELS {
                return false;
            }
            let capture = grid.rect(capture_top, height);
            let Some(mut surface) = frame.render_offscreen_layer(capture, 0.0, |off| {
                off.fill_rect(capture, input.bezel);
                scene.paint_content(
                    off,
                    input.root_id,
                    capture,
                    input.origin,
                    input.fit,
                    input.bottom.map(|pin| pin.node_id.as_str()),
                );
            }) else {
                return false;
            };
            // Filter padding should not survive as retained texture memory.
            let crop =
                skia_safe::IRect::from_xywh(0, cursor - capture_top, grid.width, end - cursor);
            let Some(image) = surface.image_snapshot_with_bounds(crop) else {
                return false;
            };
            self.bands.push(Band {
                range: cursor..end,
                image,
            });
            cursor = end;
        }
        let pixels = self
            .bands
            .iter()
            .map(|b| i64::from(b.image.width()) * i64::from(b.image.height()))
            .sum::<i64>();
        if pixels > MAX_RETAINED_PIXELS {
            self.bands
                .retain(|band| intersects(&band.range, &grid.view));
            if self
                .bands
                .iter()
                .map(|b| i64::from(b.image.height()))
                .sum::<i64>()
                * i64::from(grid.width)
                > MAX_RETAINED_PIXELS
            {
                return false;
            }
        }
        true
    }
}

struct PixelGrid {
    x: i32,
    y: i32,
    width: i32,
    dpi: f32,
    view: Range<i32>,
    end: i32,
}

impl PixelGrid {
    fn new(input: &FrameRasterInput<'_>, dpi: f32) -> Self {
        let x = (input.clip.origin.x * dpi).floor() as i32;
        let y = (input.clip.origin.y * dpi).floor() as i32;
        let width =
            (((input.clip.origin.x + input.clip.size.x) * dpi).ceil() as i32).saturating_sub(x);
        let height =
            (((input.clip.origin.y + input.clip.size.y) * dpi).ceil() as i32).saturating_sub(y);
        let scroll = (input.scroll * dpi).round() as i32;
        let end = ((input.scroll_extent * dpi).round() as i32).saturating_add(height);
        Self {
            x,
            y,
            width,
            dpi,
            view: scroll..scroll.saturating_add(height),
            end,
        }
    }

    fn rect(&self, top: i32, height: i32) -> Rect {
        Rect::xywh(
            self.x as f32 / self.dpi,
            self.y.saturating_add(top) as f32 / self.dpi,
            self.width as f32 / self.dpi,
            height as f32 / self.dpi,
        )
    }
}

fn intersects(a: &Range<i32>, b: &Range<i32>) -> bool {
    a.start < b.end && b.start < a.end
}

/// A Gaussian support bound in document pixels. Ordinary shape shadows
/// are filtered by Skia from their own geometry. Layer blur instead needs
/// rendered descendants, and successive backdrop filters can sample one
/// another. Include their respective nested and cumulative padding.
fn blur_support(
    node: &SceneNode,
    ancestor_transform: bool,
    regions: &mut Vec<Option<(Rect, bool)>>,
) -> Option<(f32, f32)> {
    if node.hidden {
        return Some((0.0, 0.0));
    }
    if node.shader.is_some()
        || node.video.is_some()
        || node
            .effect_stack
            .iter()
            .any(|stage| stage.shader().is_some())
        || node
            .fill_layers
            .iter()
            .any(|fill| matches!(fill, SceneFillLayer::Shader { .. }))
    {
        return None;
    }
    let mut layer: f32 = 0.0;
    let mut backdrop: f32 = 0.0;
    let transformed = ancestor_transform || node.rotation.abs() > f32::EPSILON || node.flip_y;
    for child in &node.children {
        let (child_layer, child_backdrop) = blur_support(child, transformed, regions)?;
        layer = layer.max(child_layer);
        backdrop += child_backdrop;
    }
    for effect in &node.effects {
        let is_backdrop = match effect {
            Effect::Blur(effect) if effect.radius > 0.0 => {
                layer += effect.radius * 1.5;
                false
            }
            Effect::BackgroundBlur { radius } if *radius > 0.0 => {
                backdrop += radius * 1.5;
                true
            }
            _ => continue,
        };
        // Bounds already include this layer's filter support. An ancestor
        // transform can relocate it, so in that case retain full padding.
        regions.push(if ancestor_transform {
            None
        } else {
            cached_subtree_visual_bounds(node).map(|bounds| (bounds, is_backdrop))
        });
    }
    Some((layer, backdrop))
}
