//! The selected-layer badge reveals the fixed ASCII row or opens the
//! typed ASCII Motion Inspector. Both sample the composed Object.

use jian_ops_schema::{node::PenNode, style::PenEffect};
use op_editor_core::{EditorState, PropertyTab, Tool, Viewport};

use super::{host_canvas_geometry as geometry, PaintCx, PropertyPanel};
use crate::layout_scene::{LayoutScene, SceneNode};
use crate::{Color, Point2D, Rect, TextLayout};

pub(crate) const ID: u64 = 43_590;
const HEIGHT: f32 = 19.0;
const GAP: f32 = 6.0;

#[derive(Clone, Copy)]
enum Kind {
    Fixed,
    Motion,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Fixed => "ASCII shader",
            Self::Motion => "ASCII Motion",
        }
    }

    fn width(self) -> f32 {
        match self {
            Self::Fixed => 80.0,
            Self::Motion => 86.0,
        }
    }
}

fn target(state: &EditorState) -> Option<(usize, Kind)> {
    if state.selection_count() != 1 || state.selection.set.last() != Some(&state.selection.anchor) {
        return None;
    }
    let node = state.selected_node()?;
    let effects = op_editor_core::node_effects(node);
    if state.can_edit_ascii_motion() {
        if let Some(index) = effects.iter().rposition(|effect| {
            op_editor_core::ascii_motion::body(effect)
                .is_some_and(|body| body.visible != Some(false))
        }) {
            return Some((index, Kind::Motion));
        }
    }
    if !matches!(node, PenNode::Frame(_) | PenNode::Text(_)) {
        return None;
    }
    effects
        .iter()
        .rposition(|effect| {
            matches!(effect, PenEffect::Shader(body)
            if body.preset.as_deref() == Some("ascii") && body.visible != Some(false))
        })
        .map(|index| (index, Kind::Fixed))
}

#[derive(Clone, Copy)]
pub(super) struct Badge {
    layer: Rect,
    focused: bool,
    kind: Kind,
}

impl Badge {
    pub(super) fn from_editor(state: &EditorState, scene: &LayoutScene) -> Option<Self> {
        if !matches!(state.tool, Tool::Select)
            || state.editor_ui.preview.mode
            || !state.editor_ui.professional_canvas_visible()
            || state.editor_ui.image_crop_editing.is_some()
        {
            return None;
        }
        let (index, kind) = target(state)?;
        if state.inspector_presentation() == op_editor_core::editor_ui_state::inspector_presentation::InspectorPresentation::Hidden
            || op_editor_core::primary_gradient::session(state).is_some()
        {
            return None;
        }
        let owner = &state.selection.anchor;
        // The badge is positioned over an untransformed selection. Do not
        // signal a working target above a rotated or mirrored ancestor.
        fn find(nodes: &[SceneNode], owner: &str) -> Option<Rect> {
            nodes.iter().find_map(|node| {
                if node.hidden || node.flip_x || node.flip_y || node.rotation.abs() > f32::EPSILON {
                    return None;
                }
                if node.id == owner {
                    return Some(node.bounds);
                }
                find(&node.children, owner)
            })
        }
        let layer = find(&scene.active_page()?.children, owner.as_str())?;
        if layer.size.x <= 0.0 || layer.size.y <= 0.0 {
            return None;
        }
        Some(Self {
            layer,
            focused: state.editor_ui.focused_ascii_effect(owner) == Some(index),
            kind,
        })
    }

    fn bounds(self, canvas: Rect, camera: &Viewport) -> Rect {
        let x = canvas.origin.x
            + camera.pan_x
            + (self.layer.origin.x + self.layer.size.x) * camera.zoom;
        let y = canvas.origin.y + camera.pan_y + self.layer.origin.y * camera.zoom;
        let width = self.kind.width();
        Rect::xywh(x - width, y - GAP - HEIGHT, width, HEIGHT)
    }

    pub(super) fn paint(self, cx: &mut PaintCx<'_>, canvas: Rect, camera: &Viewport) {
        let rect = self.bounds(canvas, camera);
        let blue = Color::rgb_u8(61, 153, 255);
        cx.backend.fill_round_rect(rect, 4.0, blue);
        if self.focused {
            cx.backend.stroke_round_rect(rect, 4.0, Color::WHITE, 1.0);
        }
        let text = TextLayout::single_run(
            self.kind.label(),
            "system-ui",
            11.0,
            Color::WHITE.to_jian(),
            Point2D::ZERO,
        );
        cx.backend
            .draw_text(&text, rect.origin + Point2D::new(6.0, 13.5));
    }
}

fn visible_bounds(state: &EditorState, scene: &LayoutScene, (w, h): (f32, f32)) -> Option<Rect> {
    use op_editor_core::editor_ui_state::inspector_presentation::InspectorPresentation;
    if state.inspector_presentation_at(w) == InspectorPresentation::Hidden
        || state.editor_ui.scene_template_center.open
    {
        return None;
    }
    let rect = Badge::from_editor(state, scene)?
        .bounds(geometry::canvas_rect(state, w, h), &state.viewport);
    let working = geometry::usable_canvas_rect(state, w, h);
    (working.contains(rect.origin) && working.contains(rect.origin + rect.size)).then_some(rect)
}

pub(super) fn hit(
    state: &EditorState,
    scene: &LayoutScene,
    point: Point2D,
    viewport: (f32, f32),
) -> bool {
    visible_bounds(state, scene, viewport).is_some_and(|rect| rect.contains(point))
}

pub(super) fn reveal(state: &mut EditorState, (w, h): (f32, f32)) -> bool {
    use op_editor_core::editor_ui_state::inspector_presentation::InspectorPresentation::*;
    let Some((index, kind)) = target(state) else {
        return false;
    };
    if state
        .editor_ui
        .focused_ascii_effect(&state.selection.anchor)
        == Some(index)
    {
        return state.dismiss_ascii_effect_inspector();
    }
    match state.inspector_presentation_at(w) {
        Hidden => return false,
        Header => state.toggle_inspector_disclosure(w),
        Full => {}
    }
    state.editor_ui.property_tab = PropertyTab::Design;
    if matches!(kind, Kind::Motion) {
        return state.open_ascii_motion_pane(index);
    }
    let Some(panel) = PropertyPanel::for_selection(state) else {
        return false;
    };
    let anchor = geometry::property_panel_rect(state, w, h);
    let Some(offset) = panel.scroll_offset_to_effect(anchor, index) else {
        return false;
    };
    state
        .editor_ui
        .focus_ascii_effect(state.selection.anchor.clone(), index, offset);
    true
}

pub(crate) fn extend(
    tree: &mut accesskit::TreeUpdate,
    state: &EditorState,
    scene: &LayoutScene,
    viewport: (f32, f32),
) {
    let Some(rect) = visible_bounds(state, scene, viewport) else {
        return;
    };
    let Some(canvas) = tree
        .nodes
        .iter_mut()
        .find(|(id, _)| id.0 == crate::accessibility_regions::CANVAS_WIDGET_ID)
    else {
        return;
    };
    let id = accesskit::NodeId(ID);
    let mut children = canvas.1.children().to_vec();
    children.push(id);
    canvas.1.set_children(children);
    let mut badge = accesskit::Node::new(accesskit::Role::Button);
    badge.set_label(match target(state).map(|(_, kind)| kind) {
        Some(Kind::Motion) => "Show ASCII Motion settings",
        _ => "Show ASCII shader effect",
    });
    badge.set_bounds(accesskit::Rect {
        x0: f64::from(rect.origin.x),
        y0: f64::from(rect.origin.y),
        x1: f64::from(rect.origin.x + rect.size.x),
        y1: f64::from(rect.origin.y + rect.size.y),
    });
    badge.set_expanded(
        state
            .editor_ui
            .focused_ascii_effect(&state.selection.anchor)
            .is_some(),
    );
    badge.add_action(accesskit::Action::Click);
    tree.nodes.push((id, badge));
}

pub(crate) fn action(
    host: &mut (impl super::editor_navigation_host::NavigationHost + ?Sized),
) -> bool {
    let (w, h, _) = host.navigation_metrics();
    let (state, scene) = host.navigation_scene();
    visible_bounds(state, scene, (w, h)).is_some() && reveal(state, (w, h))
}
