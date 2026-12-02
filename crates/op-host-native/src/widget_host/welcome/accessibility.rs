use super::*;
use accesskit::{Action as AxAction, Node, NodeId, Role, Tree, TreeUpdate};
use op_editor_core::editor_ui_state::onboarding::STEPS;

const ROOT: u64 = 0;
const DIALOG: u64 = 0x0a70_0000;
const FIRST: u64 = DIALOG + 16;
const COMPOSER: u64 = op_editor_ui::accessibility_regions::AI_CHAT_WIDGET_ID;

impl WidgetHostNative {
    pub(in crate::widget_host) fn welcome_tree(&self, w: f32, h: f32) -> Option<TreeUpdate> {
        if !self.welcome_surface() || self.welcome_modal_open() {
            return None;
        }
        let state = &self.editor_state;
        let ui = &state.editor_ui.welcome;
        let mut root = Node::new(Role::Window);
        root.set_children(vec![NodeId(DIALOG)]);
        let mut group = Node::new(if ui.step.is_some() {
            Role::Dialog
        } else {
            Role::Group
        });
        let title = ui
            .step
            .map(|i| format!("{} · Step {} of {}", STEPS[i], i + 1, STEPS.len()))
            .unwrap_or_else(|| "New chat".into());
        group.set_label(title);
        let mut ids = vec![];
        let mut nodes = vec![(NodeId(ROOT), root)];
        let mut focus = NodeId(DIALOG);
        for (idx, control) in view::controls(state, w, h).iter().enumerate() {
            let id = NodeId(FIRST + idx as u64);
            let mut node = Node::new(if matches!(control.action, Action::Mcp(_)) {
                Role::Switch
            } else {
                Role::Button
            });
            node.set_label(control.label.clone());
            if let Some(source) = &control.subtitle {
                node.set_description(source.clone());
            }
            node.set_bounds(accesskit::Rect::new(
                control.rect.origin.x as f64,
                control.rect.origin.y as f64,
                (control.rect.origin.x + control.rect.size.x) as f64,
                (control.rect.origin.y + control.rect.size.y) as f64,
            ));
            if let Action::Mcp(cli) = control.action {
                node.set_toggled(
                    if state.editor_ui.agent_settings.mcp_cli_enabled[cli.index()] {
                        accesskit::Toggled::True
                    } else {
                        accesskit::Toggled::False
                    },
                );
            }
            node.add_action(AxAction::Click);
            node.add_action(AxAction::Focus);
            nodes.push((id, node));
            ids.push(id);
            if ui.keyboard_focus == Some(idx) {
                focus = id;
            }
        }
        if ui.step.is_none() {
            let rect = view::landing_composer_rect(state, w, h, self.now_ms);
            let mut node = Node::new(Role::TextInput);
            node.set_label("Chat message");
            node.set_value(state.chat.input.text());
            node.add_action(AxAction::Focus);
            node.set_bounds(accesskit::Rect::new(
                rect.origin.x as f64,
                rect.origin.y as f64,
                (rect.origin.x + rect.size.x) as f64,
                (rect.origin.y + rect.size.y) as f64,
            ));
            ids.push(NodeId(COMPOSER));
            nodes.push((NodeId(COMPOSER), node));
            if ui.keyboard_focus.is_none() && state.chat.focused {
                focus = NodeId(COMPOSER);
            }
        }
        group.set_children(ids);
        nodes.push((NodeId(DIALOG), group));
        let mut tree = TreeUpdate {
            nodes,
            tree: Some(Tree::new(NodeId(ROOT))),
            tree_id: accesskit::TreeId::ROOT,
            focus,
        };
        if ui.step.is_none() {
            let rect = view::landing_composer_rect(state, w, h, self.now_ms);
            let panel =
                op_editor_ui::widgets::AIChatPlaceholder::from_editor_at(state, self.now_ms);
            op_editor_ui::accessibility_regions::extend_chat_composer(
                &mut tree,
                &panel,
                state,
                rect,
                (w, h),
                self.now_ms,
            );
        }
        Some(tree)
    }
    pub(in crate::widget_host) fn welcome_ax_action(
        &mut self,
        id: u64,
        focus: bool,
    ) -> Option<bool> {
        if !self.welcome_surface() || self.welcome_modal_open() {
            return None;
        }
        if id == COMPOSER && self.editor_state.editor_ui.welcome.step.is_none() {
            self.editor_state.chat.focus_input_at_end(self.now_ms);
            self.editor_state.editor_ui.welcome.keyboard_focus = None;
            self.mark_dirty();
            return Some(true);
        }
        let idx = id.checked_sub(FIRST).and_then(|i| usize::try_from(i).ok());
        let items = view::controls(
            &self.editor_state,
            self.last_viewport_w,
            self.last_viewport_h,
        );
        if let Some((idx, item)) = idx.and_then(|idx| items.get(idx).map(|it| (idx, it))) {
            if focus {
                self.focus_welcome_control(idx, &items);
                self.mark_dirty();
            } else {
                self.welcome_action(item.action);
            }
            Some(true)
        } else if self.editor_state.editor_ui.welcome.step.is_none()
            && self
                .welcome_tree(self.last_viewport_w, self.last_viewport_h)
                .is_some_and(|tree| tree.nodes.iter().any(|(node, _)| node.0 == id))
        {
            // A child of the real composer owns this action in the normal AX router.
            None
        } else {
            Some(false)
        }
    }
}
