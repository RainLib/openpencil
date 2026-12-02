//! [`super::CanvasViewport`] constructors plus the derived chrome data
//! they collect — root-frame labels and the selection dimension label.
//!
//! Split out of `canvas_viewport.rs` to keep that spine under the
//! repository's 800-line cap.

use super::{CanvasNodeDragOverlay, CanvasViewport};
use crate::layout_scene::LayoutScene;
use crate::theme::Theme;
use crate::widgets::canvas_frame_labels::FrameLabel;
use crate::widgets::editor_state_ext::theme_for;
use crate::widgets::WidgetId;
use crate::{Color, Point2D, Rect};
use op_editor_core::EditorState;
use op_editor_core::Viewport as DocViewport;
impl<'a> CanvasViewport<'a> {
    /// Build the canvas widget for a paint pass.
    ///
    /// Editor state — `viewport` / selection / `tool` / pen-draft /
    /// text-edit — is read from `state`; the resolved render-node tree
    /// is read from `scene`. The host builds `scene` via
    /// `op_pen_loader::editor_state_to_layout_scene` and caches it,
    /// refreshing on `editor_state_dirty`.
    pub fn from_editor(state: &EditorState, scene: &'a LayoutScene) -> Self {
        let theme = theme_for(&state.editor_ui);
        let (canvas_background, show_grid) =
            crate::widgets::canvas_viewport_background::resolve(state, &theme);
        let viewport = DocViewport {
            pan_x: state.viewport.pan_x,
            pan_y: state.viewport.pan_y,
            zoom: state.viewport.zoom,
        };
        // The phone reader shows the work, not the editor: the selection
        // is kept (it is the professional canvas's context and the scope
        // of 改这一页) but its outline, handles and size label stay off.
        let reading = state.editor_ui.works_reader_visible();
        // A live Browser draws its own chrome. Keep the actual selection
        // for the layer tree and inspector without painting redundant grips.
        let hide_selection = reading || op_editor_core::browser_layer::inline_active(state);
        let focused_board = {
            let workspace = &state.editor_ui.workspace;
            let index = if reading {
                Some(workspace.selected)
            } else if workspace.visible {
                match workspace.view {
                    op_editor_core::WorkspaceView::Single { index } => Some(index),
                    _ => None,
                }
            } else {
                None
            };
            index.map(|index| {
                let boards = op_editor_core::preview_slideshow::active_page_boards(state);
                let index = if reading {
                    index.min(boards.len().saturating_sub(1))
                } else {
                    index
                };
                boards
                    .get(index)
                    .or_else(|| boards.first())
                    .cloned()
                    .unwrap_or_default()
            })
        };
        // Keep root labels in the same order and scope as the rendered roots.
        // Their painter walks labels and roots together rather than searching by ID.
        let mut frame_labels = if reading {
            Vec::new()
        } else {
            collect_frame_labels(state)
        };
        if let Some(id) = focused_board.as_deref() {
            frame_labels.retain(|label| label.id == id);
        }
        let selection_transform_enabled = !hide_selection
            && state.tool.is_selection()
            && super::selection_transform_enabled(state);
        let selection_scale_geometry = (selection_transform_enabled
            && state.tool == op_editor_core::Tool::Scale)
            .then(|| super::super::selection_scale::capture(state, scene))
            .flatten()
            .map(|source| {
                let (bounds, angle) = source.handle_geometry();
                (super::hit_test::scale_rect(bounds), angle as f32)
            });
        let selection_move_bounds = super::super::selection_move::resolved_union(state, scene);
        Self {
            id: WidgetId::new(4000),
            viewport,
            scene,
            reduced_motion: state.editor_ui.reduced_motion,
            canvas_writes: (!reading)
                .then(|| state.canvas_write_activity())
                .flatten()
                .cloned(),
            focused_board,
            selected: if hide_selection {
                String::new()
            } else {
                state.selection.anchor.as_str().to_string()
            },
            selected_set: if hide_selection {
                Default::default()
            } else {
                state
                    .selection
                    .set
                    .iter()
                    .map(|id| id.as_str().to_string())
                    .collect()
            },
            selection_label: if hide_selection {
                None
            } else if let Some((b, _)) = selection_scale_geometry {
                Some(format_dimension_label(b.size.x, b.size.y, true))
            } else {
                selection_size_label(state, scene)
            },
            tool: state.tool,
            selection_scale_geometry,
            selection_transform_enabled,
            selection_move_bounds,
            gradient_stops: super::super::primary_gradient::canvas::Overlay::from_editor(
                state, scene,
            ),
            ascii_effect_badge: super::super::ascii_effect_badge::Badge::from_editor(state, scene),
            variant_selection: super::super::canvas_variant_controls::selection(state),
            note_badge: super::super::canvas_note_controls::Badge::from_editor(state, scene),
            pen_in_progress: state
                .ui
                .pen_in_progress
                .as_ref()
                .map(|id| id.as_str().to_string()),
            starter_ghost: state.editor_ui.starter_ghost,
            pencil_cursor_style: state.editor_ui.pencil_cursor_style,
            agent_swarm: state.editor_ui.agent_swarm_enabled,
            pen_cursor_doc: state.ui.pen_cursor_doc.map(|p| Point2D::new(p.x, p.y)),
            pen_dragging_handle: state.ui.pen_dragging_handle,
            svg_path_point_edit: state
                .svg_path_point_edit()
                .filter(|_| !reading)
                .map(|edit| edit.for_paint()),
            active_guides: state.editor_ui.active_guides.clone(),
            drop_indicator: state.editor_ui.canvas_drop_indicator.clone(),
            node_drag_active: false,
            image_crop_edit_active: state
                .editor_ui
                .image_crop_editing
                .as_ref()
                .is_some_and(|id| id == &state.selection.anchor),
            node_drag_overlay: None,
            text_editing: state
                .ui
                .text_editing
                .as_ref()
                .map(|id| id.as_str().to_string()),
            text_edit_input: state.ui.text_edit_input.clone(),
            details: Default::default(),
            canvas_background,
            show_grid,
            theme,
            now_ms: 0,
            hovered: state
                .editor_ui
                .chat_team_result_hover
                .as_ref()
                // The outline is a selection-tool affordance; a stale id
                // from a previous tool must not paint. Transcript links
                // are explicit highlights and work independently of tools.
                .or_else(|| {
                    state
                        .editor_ui
                        .canvas_hover_node
                        .as_ref()
                        .filter(|_| state.tool.is_selection())
                })
                .map(|id| id.as_str().to_string()),
            // The reader's header owns the page name; a canvas label
            // above the board would sit half under it.
            frame_labels,
            generator_badges: if reading {
                Vec::new()
            } else {
                crate::widgets::canvas_generator_badge::collect_generator_badges(state)
            },
            collab_presence: crate::widgets::canvas_collab_presence::snapshot(
                &state.editor_ui.collab,
            ),
            fast_interaction: false,
            cull_override: None,
            show_pixel_grid: crate::widgets::canvas_pixel_grid::editor_grid_enabled(
                &state.editor_ui,
            ),
        }
    }

    /// Shift the paint origin by `(dx, dy)` logical px while keeping the
    /// doc↔screen mapping fixed. The host's pan bitmap cache paints into
    /// an offscreen layer whose rect is grown by a margin on every side;
    /// adding the margin here cancels the shifted `rect.origin` so nodes
    /// land at the same logical coordinates as an on-window paint.
    pub fn offset_paint_origin(&mut self, dx: f32, dy: f32) {
        self.viewport.pan_x += dx;
        self.viewport.pan_y += dy;
    }

    /// Reproject this paint instance during the Deck's return to editing.
    /// Editor input still addresses its canonical viewport.
    pub fn set_presentation_return_camera(&mut self, camera: DocViewport) {
        self.viewport = camera;
    }

    /// Read-only construction for the embedding SDK: paints `scene` at
    /// `viewport` with no selection / tool / editing affordances. Frame
    /// labels are derived from the scene's top-level node names rather
    /// than an `EditorState`, so no editor is required to render.
    ///
    /// All editor-specific fields (selection, pen draft, text-edit,
    /// hover, guides) are left empty/default so the widget paints a
    /// clean viewer layer — no overlays, no interactive affordances.
    pub fn from_scene(scene: &'a LayoutScene, viewport: DocViewport, theme: Theme) -> Self {
        let canvas_background = theme.canvas_surface;
        Self {
            id: WidgetId::new(4000),
            viewport,
            scene,
            reduced_motion: false,
            canvas_writes: None,
            focused_board: None,
            selected: String::new(),
            selected_set: Vec::new(),
            selection_label: None,
            tool: op_editor_core::Tool::Select,
            selection_scale_geometry: None,
            selection_transform_enabled: true,
            selection_move_bounds: None,
            gradient_stops: None,
            ascii_effect_badge: None,
            variant_selection: None,
            note_badge: None,
            pen_in_progress: None,
            starter_ghost: None,
            pencil_cursor_style: Default::default(),
            agent_swarm: false,
            pen_cursor_doc: None,
            pen_dragging_handle: false,
            svg_path_point_edit: None,
            active_guides: Vec::new(),
            drop_indicator: None,
            node_drag_active: false,
            image_crop_edit_active: false,
            node_drag_overlay: None,
            text_editing: None,
            text_edit_input: Default::default(),
            details: Default::default(),
            canvas_background,
            show_grid: true,
            theme,
            now_ms: 0,
            hovered: None,
            frame_labels: Vec::new(),
            generator_badges: Vec::new(),
            collab_presence: Vec::new(),
            fast_interaction: false,
            cull_override: None,
            show_pixel_grid: false,
        }
    }

    pub fn frame_label_at_point(&self, rect: Rect, point: Point2D) -> Option<String> {
        let page = self.scene.active_page()?;
        let viewport_origin = Point2D::new(
            rect.origin.x + self.viewport.pan_x,
            rect.origin.y + self.viewport.pan_y,
        );
        crate::widgets::canvas_frame_labels::frame_label_at_point(
            self.focused_roots(page),
            &self.frame_labels,
            viewport_origin,
            &self.viewport,
            rect,
            point,
        )
    }

    pub fn set_node_drag_active(&mut self, active: bool) {
        self.node_drag_active = active;
    }

    /// Do not show a hit affordance over a transient layout that input
    /// cannot yet address. Ordinary per-node selection paint still works.
    pub fn set_move_layout_stable(&mut self, stable: bool) {
        if !stable {
            self.selection_move_bounds = None;
            self.selection_scale_geometry = None;
            self.selection_transform_enabled = false;
            self.gradient_stops = None;
            self.ascii_effect_badge = None;
            self.note_badge = None;
            self.variant_selection = self.variant_selection.map(|_| false);
        }
    }

    /// The detached scene is built from replacements, but `from_editor`
    /// still receives the authored state. Use the very same draft geometry
    /// for the outline, grips, and label instead of a stale authored union.
    pub fn set_scale_preview_geometry(
        &mut self,
        state: &EditorState,
        gesture: Option<&super::super::selection_scale::ScaleGesture>,
    ) {
        if self.selection_scale_geometry.is_none() {
            return;
        }
        if let Some((bounds, angle)) = gesture.and_then(|g| g.preview_geometry(state)) {
            let rect = super::hit_test::scale_rect(bounds);
            self.selection_scale_geometry = Some((rect, angle as f32));
            self.selection_label = Some(format_dimension_label(rect.size.x, rect.size.y, true));
        }
    }

    pub fn set_node_drag_overlay(&mut self, overlay: Option<CanvasNodeDragOverlay>) {
        self.node_drag_overlay = overlay;
    }

    pub(super) fn focused_roots<'s>(
        &self,
        page: &'s crate::layout_scene::ScenePage,
    ) -> &'s [crate::layout_scene::SceneNode] {
        match self.focused_board.as_deref() {
            Some(id) => page
                .children
                .iter()
                .find(|node| node.id == id)
                .map(std::slice::from_ref)
                .unwrap_or(&[]),
            None => &page.children,
        }
    }
}

/// Root-frame name labels (TS `drawFrameLabelColored` over
/// `renderNodes` with an empty clip stack): every named top-level
/// Frame gets a grey label; reusable components purple; instances
/// (Ref nodes — expanded to frames in the scene) the indigo
/// instance tint.
fn collect_frame_labels(state: &EditorState) -> Vec<FrameLabel> {
    use op_editor_core::PenNodeExt;
    let theme = theme_for(&state.editor_ui);
    const FRAME_LABEL: Color = Color {
        r: 0.6,
        g: 0.6,
        b: 0.6,
        a: 1.0,
    }; // #999999
    const COMPONENT: Color = Color {
        r: 0.658,
        g: 0.333,
        b: 0.969,
        a: 1.0,
    }; // #a855f7
    const INSTANCE: Color = Color {
        r: 0.573,
        g: 0.506,
        b: 0.969,
        a: 1.0,
    }; // #9281f7
    state
        .active_children()
        .iter()
        .filter_map(|node| {
            use jian_ops_schema::node::PenNode;
            if op_editor_core::canvas_note::body(node).is_some() {
                return None;
            }
            let name = node.base().name.clone().unwrap_or_default();
            if name.is_empty() {
                return None;
            }
            let id = op_editor_core::NodeId::new(node.base().id.clone());
            let generating = matches!(node, PenNode::Frame(_))
                && op_editor_core::agent_indicators::is_frame_generating(node.base().id.as_str());
            let variant = op_editor_core::component_variants::ComponentVariantSet::has_marker(node);
            let color = if variant {
                super::super::canvas_variant_controls::ACCENT
            } else if state.selection.contains(&id) {
                super::super::canvas_viewport_overlay::SELECTION_ACCENT
            } else if generating {
                theme.primary
            } else {
                match node {
                    PenNode::Frame(f) if f.reusable == Some(true) => COMPONENT,
                    PenNode::Frame(_) => FRAME_LABEL,
                    PenNode::Ref(_) => INSTANCE,
                    _ => return None,
                }
            };
            let mut label = FrameLabel::new(
                node.base().id.clone(),
                generating_label_text(&name, generating),
                color,
                generating,
            );
            label.variant = variant;
            Some(label)
        })
        .collect()
}

pub(super) fn generating_label_text(base_name: &str, generating: bool) -> String {
    if generating {
        format!("Generating: {base_name}")
    } else {
        base_name.to_string()
    }
}

fn selection_size_label(state: &EditorState, scene: &LayoutScene) -> Option<String> {
    if state.selection_count() == 0 {
        return None;
    }
    let page = scene.active_page()?;
    let mut union: Option<Rect> = None;
    for id in &state.selection.set {
        if !id.is_real() {
            continue;
        }
        let Some(node) = page.find(id.as_str()) else {
            continue;
        };
        union = match union {
            Some(rect) => Some(union_rects(rect, node.aggregate_bounds())),
            None => Some(node.aggregate_bounds()),
        };
    }
    let rect: Rect = union?;
    if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
        return None;
    }
    Some(format_dimension_label(
        rect.size.x,
        rect.size.y,
        state.tool == op_editor_core::Tool::Scale,
    ))
}

pub(in crate::widgets) fn format_dimension_label(width: f32, height: f32, scale: bool) -> String {
    fn dimension(value: f32) -> String {
        let value = format!("{:.2}", value.max(0.0));
        value.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
    let separator = if scale { 'x' } else { '×' };
    format!("{} {separator} {}", dimension(width), dimension(height))
}

fn union_rects(a: Rect, b: Rect) -> Rect {
    let min_x = a.origin.x.min(b.origin.x);
    let min_y = a.origin.y.min(b.origin.y);
    let max_x = (a.origin.x + a.size.x).max(b.origin.x + b.size.x);
    let max_y = (a.origin.y + a.size.y).max(b.origin.y + b.size.y);
    Rect::xywh(min_x, min_y, max_x - min_x, max_y - min_y)
}
