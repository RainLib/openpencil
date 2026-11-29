//! Local Goodies presets. Samples go through the same scene and RuntimeEffect
//! path as an authored fill, but never create a node in the edited document.

use std::{cell::LazyCell, collections::BTreeMap};

use jian_ops_schema::{
    node::PenNode,
    style::{PenFill, ShaderFillBody, ShaderUniformValue},
    PenDocument,
};
use op_editor_core::{
    editor_ui_state::{AssetCenterFocus, AssetShaderCategory},
    inner_shadow::ShaderSample,
    EditorCommand, EditorState, NodeId, PenNodeExt,
};

use super::{goodies_shader_effect, SceneTemplatePanel};
use crate::layout_scene::{SceneFillLayer, SceneShader};
use crate::widgets::canvas_viewport_overlay::paint_shader_rect;
use crate::widgets::panel_controls::{paint_panel_chip, SegmentState};
use crate::widgets::property_panel_shader_gallery::paint_tube_thumbnail;
use crate::widgets::property_panel_shader_model::ShaderSourceChoice;
use crate::widgets::PaintCx;
use crate::widgets::{editor_workspace, host_canvas_geometry as geometry, TOOLBAR_WIDTH};
use crate::{Color, Point2D, Rect};

const PRESETS: [(ShaderSourceChoice, AssetShaderCategory); 4] = [
    (
        ShaderSourceChoice::IridescentGlass,
        AssetShaderCategory::Material,
    ),
    (ShaderSourceChoice::SparkBurst, AssetShaderCategory::Motion),
    (
        ShaderSourceChoice::Candlesticks,
        AssetShaderCategory::Motion,
    ),
    (ShaderSourceChoice::Turbulence, AssetShaderCategory::Texture),
];
/// Preserve the existing fill catalog IDs (including accessibility IDs).
pub(crate) const ASCII: usize = PRESETS.len();
pub(crate) const TUBE: usize = ASCII + 1;
const SAMPLE_WIDTH: f32 = 480.0;
const SAMPLE_HEIGHT: f32 = 270.0;
const CARD_GAP: f32 = 32.0;
const TITLE_H: f32 = 40.0;
const CAPTION_H: f32 = 35.0;
const CATEGORY_HOVER: usize = 100_000;
const PREVIEW_HOVER: usize = 100_020;
const PREVIEWS_PER_CARD: usize = 3;

#[derive(Clone, Copy)]
pub(crate) enum ShaderAction {
    AddFill,
    UseExample,
    ApplyEffect,
}

impl ShaderAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AddFill => "Add Shader Fill",
            Self::UseExample => "Use Shader Example",
            Self::ApplyEffect => "Apply Shader Effect",
        }
    }
}

pub(crate) fn action_for(state: &EditorState, index: usize) -> Option<ShaderAction> {
    let scope = state
        .editor_ui
        .scene_template_center
        .shader_effect_scope
        .as_ref();
    if index == TUBE {
        return scope
            .is_some_and(|scope| scope.is_current(state))
            .then_some(ShaderAction::ApplyEffect);
    }
    if scope.is_some() || index >= PRESETS.len() {
        return None;
    }
    if state.selection_count() == 0 {
        can_insert_example(state).then_some(ShaderAction::UseExample)
    } else {
        fill_targets(state)
            .is_some()
            .then_some(ShaderAction::AddFill)
    }
}

pub(crate) fn apply_scoped(state: &mut EditorState, index: usize) -> bool {
    index == TUBE
        && op_editor_core::inner_shadow::apply_shader_gallery_sample(
            state,
            ShaderSample::TubeRealUsage,
        )
}

pub(crate) fn activate(state: &mut EditorState, index: usize, viewport: (f32, f32)) -> bool {
    if state.selection_count() == 0 {
        can_insert_example(state) && insert_example(state, index, viewport)
    } else {
        add_fill(state, index)
    }
}

fn can_insert_example(state: &EditorState) -> bool {
    // The shared protocol does not carry shader artwork inserts. A stale
    // anchor is not a genuinely empty selection either.
    let phase = state.editor_ui.collab.phase;
    !state.selection.anchor.is_real() && !phase.is_authenticated() && !phase.freezes_document()
}

pub(crate) fn category_label(category: AssetShaderCategory) -> &'static str {
    match category {
        AssetShaderCategory::All => "All",
        AssetShaderCategory::Material => "Materials",
        AssetShaderCategory::Motion => "Motion",
        AssetShaderCategory::Texture => "Textures",
    }
}

pub(crate) fn preset_name(index: usize) -> &'static str {
    match index {
        ASCII => "ASCII",
        TUBE => "Tube",
        _ => PRESETS[index].0.label(),
    }
}

pub(crate) fn preset_in_category(index: usize, category: AssetShaderCategory) -> bool {
    let kind = match index {
        ASCII => Some(AssetShaderCategory::Texture),
        TUBE => Some(AssetShaderCategory::Motion),
        _ => PRESETS.get(index).map(|(_, kind)| *kind),
    };
    kind.is_some_and(|kind| category == AssetShaderCategory::All || kind == category)
}

pub(crate) fn category_hover(index: usize) -> usize {
    CATEGORY_HOVER + index
}

pub(crate) fn preview_hover(index: usize, sample: usize) -> usize {
    PREVIEW_HOVER + index * PREVIEWS_PER_CARD + sample
}

fn preset_fill(index: usize, author: bool) -> Option<PenFill> {
    let choice = PRESETS.get(index)?.0;
    // A one-shot should be visible when it first lands on the canvas. The
    // inspector can switch the sampleTime parameter back to the live clock.
    let uniforms = (author && choice == ShaderSourceChoice::SparkBurst)
        .then(|| BTreeMap::from([("sampleTime".to_owned(), ShaderUniformValue::Float(0.2))]));
    Some(PenFill::Shader(ShaderFillBody {
        preset: choice.preset().map(str::to_owned),
        sksl: None,
        uniforms,
        explain: None,
        opacity: None,
        blend_mode: None,
    }))
}

pub(super) fn unlocked_shader_target<'a>(nodes: &'a [PenNode], id: &NodeId) -> Option<&'a PenNode> {
    if !id.is_real() {
        return None;
    }
    nodes.iter().find_map(|node| {
        let base = node.base();
        if base.locked == Some(true) {
            return None;
        }
        if node.id_str() == id.as_str() {
            // Layers can select an individual hidden shape. Author its
            // fill without changing visibility or relaxing locked paths.
            return Some(node);
        }
        if base.visible == Some(false) {
            return None;
        }
        unlocked_shader_target(node.children_ref()?, id)
    })
}

fn fill_targets(state: &EditorState) -> Option<Vec<&PenNode>> {
    let selected = &state.selection.set;
    if selected.last() != Some(&state.selection.anchor) {
        return None;
    }
    let mut targets = Vec::new();
    for id in selected {
        let node = unlocked_shader_target(state.active_children(), id)?;
        match node {
            PenNode::Frame(_)
            | PenNode::Rectangle(_)
            | PenNode::Ellipse(_)
            | PenNode::Polygon(_)
            | PenNode::Path(_)
            | PenNode::Text(_) => targets.push(node),
            // Pen leaves the selected Group and its children intact when
            // applying to a paintable shape selected alongside that Group.
            PenNode::Group(_) => {}
            _ => return None,
        }
    }
    (!targets.is_empty()).then_some(targets)
}

/// Insert a front-most fill on each target in one normal undo step.
/// Front-to-back ordering keeps the existing fills intact and beneath it.
pub(crate) fn add_fill(state: &mut EditorState, index: usize) -> bool {
    let (Some(targets), Some(new_fill)) = (fill_targets(state), preset_fill(index, true)) else {
        return false;
    };
    let commands = targets
        .into_iter()
        .map(|node| {
            let mut fills = op_editor_core::fills::node_fills(node)
                .cloned()
                .unwrap_or_default();
            fills.insert(0, new_fill.clone());
            EditorCommand::PatchNodeData {
                node_id: NodeId::new(node.id_str()),
                patch_json: serde_json::json!({ "fill": fills }).to_string(),
                page_id: None,
            }
        })
        .collect();
    state.apply(EditorCommand::Batch { commands })
}

pub(super) fn example_center(state: &EditorState, (w, h): (f32, f32)) -> Option<Point2D> {
    let canvas = geometry::usable_canvas_rect(state, w, h);
    if canvas.size.x <= 0.0 || canvas.size.y <= 0.0 {
        return None;
    }
    Some(if editor_workspace::active(state) {
        let tools = if geometry::toolbar_fits(canvas.size.x) {
            TOOLBAR_WIDTH + 2.0 * geometry::TOOLBAR_INSET_X
        } else {
            0.0
        };
        let stage = geometry::canvas_rect(state, w, h);
        geometry::canvas_doc_point_unclamped(
            state,
            canvas.origin.x + (canvas.size.x + tools) * 0.5,
            stage.origin.y + stage.size.y * 0.5,
        )
    } else {
        geometry::canvas_centre_doc_point(state, w, h)
    })
}

fn insert_example(state: &mut EditorState, index: usize, viewport: (f32, f32)) -> bool {
    const WIDTH: f32 = 512.0;
    const HEIGHT: f32 = 288.0;
    let Some(fill) = preset_fill(index, true) else {
        return false;
    };
    // The Inspector that opens on selection must not move the new layer.
    let Some(center) = example_center(state, viewport) else {
        return false;
    };
    let Ok(frame) = serde_json::from_value::<PenNode>(serde_json::json!({
        "id": "goodies-shader-example", "type": "frame",
        "name": format!("{} — Shader Example", preset_name(index)),
        "x": center.x - WIDTH * 0.5, "y": center.y - HEIGHT * 0.5,
        "width": WIDTH, "height": HEIGHT, "layout": "none", "clipContent": true,
        "fill": [fill, {"type": "solid", "color": "#121317"}],
    })) else {
        return false;
    };
    let before = state.snapshot_for_history();
    let Some(ids) = state.insert_subtree_preserving_roots(vec![frame], &NodeId::NONE) else {
        return false;
    };
    state.set_single_selection(NodeId::new(ids[0].as_str()));
    state.history_push_past(before);
    true
}

fn load_samples() -> Vec<Option<SceneShader>> {
    (0..PRESETS.len())
        .map(|index| {
            let doc = serde_json::from_value::<PenDocument>(serde_json::json!({
                "version": "1.0",
                "children": [{
                    "type": "rectangle", "id": "goodies-preview",
                    "x": 0, "y": 0, "width": SAMPLE_WIDTH, "height": SAMPLE_HEIGHT,
                    "fill": [preset_fill(index, false)?],
                }],
            }))
            .ok()?;
            let scene = op_pen_loader::pen_document_to_layout_scene(&doc, &BTreeMap::new(), 0);
            scene
                .active_page()?
                .children
                .first()?
                .fill_layers
                .iter()
                .find_map(|f| match f {
                    SceneFillLayer::Shader { shader, .. } => Some(shader.clone()),
                    _ => None,
                })
        })
        .collect()
}

thread_local! {
    static SAMPLES: LazyCell<Vec<Option<SceneShader>>> = LazyCell::new(load_samples);
}

pub(crate) struct ShaderCard {
    pub(crate) index: usize,
    rect: Rect,
    pub(crate) previews: [Rect; PREVIEWS_PER_CARD],
}

impl ShaderCard {
    // All samples of this preset perform the same action. Keep one keyboard
    // and accessibility stop per preset, at the primary sample's button.
    pub(crate) fn action(&self) -> Rect {
        preview_action(self.previews[0])
    }
}

pub(crate) struct ShaderLayout {
    pub(crate) categories: Vec<(Rect, AssetShaderCategory)>,
    pub(crate) viewport: Rect,
    pub(crate) cards: Vec<ShaderCard>,
    pub(crate) max_scroll: f32,
    pub(crate) offset: f32,
}

impl ShaderLayout {
    pub(crate) fn ascii_preview(&self) -> Option<Rect> {
        let card = self.cards.iter().find(|c| c.index == ASCII)?;
        Some(card.previews[goodies_shader_effect::SAMPLE])
    }

    pub(crate) fn preview_at(&self, point: Point2D) -> Option<(usize, usize)> {
        if !self.viewport.contains(point) {
            return None;
        }
        self.cards.iter().find_map(|card| {
            card.previews
                .iter()
                .position(|&rect| rect.contains(point) && intersects(rect, self.viewport))
                .map(|sample| (card.index, sample))
        })
    }

    pub(crate) fn action_rect(&self, index: usize) -> Option<Rect> {
        self.cards
            .iter()
            .find(|c| c.index == index)
            .map(ShaderCard::action)
    }
}

fn preview_action(rect: Rect) -> Rect {
    Rect::xywh(
        rect.origin.x + 8.0,
        rect.origin.y + (rect.size.y - 38.0).max(0.0),
        (rect.size.x - 16.0).clamp(0.0, 166.0),
        rect.size.y.min(30.0),
    )
}

pub(crate) fn intersects(a: Rect, b: Rect) -> bool {
    a.size.x > 0.0
        && a.size.y > 0.0
        && b.size.x > 0.0
        && b.size.y > 0.0
        && a.origin.x < b.origin.x + b.size.x
        && a.origin.x + a.size.x > b.origin.x
        && a.origin.y < b.origin.y + b.size.y
        && a.origin.y + a.size.y > b.origin.y
}

impl SceneTemplatePanel<'_> {
    pub(crate) fn shader_layout(&self, panel: Rect) -> ShaderLayout {
        let bounds = self.cards_viewport(panel);
        let category_width = (bounds.size.x / 4.0).clamp(0.0, 86.0);
        let categories = AssetShaderCategory::ALL
            .into_iter()
            .enumerate()
            .map(|(i, category)| {
                (
                    Rect::xywh(
                        bounds.origin.x + i as f32 * category_width,
                        bounds.origin.y + 8.0,
                        (category_width - 4.0).max(0.0),
                        28.0,
                    ),
                    category,
                )
            })
            .collect::<Vec<_>>();
        let viewport = Rect::xywh(
            bounds.origin.x,
            bounds.origin.y + 48.0,
            bounds.size.x,
            (bounds.size.y - 48.0).max(0.0),
        );
        let center = &self.state.editor_ui.scene_template_center;
        let scoped = center.shader_effect_scope.is_some();
        let presets = (0..=if scoped { TUBE } else { ASCII })
            .filter(|&index| preset_in_category(index, center.shader_category))
            .collect::<Vec<_>>();
        let columns = if viewport.size.x >= 650.0 { 2 } else { 1 };
        let w = ((viewport.size.x - CARD_GAP * (columns - 1) as f32) / columns as f32).max(0.0);
        let h = w * SAMPLE_HEIGHT / SAMPLE_WIDTH;
        let detail_w = ((w - 12.0) * 0.5).max(0.0);
        let detail_h = detail_w * SAMPLE_HEIGHT / SAMPLE_WIDTH;
        let card_h = TITLE_H + h + CAPTION_H + detail_h + 18.0;
        let stride = card_h + CARD_GAP;
        let ascii_size = goodies_shader_effect::thumbnail_size(panel.size.x, w);
        let ascii_card_h = TITLE_H + ascii_size.y + CAPTION_H;
        let tube_card_h = TITLE_H + h + CAPTION_H;
        let len = presets.len();
        let mut height = len.div_ceil(columns) as f32 * stride - CARD_GAP;
        let lone_final_card = len > 0 && (len - 1) % columns == 0;
        match presets.as_slice() {
            [.., ASCII] if lone_final_card => height -= card_h - ascii_card_h,
            [.., TUBE] if lone_final_card => height -= card_h - tube_card_h,
            [.., ASCII, TUBE] if columns == 2 => height -= card_h - tube_card_h,
            _ => {}
        }
        let max_scroll = (height - viewport.size.y).max(0.0);
        let offset = self
            .state
            .editor_ui
            .scene_template_center
            .scroll
            .offset
            .clamp(0.0, max_scroll);
        let cards = presets
            .into_iter()
            .enumerate()
            .map(|(i, index)| {
                let x = viewport.origin.x + (i % columns) as f32 * (w + CARD_GAP);
                let y = viewport.origin.y + (i / columns) as f32 * stride - offset;
                if index == ASCII || index == TUBE {
                    let (sample, width, height, card_h) = if index == ASCII {
                        (
                            goodies_shader_effect::SAMPLE,
                            ascii_size.x,
                            ascii_size.y,
                            ascii_card_h,
                        )
                    } else {
                        (0, w, h, tube_card_h)
                    };
                    let mut previews = [Rect::xywh(x, y, 0.0, 0.0); PREVIEWS_PER_CARD];
                    previews[sample] = Rect::xywh(x, y + TITLE_H, width, height);
                    return ShaderCard {
                        index,
                        rect: Rect::xywh(x, y, width, card_h),
                        previews,
                    };
                }
                let detail_top = y + TITLE_H + h + CAPTION_H;
                ShaderCard {
                    index,
                    rect: Rect::xywh(x, y, w, card_h),
                    previews: [
                        Rect::xywh(x, y + TITLE_H, w, h),
                        Rect::xywh(x, detail_top, detail_w, detail_h),
                        Rect::xywh(x + detail_w + 12.0, detail_top, detail_w, detail_h),
                    ],
                }
            })
            .collect();
        ShaderLayout {
            categories,
            viewport,
            cards,
            max_scroll,
            offset,
        }
    }

    pub(crate) fn paint_shader_gallery(&self, cx: &mut PaintCx<'_>, panel: Rect) {
        let layout = self.shader_layout(panel);
        let center = &self.state.editor_ui.scene_template_center;
        for (i, &(rect, category)) in layout.categories.iter().enumerate() {
            paint_panel_chip(
                cx,
                &self.theme,
                rect,
                category_label(category),
                SegmentState {
                    selected: center.shader_category == category,
                    hovered: center.hover == Some(category_hover(i)),
                    pressed: self.is_pressed(category_hover(i)),
                },
            );
            if center.chrome_focus == AssetCenterFocus::Category(category) {
                cx.backend
                    .stroke_round_rect(rect, 8.0, self.theme.ring, 1.0);
            }
        }
        let guidance = match action_for(
            self.state,
            if center.shader_effect_scope.is_some() {
                TUBE
            } else {
                0
            },
        ) {
            Some(ShaderAction::AddFill) => "Built-in SkSL · click a fill preview to add it",
            Some(ShaderAction::UseExample) => {
                "Built-in SkSL · click a preview to insert its example"
            }
            Some(ShaderAction::ApplyEffect) => "Apply a shader to this effect",
            None => "Select unlocked, supported shapes to add a shader fill.",
        };
        if layout.viewport.size.x >= 900.0 {
            let x = layout
                .categories
                .last()
                .map_or(layout.viewport.origin.x, |(r, _)| {
                    r.origin.x + r.size.x + 18.0
                });
            self.paint_text(
                cx,
                guidance,
                Point2D::new(x, layout.viewport.origin.y - 20.0),
                11.0,
                self.theme.muted_foreground,
            );
        }
        cx.backend.save();
        cx.backend.clip_rect(layout.viewport);
        for card in layout
            .cards
            .iter()
            .filter(|c| intersects(c.rect, layout.viewport))
        {
            self.paint_shader_card(
                cx,
                card,
                layout.viewport,
                panel.size.x,
                action_for(self.state, card.index),
            );
        }
        cx.backend.restore();
        if layout.max_scroll > 0.0 && layout.viewport.size.y > 0.0 {
            let view = layout.viewport;
            let height = (view.size.y * view.size.y / (view.size.y + layout.max_scroll))
                .max(24.0)
                .min(view.size.y);
            let top = view.origin.y + (view.size.y - height) * layout.offset / layout.max_scroll;
            cx.backend.fill_round_rect(
                Rect::xywh(panel.origin.x + panel.size.x - 8.0, top, 4.0, height),
                2.0,
                self.theme.muted_foreground,
            );
        }
    }

    fn paint_shader_card(
        &self,
        cx: &mut PaintCx<'_>,
        card: &ShaderCard,
        viewport: Rect,
        panel_width: f32,
        action: Option<ShaderAction>,
    ) {
        let center = &self.state.editor_ui.scene_template_center;
        self.paint_text(
            cx,
            preset_name(card.index),
            card.rect.origin + Point2D::new(0.0, 25.0),
            23.0,
            self.theme.foreground,
        );
        let preview_ms = self
            .now_ms()
            .saturating_sub(center.entrance_started_ms.unwrap_or(0))
            % 1_600;
        for (sample, preview) in card.previews.into_iter().enumerate() {
            if !intersects(preview, viewport) {
                continue;
            }
            if card.index == ASCII {
                goodies_shader_effect::paint(self, cx, preview, panel_width);
                self.paint_text(
                    cx,
                    "Shader only",
                    preview.origin + Point2D::new(0.0, preview.size.y + 14.0),
                    10.0,
                    self.theme.muted_foreground,
                );
                continue;
            }
            let hovered = center.hover == Some(preview_hover(card.index, sample));
            let focused =
                sample == 0 && center.chrome_focus == AssetCenterFocus::AddShader(card.index);
            let live = if card.index == TUBE {
                cx.backend.fill_round_rect(preview, 6.0, self.theme.muted);
                paint_tube_thumbnail(cx, preview);
                false
            } else {
                paint_sample(
                    cx,
                    preview,
                    card.index,
                    sample,
                    preview_ms,
                    hovered && !self.state.editor_ui.reduced_motion,
                )
            };
            if hovered || focused {
                cx.backend
                    .stroke_round_rect(preview, 6.0, self.theme.ring, 1.0);
            }
            let show_action = if sample == 0 {
                hovered || focused || self.touch_density_active()
            } else {
                hovered && action.is_some()
            };
            if show_action {
                let button = preview_action(preview);
                let bg = self.theme.popover.with_alpha(0.94);
                cx.backend.fill_round_rect(button, 6.0, bg);
                self.paint_text(
                    cx,
                    action.map_or("Select editable shapes", ShaderAction::label),
                    button.origin + Point2D::new(8.0, button.size.y / 2.0 + 4.0),
                    11.0,
                    if action.is_some() {
                        self.theme.foreground
                    } else {
                        self.theme.muted_foreground
                    },
                );
            }
            let (label, gap, size) = match sample {
                0 if card.index == TUBE => ("Real usage scene", 18.0, 11.0),
                0 if live => ("Live preview · SkSL", 18.0, 11.0),
                0 => ("Still preview · SkSL", 18.0, 11.0),
                1 => ("Shader only", 14.0, 10.0),
                _ => ("Detail", 14.0, 10.0),
            };
            self.paint_text(
                cx,
                label,
                preview.origin + Point2D::new(0.0, preview.size.y + gap),
                size,
                self.theme.muted_foreground,
            );
        }
    }
}

fn paint_sample(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    index: usize,
    detail: usize,
    ms: u64,
    animate: bool,
) -> bool {
    cx.backend
        .fill_round_rect(rect, 6.0, Color::rgb_u8(18, 19, 23));
    SAMPLES.with(|samples| {
        let Some(shader) = samples[index].as_ref() else {
            return false;
        };
        let live = animate && crate::shader_clock::declares_time_uniform(&shader.sksl);
        // Every drawing operation is clipped before binding time, so
        // scrolled-off cards never add a request to the host frame clock.
        cx.backend.save();
        cx.backend.clip_round_rect(rect, 6.0);
        let zoom = if detail == 2 { 1.6 } else { 1.0 };
        cx.backend
            .translate(rect.origin - rect.size * ((zoom - 1.0) * 0.5));
        cx.backend.scale(
            Point2D::new(rect.size.x / SAMPLE_WIDTH, rect.size.y / SAMPLE_HEIGHT) * zoom,
            Point2D::ZERO,
        );
        let sample_ms = if live {
            ms
        } else if index == 1 {
            200
        } else {
            740 + detail as u64 * 380
        };
        {
            let _clock = crate::shader_clock::begin_playback_sample(sample_ms, live);
            paint_shader_rect(
                cx,
                shader,
                Rect::xywh(0.0, 0.0, SAMPLE_WIDTH, SAMPLE_HEIGHT),
                0.0,
                None,
            );
        }
        cx.backend.restore();
        live
    })
}
