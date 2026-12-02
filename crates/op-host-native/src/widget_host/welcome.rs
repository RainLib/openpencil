//! Window-level first-run takeover. Normal chat and settings own all mutations.
use super::WidgetHostNative;
use crate::backend::NativeFrameBackend;
use op_editor_core::{host_settings_commit::SettingsCommitScope, AgentSettingsTab};
use op_editor_ui::{
    widgets::{
        agent_settings_panel::AgentSettingsHit,
        agent_settings_press_flow as settings,
        editor_navigation_host::NavigationHost,
        welcome::{self as view, Action},
        AIChatHit,
    },
    Point2D,
};

mod accessibility;
#[cfg(test)]
mod tests;

impl WidgetHostNative {
    pub fn show_welcome_tour(&mut self, first_launch: bool) {
        self.editor_state
            .editor_ui
            .welcome
            .show(self.now_ms, first_launch);
        self.mark_dirty();
    }
    pub fn show_new_chat_landing(&mut self) {
        let ui = &mut self.editor_state.editor_ui;
        ui.home.hide();
        ui.workspace.visible = false;
        ui.welcome.landing = true;
        ui.welcome.history_error = None;
        ui.welcome.keyboard_focus = None;
        ui.welcome.hover = None;
        self.editor_state.chat.focus_input_at_end(self.now_ms);
        self.mark_dirty();
    }
    pub(super) fn welcome_surface(&self) -> bool {
        let w = &self.editor_state.editor_ui.welcome;
        w.step.is_some() || w.landing
    }
    pub(super) fn welcome_modal_open(&self) -> bool {
        let ui = &self.editor_state.editor_ui;
        ui.agent_settings_open || ui.login_modal_open || ui.account_menu_open
    }
    fn close_tour(&mut self) {
        self.editor_state.editor_ui.welcome.close();
        if self.editor_state.editor_ui.welcome.landing {
            self.show_new_chat_landing();
        }
    }
    fn enter_chat_from_landing(&mut self) {
        let ui = &mut self.editor_state.editor_ui;
        ui.welcome.landing = false;
        ui.welcome.hover = None;
        ui.enter_chat_tab();
    }
    /// The desktop has already mounted the source document and resolved the stable chat ID.
    pub fn open_landing_conversation(&mut self, index: usize) {
        if self.editor_state.chat.active_index() != index {
            self.dispatch_chat_click(AIChatHit::SwitchTab(index));
        }
        self.editor_state.editor_ui.home.hide();
        self.editor_state.editor_ui.workspace.visible = false;
        self.editor_state.editor_ui.welcome.keyboard_focus = None;
        self.enter_chat_from_landing();
        self.editor_state.chat.expand();
        self.mark_dirty();
    }
    fn dispatch_welcome_settings(&mut self, hit: AgentSettingsHit) {
        let outcome = settings::apply_agent_settings_hit(
            &mut self.editor_state,
            hit,
            SettingsCommitScope::Operator,
            self.now_ms,
        );
        self.finish_agent_settings_press(outcome);
    }
    fn welcome_action(&mut self, action: Action) {
        let now = self.now_ms;
        match action {
            Action::Next => {
                if self.editor_state.editor_ui.welcome.step == Some(6) {
                    self.close_tour();
                } else {
                    self.editor_state.editor_ui.welcome.next(now);
                }
            }
            Action::Close => {
                let w = &mut self.editor_state.editor_ui.welcome;
                w.close_confirm = true;
                w.keyboard_focus = Some(0);
                w.hover = None;
            }
            Action::CancelClose => {
                let w = &mut self.editor_state.editor_ui.welcome;
                w.close_confirm = false;
                w.keyboard_focus = None;
                w.hover = None;
            }
            Action::Postpone => {
                self.editor_state.editor_ui.welcome.postpone();
                if self.editor_state.editor_ui.welcome.landing {
                    self.show_new_chat_landing();
                }
            }
            Action::ReplayIntro => self.editor_state.editor_ui.welcome.go(0, now),
            Action::CloseConfig => {
                let w = &mut self.editor_state.editor_ui.welcome;
                w.config_expanded = false;
                w.keyboard_focus = None;
                w.hover = None;
            }
            Action::Back => {
                if let Some(step) = self.editor_state.editor_ui.welcome.step {
                    self.editor_state
                        .editor_ui
                        .welcome
                        .go(step.saturating_sub(1), now);
                }
            }
            Action::Step(step) => self.editor_state.editor_ui.welcome.go(step, now),
            Action::Mute => {
                let w = &mut self.editor_state.editor_ui.welcome;
                w.muted = !w.muted;
                w.save_requested = true;
            }
            Action::Connect(provider) => {
                self.editor_state.editor_ui.agent_settings_open = true;
                self.editor_state.editor_ui.agent_settings.tab = AgentSettingsTab::Agents;
                let settings = &self.editor_state.editor_ui.agent_settings;
                if !settings.provider_verified_connected(provider)
                    && settings.provider_connection[provider.index()].phase
                        == op_editor_core::agent_settings::ProviderConnectPhase::Idle
                {
                    self.dispatch_welcome_settings(AgentSettingsHit::Connect(provider));
                }
            }
            Action::Preset(preset) => {
                self.editor_state.editor_ui.agent_settings_open = true;
                self.editor_state.editor_ui.agent_settings.tab = AgentSettingsTab::Agents;
                self.dispatch_welcome_settings(AgentSettingsHit::AddProvider);
                self.dispatch_welcome_settings(AgentSettingsHit::SelectBuiltinAgentPreset {
                    index: None,
                    preset,
                });
            }
            Action::Settings(tab) => {
                self.editor_state.editor_ui.agent_settings_open = true;
                self.editor_state.editor_ui.agent_settings.tab = tab;
            }
            Action::Mcp(cli) => self.dispatch_welcome_settings(AgentSettingsHit::ToggleMcpCli(cli)),
            Action::ShowConfig => {
                let w = &mut self.editor_state.editor_ui.welcome;
                w.config_expanded = !w.config_expanded;
                w.keyboard_focus = None;
                w.hover = None;
            }
            Action::CopyConfig => {
                self.dispatch_welcome_settings(AgentSettingsHit::CopyMcpClientConfig)
            }
            Action::Community(index) => {
                if let Some(url) = view::community_url(index) {
                    super::press_helpers::open_external_url(url);
                }
            }
            Action::NewChat => {
                if !self.editor_state.chat.messages.is_empty()
                    || !self.editor_state.chat.input.text().is_empty()
                {
                    self.editor_state.chat.new_tab();
                    self.editor_state.rebuild_chat_models();
                    self.force_rotate_chat_owner();
                }
                self.show_new_chat_landing();
            }
            Action::Canvas | Action::Browser => {
                self.editor_state.editor_ui.welcome.landing = false;
                self.editor_state.chat.blur_input(now);
                if action == Action::Browser {
                    if op_editor_core::browser_layer::can_toggle_sidebar(&self.editor_state) {
                        op_editor_core::browser_layer::request_sidebar_toggle(
                            &mut self.editor_state,
                        );
                    } else {
                        self.editor_state.editor_ui.import_source =
                            op_editor_core::figma_import_state::ImportSource::Html;
                        self.editor_state.editor_ui.figma_import_open = true;
                    }
                }
            }
            Action::Home => {
                self.editor_state.editor_ui.welcome.landing = false;
                self.editor_state.editor_ui.home.visible = true;
                self.editor_state.chat.blur_input(now);
            }
            Action::MoreHistory => {
                let w = &mut self.editor_state.editor_ui.welcome;
                w.history_expanded = !w.history_expanded;
                w.history_scroll = 0.;
                w.hover = None;
                w.keyboard_focus = None;
            }
            Action::History(target) => {
                self.editor_state.editor_ui.pending_file_action =
                    Some(op_editor_core::FileAction::OpenChatHistory(target));
            }
            Action::MoreSuggestions => {
                let w = &mut self.editor_state.editor_ui.welcome;
                w.suggestions_expanded = !w.suggestions_expanded;
            }
            Action::Suggested(index) => {
                if let Some(prompt) = view::SUGGESTIONS.get(index) {
                    self.editor_state.chat.set_input_text(*prompt);
                    self.editor_state.chat.focus_input_at_end(now);
                }
            }
            Action::Replay => self.show_welcome_tour(false),
            Action::WindowCommand(hit) => {
                if hit != op_editor_ui::widgets::TopBarHit::Account {
                    self.editor_state.editor_ui.welcome.landing = false;
                    self.editor_state.chat.blur_input(now);
                }
                self.prepare_top_bar_hit(hit);
                self.activate_top_bar_command(hit, self.last_viewport_w, self.last_viewport_h);
            }
        }
        self.mark_dirty();
    }

    pub(super) fn paint_welcome(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        w: f32,
        h: f32,
    ) -> bool {
        if !self.welcome_surface() {
            return false;
        }
        view::paint(frame, &self.editor_state, w, h, self.now_ms);
        self.paint_account_menu_overlay(frame, w, h);
        self.paint_login_modal_overlay(frame, w, h);
        self.paint_agent_settings_modal_overlay(frame, w, h);
        true
    }

    pub(super) fn press_welcome(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        if !self.welcome_surface() {
            return false;
        }
        if self.editor_state.editor_ui.agent_settings_open {
            self.dispatch_agent_settings_press(x, y, w, h);
            return true;
        }
        if self.editor_state.editor_ui.login_modal_open {
            self.dispatch_login_modal_press(x, y, w, h);
            return true;
        }
        if self.editor_state.editor_ui.account_menu_open {
            self.dispatch_account_menu_press(x, y, w, h);
            return true;
        }
        self.editor_state.editor_ui.welcome.keyboard_focus = None;
        let p = Point2D::new(x, y);
        if self.editor_state.editor_ui.welcome.step.is_none() {
            let rect = view::landing_composer_rect(&self.editor_state, w, h, self.now_ms);
            if (rect.contains(p) || self.landing_composer_popup_open())
                && self.press_editor_navigation(p, w, h)
            {
                self.finish_landing_send();
                return true;
            }
            let hit = op_editor_ui::widgets::AIChatPlaceholder::from_editor_at(
                &self.editor_state,
                self.now_ms,
            )
            .hit_test_current_build(rect, p);
            if let Some(chat_hit) = hit {
                if !matches!(chat_hit, AIChatHit::Resize(_) | AIChatHit::DragHandle) {
                    self.dispatch_chat_click(chat_hit);
                    self.finish_landing_send();
                }
                return true;
            }
            if self.editor_state.editor_ui.chat_model_picker.open {
                self.editor_state.editor_ui.chat_model_picker.open = false;
                self.mark_dirty();
                return true;
            }
        }
        if let Some((_, item)) = view::hit(&self.editor_state, w, h, p) {
            self.welcome_action(item.action);
        }
        true
    }

    pub(super) fn landing_composer_popup_open(&self) -> bool {
        let state = &self.editor_state;
        state.editor_ui.welcome.landing
            && (state.editor_ui.chat_model_picker.open
                || state.editor_ui.composer_context_focus.open()
                || state.editor_ui.parallel_agents_picker_open
                || state.chat.mention_query().is_some())
    }

    fn finish_landing_send(&mut self) {
        if self.editor_state.chat.pending_send.is_some()
            || !self.editor_state.chat.messages.is_empty()
        {
            self.enter_chat_from_landing();
        }
    }
    pub fn welcome_key(&mut self, key: &str, shift: bool, command: bool) -> bool {
        if !self.welcome_surface() || self.welcome_modal_open() {
            return false;
        }
        let on_tour = self.editor_state.editor_ui.welcome.step.is_some();
        if !on_tour && self.landing_composer_popup_open() {
            return false;
        }
        let items = view::controls(
            &self.editor_state,
            self.last_viewport_w,
            self.last_viewport_h,
        );
        let focus = self.editor_state.editor_ui.welcome.keyboard_focus;
        match key {
            "Tab" if !items.is_empty() => {
                let len = items.len();
                let idx = if shift {
                    focus.map_or(len - 1, |old| (old + len - 1) % len)
                } else {
                    focus.map_or(0, |old| (old + 1) % len)
                };
                self.focus_welcome_control(idx, &items);
            }
            "Enter" | " " if focus.is_some() => {
                if let Some(item) = focus.and_then(|n| items.get(n)) {
                    self.welcome_action(item.action);
                }
            }
            "Escape" if self.editor_state.editor_ui.welcome.close_confirm => {
                self.welcome_action(Action::CancelClose)
            }
            "Escape" if self.editor_state.editor_ui.welcome.config_expanded => {
                self.welcome_action(Action::CloseConfig)
            }
            _ if self.editor_state.editor_ui.welcome.close_confirm
                || self.editor_state.editor_ui.welcome.config_expanded => {}
            "Escape" if on_tour => self.welcome_action(Action::Close),
            "ArrowLeft" if on_tour => self.welcome_action(Action::Back),
            "Enter" | "ArrowRight" if on_tour => self.welcome_action(Action::Next),
            "Enter" if !shift && !command => {
                self.dispatch_chat_click(AIChatHit::Send);
                self.finish_landing_send();
            }
            _ if !on_tour => return false,
            _ => {}
        }
        self.mark_dirty();
        true
    }

    fn focus_welcome_control(&mut self, idx: usize, items: &[view::Control]) {
        self.editor_state.editor_ui.welcome.keyboard_focus = Some(idx);
        let Some(item) = items.get(idx) else {
            return;
        };
        if self.editor_state.editor_ui.welcome.step.is_none() {
            if matches!(item.action, Action::History(_)) {
                let (w, h) = (self.last_viewport_w, self.last_viewport_h);
                let ui = &self.editor_state.editor_ui.welcome;
                if let Some(viewport) = view::history_viewport(w, h, ui.history_expanded) {
                    let bottom = item.rect.origin.y + item.rect.size.y;
                    let shift = if item.rect.origin.y < viewport.origin.y {
                        item.rect.origin.y - viewport.origin.y
                    } else {
                        (bottom - viewport.origin.y - viewport.size.y).max(0.)
                    };
                    self.editor_state.editor_ui.welcome.history_scroll = (ui.history_scroll
                        + shift)
                        .clamp(0., view::max_history_scroll(&self.editor_state, w, h));
                }
            }
            return;
        }
        if matches!(
            item.action,
            Action::Mcp(_)
                | Action::Settings(_)
                | Action::Community(_)
                | Action::ShowConfig
                | Action::CopyConfig
                | Action::Preset(_)
                | Action::Connect(_)
        ) {
            let bottom = item.rect.origin.y + item.rect.size.y;
            let delta = if item.rect.origin.y < 58. {
                item.rect.origin.y - 58.
            } else {
                (bottom - (self.last_viewport_h - 84.)).max(0.)
            };
            self.editor_state.editor_ui.welcome.scroll += delta;
            self.editor_state.editor_ui.welcome.scroll =
                self.editor_state.editor_ui.welcome.scroll.clamp(
                    0.,
                    view::max_scroll(
                        &self.editor_state,
                        self.last_viewport_w,
                        self.last_viewport_h,
                    ),
                );
        }
    }
    pub(super) fn welcome_hover(&mut self, x: f32, y: f32) -> Option<bool> {
        if !self.welcome_surface() || self.welcome_modal_open() {
            return None;
        }
        if self.landing_composer_popup_open() {
            if let Some(changed) = self.hover_editor_navigation(Point2D::new(x, y)) {
                return Some(changed);
            }
        }
        let hit = view::hit(
            &self.editor_state,
            self.last_viewport_w,
            self.last_viewport_h,
            Point2D::new(x, y),
        )
        .map(|(idx, _)| idx);
        let w = &mut self.editor_state.editor_ui.welcome;
        let changed = w.hover != hit;
        w.hover = hit;
        if changed {
            self.mark_dirty();
        }
        Some(changed)
    }
}
