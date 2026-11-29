//! `LayoutScene` — a paint-only, layout-resolved render scene.
//!
//! This is the migration target for `CanvasViewport`: a tree of
//! resolved render nodes that a painter can walk and reproduce the
//! current canvas pixel-for-pixel, WITHOUT depending on the editor's
//! `Document` (which mixes in selection / chat / history / UI state).
//!
//! Distinctions from `op_editor_core::EditorState`:
//!
//! - **No editor state.** `LayoutScene` carries no `selected`,
//!   `tool`, `viewport`, `chat`, `history`, `components`, `ui`. The
//!   selection overlay + grid + viewport transform are the host
//!   painter's concern, layered on top of the scene.
//! - **Layout-resolved geometry.** Every [`SceneNode::bounds`] is the
//!   absolute doc-space AABB produced by jian's taffy `LayoutEngine` —
//!   NOT the authored `(x, y, w, h)`. A future painter draws straight
//!   from `bounds` with no second layout pass.
//! - **Fills are concrete.** Variable `$ref` fills / strokes are
//!   resolved against the editor's variables + active theme at build
//!   time, so [`SceneNode::fill`] is always a final paintable colour.
//!
//! The builder lives in `op-pen-loader`
//! (`editor_state_to_layout_scene`); nothing consumes `LayoutScene`
//! yet — `CanvasViewport` is flipped onto it in a later step.
//!
//! wasm32-clean: only `crate::{Color, Point2D, Rect}` + the scene's
//! own paint enums (`NodeKind` / `Effect`). The web host builds
//! scenes too.

pub use crate::layout_scene_fill::SceneFillLayer;
pub use crate::linear_box_gradient::LinearBoxGradient;
pub use crate::radial_box_gradient::RadialBoxGradient;
use crate::scene_geometry::rect_has_extent;
pub use crate::scene_geometry::{regular_polygon_points, stable_image_source_id};
pub use jian_ops_schema::node::MaskType;
use jian_widgets::{Color, ImageAdjustments, ImageBlendMode, ImageDrawMode, Point2D, Rect};
#[cfg(any(test, feature = "test-support"))]
use std::cell::Cell;
use std::sync::Arc;

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static FIND_VISIT_COUNT: Cell<usize> = const { Cell::new(0) };
}

#[cfg(any(test, feature = "test-support"))]
pub fn reset_find_visit_count() {
    FIND_VISIT_COUNT.with(|count| count.set(0));
}

#[cfg(any(test, feature = "test-support"))]
pub fn find_visit_count() -> usize {
    FIND_VISIT_COUNT.with(Cell::get)
}

#[cfg(any(test, feature = "test-support"))]
fn record_find_visit() {
    FIND_VISIT_COUNT.with(|count| count.set(count.get() + 1));
}

/// Node kinds the canvas painter draws. `Other` round-trips unknown
/// kinds so an unfamiliar serialized node never errors the painter.
///
/// This is a paint-time scene enum — it lives with [`LayoutScene`]
/// because the resolved render tree is its only consumer. It is
/// deliberately NOT the canonical `jian_ops_schema` node model; the
/// scene builder maps `PenNode` variants onto it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    Frame,
    Group,
    Rect,
    Ellipse,
    Polygon,
    Line,
    /// Pen-tool polyline. Geometry in `SceneNode.points`.
    Path,
    Text,
    Other(String),
}

impl NodeKind {
    /// Human-facing label for LayerPanel + PropertyPanel.
    pub fn label(&self) -> &str {
        match self {
            NodeKind::Frame => "Frame",
            NodeKind::Group => "Group",
            NodeKind::Rect => "Rect",
            NodeKind::Ellipse => "Ellipse",
            NodeKind::Polygon => "Polygon",
            NodeKind::Line => "Line",
            NodeKind::Path => "Path",
            NodeKind::Text => "Text",
            NodeKind::Other(s) => s.as_str(),
        }
    }
}

/// Shadow effect — offset + blur + colour, doc-px units. Mirrors the
/// TS `PenEffect` shadow variant (`offsetX` / `offsetY` / `blur` /
/// `color` / `inner`). An outer shadow paints behind the node's fill;
/// an `inner` shadow paints inset, clipped to the node silhouette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropShadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur: f32,
    pub color: Color,
    /// Blend the shadow alone with the pixels beneath it, not the node fill.
    pub blend_mode: ImageBlendMode,
    /// `true` = inset (inner) shadow; `false` = outer drop shadow.
    pub inner: bool,
}

/// One resolved gradient stop — offset 0.0..=1.0 plus the stop's
/// concrete colour (already hex-parsed and `$ref`-resolved by the
/// scene builder).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneGradientStop {
    pub offset: f32,
    pub color: Color,
}

/// A paintable gradient — either linear (canonical `.op` angle in
/// degrees, where 0° = bottom→top, 90° = left→right, 180° = top→bottom
/// — i.e. CSS `to-top` convention; the renderer subtracts 90° before
/// projecting endpoints) or radial (centre + radius as 0.0..=1.0
/// fractions of the node's bounds, with radius scaled against
/// `max(w, h)` for parity with the TS `pen-renderer`). Carries the
/// per-fill `opacity` so the painter can fold it into every stop's
/// alpha without mutating the stops themselves.
#[derive(Debug, Clone, PartialEq)]
pub enum SceneGradient {
    Linear {
        /// Canonical `.op` angle (degrees, 0° = bottom→top).
        angle_deg: f32,
        opacity: f32,
        stops: Vec<SceneGradientStop>,
    },
    /// Authored normalized geometry. The projection is evaluated in box
    /// space even when the actual shape is not square.
    BoxLinear {
        ramp: LinearBoxGradient,
        opacity: f32,
        stops: Vec<SceneGradientStop>,
    },
    Radial {
        /// Centre x as a 0.0..=1.0 fraction of bounds width (0.5 = centre).
        cx: f32,
        /// Centre y as a 0.0..=1.0 fraction of bounds height.
        cy: f32,
        /// Outer radius as a 0.0..=1.0 fraction of `max(w, h)` — matches
        /// `pen-renderer/src/node-renderer.ts::node_renderer` so `.op`
        /// files import / export at the same radial size as the TS app.
        radius: f32,
        opacity: f32,
        stops: Vec<SceneGradientStop>,
    },
    /// A placed radial field. Unlike the legacy Radial variant this
    /// can have independent, rotated or skewed radius vectors.
    BoxRadial {
        ramp: RadialBoxGradient,
        opacity: f32,
        stops: Vec<SceneGradientStop>,
    },
    /// Uniform-grid mesh gradient (v1). `colors` is a row-major
    /// `rows`×`cols` lattice (length == `rows * cols`); vertex `(r, c)`
    /// lives at `colors[r * cols + c]` and Gouraud-interpolates across
    /// the node's bounds.
    Mesh {
        rows: u32,
        cols: u32,
        colors: Vec<Color>,
        opacity: f32,
    },
}

/// One resolved SkSL shader uniform — a name plus a concrete float
/// vector (length 1 = float, 2/3/4 = vec2/3/4). A `color`-typed uniform
/// has already been expanded into a 4-float premultiplied-RGBA `vec4` by
/// the loader, so the painter binds it directly.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneShaderUniform {
    pub name: String,
    pub values: Vec<f32>,
}

/// Resolved SkSL for a fill or effect. Skia and CanvasKit compile the raw
/// source through `RuntimeEffect`. Unsupported fill painters use the solid
/// fallback. `opacity` folds into the paint alpha.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneShader {
    /// Timeline-owned time. Absent uses the live host or export clock.
    pub sample_time: Option<f32>,
    pub sksl: String,
    pub uniforms: Vec<SceneShaderUniform>,
    /// Authored samplers only, in relative declaration order. Asset and
    /// backdrop discovery use this view. Binding uses `child_slots()`.
    pub textures: Vec<SceneShaderTexture>,
    /// Paint-time producers, ordered by position in the full child list.
    pub generated_textures: Vec<SceneGeneratedShaderTexture>,
    pub opacity: f32,
    /// Visible solid colour painted when the backend can't run the
    /// program (first `color` uniform, else mid-gray).
    pub fallback: Color,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneShaderTexture {
    pub name: String,
    pub input: jian_ops_schema::style::ShaderTexture,
    /// Nonzero stable content id for an image source.
    pub image_id: u64,
}

/// Automatic field sources have no authored texture URL or image-cache ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedShaderInput {
    /// The fill's own vector geometry, independent of the node's ink.
    GeometrySdf,
    /// The composited target subtree's alpha before the receiving effect.
    SubtreeSdf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneGeneratedShaderTexture {
    /// Zero-based SkSL child position, counting authored children too.
    pub position: usize,
    pub name: String,
    pub input: GeneratedShaderInput,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SceneShaderChild<'a> {
    Authored(&'a SceneShaderTexture),
    Generated(&'a SceneGeneratedShaderTexture),
}

impl SceneShader {
    pub fn has_children(&self) -> bool {
        !self.textures.is_empty() || !self.generated_textures.is_empty()
    }

    /// Iterate both input kinds in SkSL declaration order.
    pub fn child_slots(&self) -> impl Iterator<Item = SceneShaderChild<'_>> {
        let mut authored = self.textures.iter();
        let mut generated = self.generated_textures.iter().peekable();
        (0..self.textures.len() + self.generated_textures.len()).filter_map(move |position| {
            if generated
                .peek()
                .is_some_and(|child| child.position <= position)
            {
                generated.next().map(SceneShaderChild::Generated)
            } else {
                authored
                    .next()
                    .map(SceneShaderChild::Authored)
                    .or_else(|| generated.next().map(SceneShaderChild::Generated))
            }
        })
    }
}

/// One stage in the authored execution order of a shader-enabled node.
/// Documents without an enabled shader keep the legacy `effects` path.
#[derive(Debug, Clone, PartialEq)]
pub enum SceneEffectStage {
    Ordinary(Effect),
    /// A native SkSL stage in the editor's ordered effect stack.
    Shader(SceneShader),
    /// A Pen GLSL stage with a binding-relative content capture cut.
    PenShader(SceneShader),
}

impl SceneEffectStage {
    pub fn shader(&self) -> Option<&SceneShader> {
        match self {
            Self::Shader(shader) | Self::PenShader(shader) => Some(shader),
            Self::Ordinary(_) => None,
        }
    }

    pub fn shader_mut(&mut self) -> Option<&mut SceneShader> {
        match self {
            Self::Shader(shader) | Self::PenShader(shader) => Some(shader),
            Self::Ordinary(_) => None,
        }
    }

    pub fn reads_backdrop(&self) -> bool {
        match self {
            Self::Shader(shader) | Self::PenShader(shader) => shader
                .textures
                .iter()
                .any(|t| matches!(t.input, jian_ops_schema::style::ShaderTexture::Backdrop)),
            Self::Ordinary(Effect::BackgroundBlur { .. }) => true,
            Self::Ordinary(Effect::DropShadow(shadow)) => {
                !shadow.inner && shadow.blend_mode != ImageBlendMode::Normal
            }
            Self::Ordinary(_) => false,
        }
    }
}

/// Gaussian layer blur — blurs the node's own rendered content
/// (`LayerBlur`, Figma's "Layer blur"). `radius` is the CSS-style
/// blur radius in doc px; the painter converts it to a Skia sigma
/// (`radius / 2`) and applies it as a save-layer image filter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlurEffect {
    pub radius: f32,
}

/// A visual effect painted with a [`SceneNode`]. Ships drop shadow
/// plus a Gaussian layer blur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    DropShadow(DropShadow),
    /// Blur the node's own content (Figma "Layer blur").
    Blur(BlurEffect),
    /// Blur the already-painted backdrop within the node silhouette.
    BackgroundBlur {
        radius: f32,
    },
}

/// A paint-only, layout-resolved render scene.
///
/// Built from an `op_editor_core::EditorState` by running jian's flex
/// layout pass and resolving variable `$ref` colours. Carries the
/// multi-page structure the canvas lays out plus, per page, the
/// resolved render-node tree.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutScene {
    /// Pages, in document order. The canvas paints one page at a time
    /// (`active_page_index`), but every page is resolved so page
    /// switches don't need a rebuild.
    pub pages: Vec<ScenePage>,
    /// Index into `pages` of the page the editor currently shows.
    /// Clamped into range by the builder.
    pub active_page_index: usize,
}

impl LayoutScene {
    /// The page the editor currently shows, or `None` when the scene
    /// has no pages.
    pub fn active_page(&self) -> Option<&ScenePage> {
        self.pages.get(self.active_page_index)
    }

    /// Union AABB of every top-level node's paint-visible bounds on the active
    /// page. Open containers include descendant overflow; clipping containers
    /// stop at their authored bounds. This is the extent a "zoom to fit"
    /// frames. `None` when the page is empty (nothing to fit).
    pub fn content_bounds(&self) -> Option<Rect> {
        let page = self.active_page()?;
        let mut acc: Option<Rect> = None;
        for child in &page.children {
            let b = child.visual_bounds();
            if b.size.x <= 0.0 && b.size.y <= 0.0 {
                continue;
            }
            acc = Some(match acc {
                None => b,
                Some(a) => {
                    let min_x = a.origin.x.min(b.origin.x);
                    let min_y = a.origin.y.min(b.origin.y);
                    let max_x = (a.origin.x + a.size.x).max(b.origin.x + b.size.x);
                    let max_y = (a.origin.y + a.size.y).max(b.origin.y + b.size.y);
                    Rect {
                        origin: Point2D::new(min_x, min_y),
                        size: Point2D::new(max_x - min_x, max_y - min_y),
                    }
                }
            });
        }
        acc
    }

    /// Translate selected render subtrees in-place without rebuilding the
    /// full layout scene. Used by live node drags: the canonical
    /// `EditorState` is still updated first, but simple absolute moves can
    /// keep paint in sync by patching the current scene until release-time
    /// layout reconciliation.
    pub fn translate_nodes(&mut self, ids: &[String], dx: f32, dy: f32) -> bool {
        if ids.is_empty() || (dx == 0.0 && dy == 0.0) {
            return false;
        }
        let Some(page) = self.pages.get_mut(self.active_page_index) else {
            return false;
        };
        page.translate_nodes(ids, dx, dy)
    }

    /// Repaint matched render nodes' resolved fill in-place without a
    /// layout rebuild. Live colour-picker drags update the canonical
    /// `EditorState` fill first, but a solid-colour change touches no
    /// layout, so the scene stays in sync by patching the resolved fill
    /// until release-time reconciliation. `color`'s alpha is scaled by
    /// each node's direct paint opacity to match scene-build; any isolated
    /// group alpha remains on `composite_opacity`. Returns whether any node
    /// matched.
    pub fn set_node_fill(&mut self, ids: &[String], color: Color) -> bool {
        if ids.is_empty() {
            return false;
        }
        let Some(page) = self.pages.get_mut(self.active_page_index) else {
            return false;
        };
        set_matching_node_fill(&mut page.children, ids, color)
    }

    /// Repaint matched render nodes' stroke colour in-place (see
    /// [`Self::set_node_fill`]). Only patches nodes that already carry a
    /// resolved stroke — adding a brand-new stroke needs the full rebuild
    /// (its width is not known here), so those nodes do not count as
    /// patched and the caller falls back to a layout pass.
    pub fn set_node_stroke_color(&mut self, ids: &[String], color: Color) -> bool {
        if ids.is_empty() {
            return false;
        }
        let Some(page) = self.pages.get_mut(self.active_page_index) else {
            return false;
        };
        set_matching_node_stroke(&mut page.children, ids, color)
    }
}

impl ScenePage {
    /// Depth-first search for the node with `id` anywhere in this
    /// page's render tree. Mirrors `ScenePage::find` so the
    /// selection-overlay + pen-rubber-band painters can map an editor
    /// selection id onto the resolved scene node.
    pub fn find(&self, id: &str) -> Option<&SceneNode> {
        for child in &self.children {
            if let Some(found) = child.find(id) {
                return Some(found);
            }
        }
        None
    }

    fn translate_nodes(&mut self, ids: &[String], dx: f32, dy: f32) -> bool {
        translate_matching_nodes(&mut self.children, ids, dx, dy)
    }
}

fn translate_matching_nodes(nodes: &mut [SceneNode], ids: &[String], dx: f32, dy: f32) -> bool {
    let mut changed = false;
    for node in nodes {
        if ids.iter().any(|id| id == &node.id) {
            node.translate_subtree(dx, dy);
            changed = true;
        } else if translate_matching_nodes(&mut node.children, ids, dx, dy) {
            changed = true;
        }
    }
    changed
}

fn set_matching_node_fill(nodes: &mut [SceneNode], ids: &[String], color: Color) -> bool {
    let mut changed = false;
    for node in nodes {
        if ids.iter().any(|id| id == &node.id) {
            let baked_color = bake_node_alpha(color, node.opacity);
            // Legacy scenes only have `fill`. A layered scene can take the
            // cheap paint patch when its primary layer is solid; richer
            // primary paints must fall back to a canonical scene rebuild.
            // Layer colours stay authored: the layered painter applies node
            // opacity once to the assembled background stack.
            let layer_patched = node.fill_layers.is_empty()
                || node
                    .fill_layers
                    .first_mut()
                    .is_some_and(|layer| layer.set_solid_color(color));
            if layer_patched {
                node.fill = Some(baked_color);
                changed = true;
            }
        } else if set_matching_node_fill(&mut node.children, ids, color) {
            changed = true;
        }
    }
    changed
}

fn set_matching_node_stroke(nodes: &mut [SceneNode], ids: &[String], color: Color) -> bool {
    let mut changed = false;
    for node in nodes {
        if ids.iter().any(|id| id == &node.id) {
            // Only an existing resolved stroke can be repainted in place;
            // a fresh stroke would need a width the scene patch lacks, so
            // that case is left for the caller's rebuild fallback.
            if let Some(stroke) = node.stroke.as_mut() {
                stroke.color = bake_node_alpha(color, node.opacity);
                changed = true;
            }
        } else if set_matching_node_stroke(&mut node.children, ids, color) {
            changed = true;
        }
    }
    changed
}

/// Scale `color`'s alpha by a node's direct paint opacity so an in-place
/// paint patch matches what scene-build would have produced. Isolated group
/// alpha lives on `SceneNode::composite_opacity` and must not be folded in a
/// second time. Opaque fast-path when the direct paint is fully opaque.
fn bake_node_alpha(color: Color, opacity: f32) -> Color {
    if opacity >= 1.0 {
        return color;
    }
    Color {
        a: color.a * opacity.clamp(0.0, 1.0),
        ..color
    }
}

/// One resolved page — an artboard / page id + name + the top-level
/// resolved render nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct ScenePage {
    /// Page id (the `.op` page id, or `"page-1"` for the single-page
    /// fallback). Identity only — the painter does not key off it.
    pub id: String,
    /// Page name — surfaced by the layer panel, not painted on canvas.
    pub name: String,
    /// Top-level resolved render nodes for this page.
    pub children: Vec<SceneNode>,
}

/// A resolved render node — everything the canvas painter reads to
/// draw one node, with geometry already baked by the layout pass and
/// fills already resolved to concrete colours.
///
/// Mirrors the fields `CanvasViewport`'s painter reads off
/// `SceneNode` today (`kind`, `bounds`, `fill`, `stroke`,
/// `rotation`, `corner_radius`, `text`, `font_size`, `font_weight`,
/// `text_wrap`, `points`, `effects`, `children`, `hidden`) so a
/// painter over `LayoutScene` can reproduce the current canvas
/// pixel-for-pixel.
/// How a path anchor's two control handles relate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenePointType {
    /// Handles independent; no smoothing across the anchor.
    Corner,
    /// Handles collinear + equal length.
    Mirrored,
    /// Handles move freely + independently.
    Independent,
}

/// A path bezier anchor resolved into absolute doc coords — the
/// anchor point plus its (optional) incoming / outgoing control
/// handles. Handle positions are absolute, not anchor-relative.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneAnchor {
    pub pos: Point2D,
    pub handle_in: Option<Point2D>,
    pub handle_out: Option<Point2D>,
    pub point_type: ScenePointType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneTextAlign {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneTextVerticalAlign {
    Top,
    Middle,
    Bottom,
}

/// One styled run of a Text node's flattened content — a byte range
/// into [`SceneNode::text`] plus the per-segment style overrides the
/// canonical schema's `TextContent::Styled` segments carry. Inherited
/// (unset) attributes use the sentinel conventions of the node-level
/// fields (`0.0` font size / `0` weight / `None` fill = inherit).
///
/// Runs exist ALONGSIDE the flat string: line wrapping, the text
/// editor, and hit-testing all stay on the flat text; the painter maps
/// each wrapped line back onto run byte ranges so painted slices carry
/// their segment's style. A wrapped line that splits mid-segment keeps
/// per-slice styling exact; only the WRAP POSITION itself is computed
/// with node-level metrics (documented v1 approximation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneTextRun {
    /// Inclusive start byte offset into the node's flat `text`.
    pub start: usize,
    /// Exclusive end byte offset into the node's flat `text`.
    pub end: usize,
    /// Per-run font size in doc-px. `0.0` = inherit the node's.
    pub font_size: f32,
    /// Per-run CSS-style weight (100-900). `0` = inherit the node's.
    pub font_weight: u16,
    /// Per-run fill colour. `None` = inherit the node's resolved fill.
    pub fill: Option<Color>,
    /// Render this run with an italic (slanted) face.
    pub italic: bool,
    /// Stroke an underline beneath this run's painted slices.
    pub underline: bool,
    /// Stroke a strikethrough across this run's painted slices.
    pub strikethrough: bool,
}

/// Video playback metadata carried by an image poster in the render scene.
/// The scene paints only the poster; HTML export consumes the playback fields.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneVideo {
    pub src: Arc<str>,
    pub autoplay: bool,
    pub r#loop: bool,
    pub muted: bool,
    pub hold_last_frame: bool,
    pub click_to_replay: bool,
}

#[path = "layout_scene_node.rs"]
mod scene_node;
pub use scene_node::{SceneFillType, SceneImageFit, SceneNode, SceneStroke, SceneStrokeAlign};

/// Static composite-widget props carried on a [`SceneNode`]. Mirrors
/// `op_pen_loader::WidgetPayload`; the canvas painter reads it to draw
/// the non-interactive design-time visual that matches the widget's
/// preview-mode rendering (jian-core's `emit_widget_visual`). Numeric
/// sentinels fall back to the runtime defaults (`min=0`, `max=100`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneWidget {
    /// Widget family tag (`switch` / `checkbox` / `slider` / `progress`
    /// / `select` / `radio_group` / `text_input` / `text_area` /
    /// `number_input` / `tabs`).
    pub kind: String,
    /// On/off state for switch / checkbox.
    pub checked: Option<bool>,
    /// Preview-runtime switch tween: `0` = off look, `1` = on look.
    /// `None` paints from [`Self::checked`]. Not an authored field.
    pub toggle_progress: Option<f32>,
    /// Numeric value for slider / progress / number_input.
    pub value_num: Option<f32>,
    /// Progress has no determinate value and paints its unknown-progress frame.
    pub indeterminate: bool,
    /// String value for select / radio_group / tabs / text inputs.
    pub value_str: Option<String>,
    /// Placeholder text for inputs / select.
    pub placeholder: Option<String>,
    /// Leading / trailing lucide glyph for input widgets (Phase 1). The
    /// painter draws the icon and insets the text/caret past it.
    pub leading_icon: Option<String>,
    pub trailing_icon: Option<String>,
    /// Adjacent label (checkbox).
    pub label: Option<String>,
    /// Page-text colour for labels painted beside the control (checkbox /
    /// radio): the document's `--foreground` resolved for the active theme
    /// at scene-build time. `None` lets the shared widget colour policy
    /// derive a readable neutral instead.
    pub label_foreground: Option<Color>,
    /// Range minimum (slider / number_input). `None` = 0.
    pub min: Option<f32>,
    /// Range maximum (slider / progress / number_input). `None` = 100.
    pub max: Option<f32>,
    /// Range step. `None` = 1.
    pub step: Option<f32>,
    /// The source explicitly authored `cornerRadius`, including square `0`.
    /// False lets legacy controls retain their intrinsic rounded geometry.
    pub corner_radius_authored: bool,
    /// `(value, label)` rows for select / radio_group / tabs.
    pub options: Vec<SceneWidgetOption>,
}

/// One `value` + `label` option for select / radio_group / tabs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneWidgetOption {
    pub value: String,
    pub label: String,
}

impl SceneWidget {
    /// Resolve the active tab option by authored/live value. Missing or
    /// stale values deterministically fall back to the first tab/panel,
    /// mirroring jian-core's `render::scene::active_tab_index`.
    pub fn active_tab_index(&self) -> usize {
        self.value_str
            .as_deref()
            .and_then(|value| self.options.iter().position(|tab| tab.value == value))
            .unwrap_or(0)
    }
}

impl SceneImageFit {
    pub fn to_draw_mode(self) -> ImageDrawMode {
        match self {
            Self::Fill => ImageDrawMode::Fill,
            Self::Fit => ImageDrawMode::Fit,
            Self::Crop => ImageDrawMode::Crop,
            Self::Tile => ImageDrawMode::Tile,
            Self::Stretch => ImageDrawMode::Stretch,
        }
    }
}

#[cfg(test)]
#[path = "layout_scene_unit_tests.rs"]
mod tests;
