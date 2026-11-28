//! Accessible rows and targets for the same Scale geometry that is painted.

use super::scale::{factor_label, ScaleAction};
use super::{shape_style, PropertyPanel};
use crate::{Point2D, Rect};
use accesskit::{Action, Node, NodeId, Role, Toggled, TreeUpdate};
use op_editor_core::selection_scale::{
    ScaleButton as Button, ScaleField as Field, ScalePivot, SCALE_PRESETS,
};
use op_editor_core::{EditorState, PropertyFocus};

const WIDTH: u64 = 2070;
const HEIGHT: u64 = 2071;
const FACTOR: u64 = 2072;
const CLOSE: u64 = 2073;
const PRESETS: u64 = 2074;
const LIST: u64 = 2075;
const PIVOT_START: u64 = 2080;
const OPTION_START: u64 = 2090;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Input(Field),
    Button(Button),
    List,
    Preset(usize),
}

impl Target {
    fn id(self) -> NodeId {
        NodeId(match self {
            Self::Input(Field::Width) => WIDTH,
            Self::Input(Field::Height) => HEIGHT,
            Self::Input(Field::Factor) => FACTOR,
            Self::Button(Button::Close) => CLOSE,
            Self::Button(Button::Presets) => PRESETS,
            Self::Button(Button::Pivot(p)) => PIVOT_START + p.index() as u64,
            Self::List => LIST,
            Self::Preset(i) => OPTION_START + i as u64,
        })
    }
}

pub fn target_for_id(id: u64) -> Option<Target> {
    Some(match id {
        WIDTH => Target::Input(Field::Width),
        HEIGHT => Target::Input(Field::Height),
        FACTOR => Target::Input(Field::Factor),
        CLOSE => Target::Button(Button::Close),
        PRESETS => Target::Button(Button::Presets),
        LIST => Target::List,
        PIVOT_START..=2088 => {
            Target::Button(Button::Pivot(ScalePivot::ALL[(id - PIVOT_START) as usize]))
        }
        OPTION_START..=2098 => Target::Preset((id - OPTION_START) as usize),
        _ => return None,
    })
}

pub fn owns_focus(id: u64) -> bool {
    target_for_id(id).is_some()
}

pub fn text_focus(id: u64) -> bool {
    matches!(target_for_id(id), Some(Target::Input(_)))
}

impl From<Button> for ScaleAction {
    fn from(button: Button) -> Self {
        match button {
            Button::Close => Self::Close,
            Button::Presets => Self::TogglePresets,
            Button::Pivot(pivot) => Self::Pivot(pivot),
        }
    }
}

fn physical_bounds(panel: &PropertyPanel, physical: Rect, target: Target) -> Option<Rect> {
    let logical = panel.logical_rect(physical);
    let l = panel.scale_layout(panel.scrolled_rect(logical))?;
    let view = panel.scale?;
    let rect = match target {
        Target::Input(field) => l.fields().find_map(|(f, r)| (f == field).then_some(r))?,
        Target::Button(Button::Close) => l.close,
        Target::Button(Button::Presets) => l.preset_button,
        Target::Button(Button::Pivot(pivot)) => {
            l.pivots().find_map(|(p, r)| (p == pivot).then_some(r))?
        }
        Target::List | Target::Preset(_) => {
            if !view.presets_open {
                return None;
            }
            let frame = l.menu_frame(view.preset_alpha?);
            let rect = match target {
                Target::Preset(i) => l.menu_rows().find_map(|(key, r)| (key == i).then_some(r))?,
                _ => frame.rect,
            };
            return Some(panel.physical_rect(logical, frame.project(rect)));
        }
    };
    let visible = panel.scrolling_viewport(logical);
    (visible.contains(rect.origin) && visible.contains(rect.origin + rect.size))
        .then(|| panel.physical_rect(logical, rect))
}

pub fn target_present(state: &EditorState, now: u64, (w, h): (f32, f32), target: Target) -> bool {
    if !state.property_panel_visible() {
        return false;
    }
    let physical = crate::widgets::host_canvas_geometry::property_panel_rect(state, w, h);
    PropertyPanel::for_selection_at(state, now)
        .and_then(|panel| physical_bounds(&panel, physical, target))
        .is_some()
}

fn node(role: Role, label: &str, r: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    let [Point2D { x, y }, end] = [r.origin, r.origin + r.size];
    node.set_bounds(accesskit::Rect::new(
        x.into(),
        y.into(),
        end.x.into(),
        end.y.into(),
    ));
    node.add_action(Action::Focus);
    node.add_action(Action::Click);
    node
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    panel: &PropertyPanel,
    rect: Rect,
) {
    let Some(view) = panel.scale else { return };
    let inspector = &state.ui.scale_inspector;
    let t = |key| crate::widgets::editor_state_ext::translate(&state.editor_ui, key);
    let buttons = [Button::Close, Button::Presets];
    let fields = [Field::Width, Field::Height, Field::Factor];
    let targets = [Target::Button(buttons[0])]
        .into_iter()
        .chain(fields.map(Target::Input))
        .chain([Target::Button(buttons[1])])
        .chain(ScalePivot::ALL.map(|p| Target::Button(Button::Pivot(p))));
    let mut children = Vec::with_capacity(15);
    for target in targets {
        let Some(r) = physical_bounds(panel, rect, target) else {
            continue;
        };
        let id = target.id();
        let mut n = match target {
            Target::Input(field) => {
                let current = state.ui.property_focus == Some(PropertyFocus::Scale(field));
                let label = match field {
                    Field::Width => t("workspace.quality.field.width"),
                    Field::Height => t("workspace.quality.field.height"),
                    Field::Factor => {
                        shape_style::control_text(panel.locale, "Scale factor", "缩放倍率")
                    }
                };
                let mut n = node(Role::TextInput, label, r);
                n.set_value(if current {
                    tree.focus = id;
                    state.ui.property_input.text().to_owned()
                } else {
                    panel.scale_input_value(field)
                });
                n
            }
            Target::Button(Button::Presets) => {
                let mut n = node(Role::ComboBox, t("variables.presets"), r);
                n.set_expanded(view.presets_open);
                if view.presets_open {
                    n.set_controls(vec![Target::List.id()]);
                }
                n
            }
            Target::Button(Button::Close) => node(Role::Button, t("common.close"), r),
            Target::Button(Button::Pivot(pivot)) => {
                let names = [
                    ("Top left", "左上"),
                    ("Top", "上"),
                    ("Top right", "右上"),
                    ("Left", "左"),
                    ("Center", "中心"),
                    ("Right", "右"),
                    ("Bottom left", "左下"),
                    ("Bottom", "下"),
                    ("Bottom right", "右下"),
                ];
                let (en, zh) = names[pivot.index()];
                let mut n = node(
                    Role::Button,
                    shape_style::control_text(panel.locale, en, zh),
                    r,
                );
                n.set_toggled(if pivot == view.pivot {
                    Toggled::True
                } else {
                    Toggled::False
                });
                n
            }
            _ => continue,
        };
        if let Target::Button(b) = target {
            if state.ui.property_focus.is_none() && inspector.button_focus == Some(b) {
                tree.focus = id;
            }
            if let Button::Pivot(_) = b {
                n.set_description(shape_style::control_text(
                    panel.locale,
                    "Scale anchor",
                    "缩放锚点",
                ));
            }
        }
        children.push(id);
        tree.nodes.push((id, n));
    }
    if let Some(r) = physical_bounds(panel, rect, Target::List) {
        let id = Target::List.id();
        let mut list = node(Role::ListBox, t("variables.presets"), r);
        tree.focus = id;
        let mut options = Vec::with_capacity(SCALE_PRESETS.len());
        for (i, ratio) in SCALE_PRESETS.into_iter().enumerate() {
            let target = Target::Preset(i);
            let Some(r) = physical_bounds(panel, rect, target) else {
                continue;
            };
            let id = target.id();
            options.push(id);
            let mut row = node(Role::ListBoxOption, &factor_label(ratio), r);
            row.set_selected(view.preset_focus == Some(i));
            if view.preset_focus == Some(i) {
                tree.focus = id;
            }
            tree.nodes.push((id, row));
        }
        list.set_children(options);
        children.push(id);
        tree.nodes.push((id, list));
    }
    if let Some((_, node)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        node.set_children(children);
    }
}
