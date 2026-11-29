//! Layout-resolved node payload and node-local scene helpers.

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct SceneNode {
    /// Stable node id (the `.op` schema id). Identity for hit-test /
    /// selection mapping done by the host on top of the scene.
    pub id: String,
    /// Node kind — drives per-kind paint (Frame fill, Ellipse oval,
    /// Polygon triangle, Line diagonal, Path polyline, Text run, …).
    /// `Other("icon_font")` carries a lucide glyph name in `text`.
    pub kind: NodeKind,
    /// Layout-resolved absolute doc-space rect. Already offset by the
    /// page-root's authored `(x, y)` — paint applies only the
    /// viewport transform.
    pub bounds: Rect,
    /// Precomputed aggregate subtree bounds for unbounded containers.
    /// `Rect::ZERO` means "not precomputed" so hand-built tests and
    /// helpers that mutate `children` after [`SceneNode::leaf`] keep
    /// the existing recursive behaviour. The loader fills this once,
    /// bottom up, so hot paint / hit-test paths do not repeatedly
    /// union large subtrees every frame.
    pub aggregate_bounds_cache: Rect,
    /// Opacity (0.0..=1.0) applied directly to this node's paints. The leaf
    /// fast path includes local opacity here; when this node's complete output
    /// is isolated, its local opacity moves to `composite_opacity` and this
    /// field carries only inherited direct-paint alpha. Fill / stroke /
    /// gradient / shadow colours have it baked into their alpha at scene-build;
    /// the painter applies it directly only for raster images and canonical
    /// fill stacks. 1.0 = fully opaque.
    pub opacity: f32,
    /// Local opacity applied once when this node's complete rendered output is
    /// restored from an isolation layer. `1.0` means node opacity stayed on
    /// the direct-paint fast path. Containers with translucent subtrees and
    /// nodes with a non-Normal blend mode use this field so overlapping child
    /// paints are not alpha-multiplied independently.
    pub composite_opacity: f32,
    /// Blend operation for the node's complete rendered output, including its
    /// own effects and descendants. `Normal` needs no isolation layer.
    pub blend_mode: ImageBlendMode,
    /// Rotation in radians, clockwise about the node's bounds centre.
    pub rotation: f32,
    /// Mirror horizontally around the node's aggregate-bounds centre.
    pub flip_x: bool,
    /// Mirror vertically around the node's aggregate-bounds centre.
    pub flip_y: bool,
    /// Corner radius in doc-px — honoured by Rect / Frame paint.
    pub corner_radius: f32,
    /// Per-corner radii in top-left, top-right, bottom-right,
    /// bottom-left order. `None` uses `corner_radius` uniformly.
    pub corner_radii: Option<[f32; 4]>,
    /// Whether this container clips its children to its bounds
    /// (rounded by `corner_radius`, clamped to half the height — TS
    /// flattener rule). The scene builder also sets this for root
    /// frames, which clip like artboards even without an authored
    /// `clipContent: true` (TS `document-flattener.ts` parity).
    pub clip_content: bool,
    /// Resolved fill colour. `$ref` variable fills are already
    /// resolved against the editor's variables + active theme; a
    /// gradient keeps its first stop here (parity with the current
    /// canvas, which paints the first solid colour). `None` = no fill.
    pub fill: Option<Color>,
    /// Complete canonical fill stack, ordered front-to-back. Empty means this
    /// scene came from a legacy payload and the single-fill fields apply.
    pub fill_layers: Vec<SceneFillLayer>,
    /// Fill paint mode — `Solid` / `LinearGradient` / `RadialGradient`
    /// / `Image`. The current canvas paints all of them as the solid
    /// `fill` colour; carried so a richer painter can branch later.
    pub fill_type: SceneFillType,
    /// Resolved gradient body — populated when `fill_type` is
    /// `LinearGradient` or `RadialGradient`. `fill` still holds the
    /// first stop's colour so non-gradient code paths (Polygon /
    /// Path / Ellipse / Line painters that have no gradient overload
    /// yet) keep a sensible fallback.
    pub gradient: Option<SceneGradient>,
    /// Resolved SkSL shader body — populated when `fill_type` is
    /// `Shader`. Parallel to `gradient`; `fill` still holds the
    /// fallback solid colour for painters that can't run the program.
    pub shader: Option<SceneShader>,
    /// Resolved stroke (colour + width). `$ref` stroke colours are
    /// resolved at build time. `None` = no stroke.
    pub stroke: Option<SceneStroke>,
    /// Optional dash geometry or an explicit solid path cap and join.
    pub stroke_pattern: Option<jian_widgets::stroke_pattern::StrokePattern>,
    /// Text content — `Some` for Text nodes (and the lucide glyph
    /// name for `icon_font`). `None` for non-text kinds. Styled text
    /// is flattened into this string; per-segment styling rides in
    /// `text_runs`.
    pub text: Option<String>,
    /// Per-segment style runs over `text` (byte ranges). Empty for
    /// plain (single-style) text — the painter then uses the
    /// node-level style for the whole content.
    pub text_runs: Vec<SceneTextRun>,
    /// CSS font-family stack for text nodes. Empty = renderer default.
    pub font_family: String,
    /// Text size in doc-px. `0.0` = the painter's default (13 px).
    pub font_size: f32,
    /// CSS-style font weight (100-900). `0` = default (400).
    pub font_weight: u16,
    /// Node-level italic (`fontStyle: italic`). Per-run overrides ride
    /// in `text_runs`.
    pub italic: bool,
    /// Node-level underline decoration.
    pub underline: bool,
    /// Node-level strikethrough decoration.
    pub strikethrough: bool,
    /// Line-height multiplier (`1.2` = 120%). `0.0` = renderer default.
    pub line_height: f32,
    /// Extra tracking in doc-px between glyphs.
    pub letter_spacing: f32,
    /// Horizontal text alignment inside `bounds`.
    pub text_align: SceneTextAlign,
    /// Vertical text alignment inside `bounds`.
    pub text_vertical_align: SceneTextVerticalAlign,
    /// Whether the painter wraps the text to `bounds.size.x`.
    pub text_wrap: bool,
    /// Polyline / path geometry in absolute doc-space coords —
    /// populated for `Path` (and any kind the painter walks as
    /// points). Empty otherwise.
    pub points: Vec<Point2D>,
    /// Bezier anchors for `Path` nodes — parallel to `points` but
    /// carrying the editable control handles + point type. Empty for
    /// non-Path kinds.
    pub path_anchors: Vec<SceneAnchor>,
    /// Whether a `Path` node is closed (last anchor links to first).
    pub path_closed: bool,
    /// Legacy mask marker retained while older payloads/documents migrate to
    /// `mask_type`.
    pub is_mask: bool,
    /// Pixel operation this node applies to front-layer siblings. Valid for
    /// every node kind; an ALPHA/LUMINANCE container renders its whole subtree
    /// into the deferred mask-source layer.
    pub mask_type: Option<MaskType>,
    /// Whether SVG path fills use the even-odd winding rule.
    pub even_odd_fill: bool,
    /// Preserved SVG path data for imported Path nodes. Coordinates
    /// are local doc-px relative to `bounds.origin`.
    pub svg_path: Option<String>,
    /// Prepared hit contours for a preserved SVG path. Normalized to its
    /// tight source bounds so layout moves and resizes do not stale the hit.
    pub svg_hit_contours: Option<Arc<[crate::layout_scene_hit::SvgHitContour]>>,
    /// Ellipse arc start angle in degrees. `None` = full ellipse.
    pub arc_start_angle: Option<f32>,
    /// Ellipse arc sweep angle in degrees. `None` = full ellipse.
    pub arc_sweep_angle: Option<f32>,
    /// Ellipse donut-hole radius (0.0..=1.0 fraction). `None` / 0 =
    /// solid.
    pub arc_inner_radius: Option<f32>,
    /// Polygon side count. `3` is the canonical triangle default.
    pub polygon_sides: u32,
    /// Image source for nodes that paint a bitmap (`PenNode::Image`).
    /// Carries the canonical schema's `src` field verbatim — usually
    /// a `data:image/...;base64,...` URL produced by the host's file
    /// picker, or a plain file path / remote URL on documents that
    /// reference external media. `None` for non-image nodes. Shared
    /// (`Arc`) — an image-heavy document holds multi-MB payloads
    /// referenced by many nodes, and the scene is rebuilt on every
    /// document change; owning a `String` here made each rebuild
    /// memcpy the entire image set.
    pub image_src: Option<std::sync::Arc<str>>,
    /// Optional video source and playback policy for an image poster.
    pub video: Option<SceneVideo>,
    /// Stable content hash for `image_src`. The canvas painter uses it
    /// as a per-frame cache key without hashing large data URLs again.
    pub image_src_id: u64,
    /// How `image_src` is placed into `bounds`.
    pub image_fit: SceneImageFit,
    /// How an image node composites with the already-painted backdrop.
    /// `Normal` retains the historical source-over behaviour.
    pub image_blend_mode: ImageBlendMode,
    /// Figma image-fill affine transform in normalized UV coordinates.
    /// `[m00, m01, m02, m10, m11, m12]` maps a node-local unit point
    /// `(x, y)` to image UV as `(m00*x + m01*y + m02,
    /// m10*x + m11*y + m12)`. `None` keeps the placement-mode default.
    pub image_transform: Option<[f32; 6]>,
    /// Authored source dimensions used to keep TILE frequency stable when the
    /// backend holds a downsampled raster. Invalid/absent values use the raster.
    pub image_original_size: Option<[f32; 2]>,
    /// Positive scale applied to source bitmap dimensions in TILE mode.
    /// Legacy scenes and non-tile images retain the neutral 1.0 value.
    pub image_tile_scale: f32,
    /// Per-image colour adjustments from the image-fill editor.
    pub image_adjustments: ImageAdjustments,
    /// Drop-shadow / effects painted behind the node's fill.
    pub effects: Vec<Effect>,
    pub effect_stack: Vec<SceneEffectStage>,
    /// The subtree needs a clean, sampleable scene backdrop. Baked by the
    /// scene builder so large ordinary scenes need no extra tree walks.
    pub needs_shader_backdrop: bool,
    /// The subtree uses a textured fill or an ordered shader effect.
    pub uses_shader_textures: bool,
    /// Whether the node (and its subtree) is hidden — the painter
    /// skips hidden nodes entirely.
    pub hidden: bool,
    /// Whether the node is locked. Paint ignores this; the host's
    /// canvas hit-test reads it so a locked node's body opts out of
    /// selection while its children stay hittable (parity with the
    /// `Document`-bound `hit_test_walk`).
    pub locked: bool,
    /// Composite-widget descriptor for the interactive node family
    /// (switch / checkbox / slider / progress / select / radio_group /
    /// text_input / text_area / number_input / tabs). When set, the
    /// design-surface painter draws a recognizable static visual
    /// (track + knob, box + check, chevron, bar, …) instead of the
    /// bare degraded rect / text. `None` for ordinary shapes.
    pub widget: Option<SceneWidget>,
    /// Child render nodes, in paint order.
    pub children: Vec<SceneNode>,
}

impl SceneNode {
    /// Children that participate in paint **and** hit-test.
    ///
    /// `tabs` is the only first-class widget whose children are alternative
    /// panels rather than ordinary descendants (`tabs[i]` maps to
    /// `children[i]`), and a tabs frame compiles to a single-cell grid where
    /// every panel overlaps the others. Painter and hit-test must therefore
    /// share this one rule: without it, clicking visible content on the second
    /// tab selects the first tab's panel, which was never drawn.
    pub fn visible_children(&self) -> &[SceneNode] {
        let Some(widget) = self.widget.as_ref().filter(|widget| widget.kind == "tabs") else {
            return &self.children;
        };
        self.children
            .get(widget.active_tab_index())
            .map(std::slice::from_ref)
            .unwrap_or_default()
    }

    /// Depth-first search for the node with `id` in this subtree
    /// (self included). Mirrors `SceneNode::find`.
    pub fn find(&self, id: &str) -> Option<&SceneNode> {
        #[cfg(any(test, feature = "test-support"))]
        record_find_visit();

        if self.id == id {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find(id) {
                return Some(found);
            }
        }
        None
    }

    pub(super) fn translate_subtree(&mut self, dx: f32, dy: f32) {
        self.bounds.origin.x += dx;
        self.bounds.origin.y += dy;
        if rect_has_extent(self.aggregate_bounds_cache) {
            self.aggregate_bounds_cache.origin.x += dx;
            self.aggregate_bounds_cache.origin.y += dy;
        }
        for point in &mut self.points {
            point.x += dx;
            point.y += dy;
        }
        for anchor in &mut self.path_anchors {
            anchor.pos.x += dx;
            anchor.pos.y += dy;
            if let Some(handle) = anchor.handle_in.as_mut() {
                handle.x += dx;
                handle.y += dy;
            }
            if let Some(handle) = anchor.handle_out.as_mut() {
                handle.x += dx;
                handle.y += dy;
            }
        }
        for child in &mut self.children {
            child.translate_subtree(dx, dy);
        }
    }

    /// Resolved bounds for selection / rotation-pivot math: the node's
    /// own `bounds` when it is bounded, otherwise a loader-precomputed
    /// subtree rect when available, otherwise the union of children's
    /// aggregate bounds for hand-built scenes.
    pub fn aggregate_bounds(&self) -> Rect {
        if rect_has_extent(self.bounds) {
            return self.bounds;
        }
        if rect_has_extent(self.aggregate_bounds_cache) {
            return self.aggregate_bounds_cache;
        }
        Self::compute_aggregate_bounds(self.bounds, &self.children)
    }

    /// Compute the aggregate subtree rect from resolved own bounds and
    /// children. Used by the loader during scene construction and by
    /// [`aggregate_bounds`](Self::aggregate_bounds) as the uncached
    /// fallback for hand-built test scenes.
    pub fn compute_aggregate_bounds(bounds: Rect, children: &[SceneNode]) -> Rect {
        if rect_has_extent(bounds) {
            return bounds;
        }
        let mut iter = children
            .iter()
            .map(SceneNode::aggregate_bounds)
            .filter(|r| rect_has_extent(*r));
        let Some(first) = iter.next() else {
            return Rect::ZERO;
        };
        let (mut min_x, mut min_y) = (first.origin.x, first.origin.y);
        let (mut max_x, mut max_y) = (first.origin.x + first.size.x, first.origin.y + first.size.y);
        for r in iter {
            min_x = min_x.min(r.origin.x);
            min_y = min_y.min(r.origin.y);
            max_x = max_x.max(r.origin.x + r.size.x);
            max_y = max_y.max(r.origin.y + r.size.y);
        }
        Rect::xywh(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    /// Construct a leaf render node with all paint fields cleared.
    /// Builders set `bounds` / `fill` / `text` / … after.
    pub fn leaf(id: impl Into<String>, kind: NodeKind) -> Self {
        Self {
            id: id.into(),
            kind,
            bounds: Rect::ZERO,
            aggregate_bounds_cache: Rect::ZERO,
            opacity: 1.0,
            composite_opacity: 1.0,
            blend_mode: ImageBlendMode::Normal,
            rotation: 0.0,
            flip_x: false,
            flip_y: false,
            corner_radius: 0.0,
            corner_radii: None,
            clip_content: false,
            fill: None,
            fill_layers: Vec::new(),
            fill_type: SceneFillType::Solid,
            gradient: None,
            shader: None,
            stroke: None,
            stroke_pattern: None,
            text: None,
            text_runs: Vec::new(),
            font_family: String::new(),
            font_size: 0.0,
            font_weight: 0,
            italic: false,
            underline: false,
            strikethrough: false,
            line_height: 0.0,
            letter_spacing: 0.0,
            text_align: SceneTextAlign::Left,
            text_vertical_align: SceneTextVerticalAlign::Top,
            text_wrap: false,
            points: Vec::new(),
            path_anchors: Vec::new(),
            path_closed: false,
            is_mask: false,
            mask_type: None,
            even_odd_fill: false,
            svg_path: None,
            svg_hit_contours: None,
            arc_start_angle: None,
            arc_sweep_angle: None,
            arc_inner_radius: None,
            polygon_sides: 3,
            image_src: None,
            video: None,
            image_src_id: 0,
            image_fit: SceneImageFit::Fill,
            image_blend_mode: ImageBlendMode::Normal,
            image_transform: None,
            image_original_size: None,
            image_tile_scale: 1.0,
            image_adjustments: ImageAdjustments::default(),
            effects: Vec::new(),
            effect_stack: Vec::new(),
            needs_shader_backdrop: false,
            uses_shader_textures: false,
            hidden: false,
            locked: false,
            widget: None,
            children: Vec::new(),
        }
    }
}

/// Resolved stroke descriptor — colour already `$ref`-resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneStroke {
    pub color: Color,
    pub width: f32,
    /// Optional per-side stroke widths in `[top, right, bottom, left]`
    /// order. `None` means the uniform `width` applies to every side.
    pub sides: Option<[f32; 4]>,
    /// Where the stroke band sits relative to the node edge. Figma's
    /// default is INSIDE; painters that only stroke centered adjust
    /// the rect by half a width per [`SceneStrokeAlign`].
    pub align: SceneStrokeAlign,
}

/// Stroke band placement relative to the node edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SceneStrokeAlign {
    Inside,
    #[default]
    Center,
    Outside,
}

/// Fill paint mode for a [`SceneNode`]. Mirrors
/// `op_editor_core::FillType`; kept as its own enum so the scene
/// type does not re-export an editor-model enum that may diverge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SceneFillType {
    #[default]
    Solid,
    LinearGradient,
    RadialGradient,
    MeshGradient,
    Shader,
    Image,
}

/// Image placement mode carried by a [`SceneNode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SceneImageFit {
    #[default]
    Fill,
    Fit,
    Crop,
    Tile,
    Stretch,
}
