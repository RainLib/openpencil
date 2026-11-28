//! Common routing for the two professional-editor hosts. The trait methods
//! at the end of the pipeline keep platform focus, clipboard, and history
//! ownership with the hosts.

use super::ai_chat_run_settings as run_settings;
use super::editor_navigation::{self as nav, Action, Outcome};
use super::file_menu::{self, FileMenu, FileMenuChoice, FileMenuKey, MenuHit};
use super::press_flow;
use super::property_panel::path_inspector;
use super::LayerPanelHit;
use crate::{layout_scene::LayoutScene, Point2D, Rect};
use op_editor_core::{
    toolbar_state::EditorNavigationView as View, EditorState, Tool, ToolbarAction,
};

#[path = "editor_navigation_host_context.rs"]
mod context;

fn toggle_inspector(state: &mut EditorState) {
    let ui = &mut state.editor_ui;
    ui.property_panel_collapsed = !ui.property_panel_collapsed;
    ui.property_panel_disclosure_hovered = false;
}

pub trait NavigationHost {
    fn navigation_state(&mut self) -> &mut EditorState;
    fn navigation_scene(&mut self) -> (&mut EditorState, &LayoutScene);
    fn navigation_cached_scene(&self) -> (&EditorState, &LayoutScene);
    fn navigation_metrics(&self) -> (f32, f32, u64);
    fn navigation_composer(&self, w: f32, h: f32) -> Option<Rect>;
    fn navigation_input_active(&self) -> bool;
    fn navigation_blur(&mut self);
    fn navigation_invalidate(&mut self);
    fn navigation_tool(&mut self, tool: Tool);
    fn navigation_toolbar(&mut self, action: ToolbarAction);
    fn navigation_duplicate(&mut self);
    fn navigation_delete(&mut self);
    fn navigation_play(&mut self) -> bool;
    fn navigation_menu_effect(&mut self, effect: super::editor_menus::Effect) -> bool;
    fn navigation_scale_key(&mut self, _: &str, _: (bool, bool, bool)) -> Option<bool> {
        None
    }
    fn clear_editor_menu_focus_on_press(&mut self, point: Point2D, w: f32, h: f32);
    fn navigation_file_anchor(&self, w: f32) -> Rect;
    fn navigation_file_choice(&mut self, choice: FileMenuChoice);

    fn press_mixed_stroke_edge(&mut self, point: Point2D, w: f32, h: f32) -> bool {
        super::property_panel::mixed_stroke_edges::press(self, point, w, h)
    }

    /// File pointer, keyboard and accessibility activation share the same
    /// catalog. The host remains responsible for file permissions and IO.
    fn press_editor_file_menu(&mut self, point: Point2D, w: f32) {
        let (_, h, _) = self.navigation_metrics();
        let anchor = self.navigation_file_anchor(w);
        let menu = FileMenu::from_editor_ui(&self.navigation_state().editor_ui, 0);
        let panel = menu.rect_in(anchor, w, h);
        match menu.hit(panel, point) {
            MenuHit::Row(row) => {
                if let Some(choice) = menu.choice_for_row(row) {
                    finish_file_menu_key(self, FileMenuKey::Run(choice));
                }
            }
            MenuHit::Inside => {}
            MenuHit::Outside => {
                self.navigation_blur();
                file_menu::close(
                    &mut self.navigation_state().editor_ui,
                    anchor.contains(point),
                );
                self.navigation_invalidate();
            }
        }
    }

    fn editor_file_menu_a11y_action(&mut self, id: u64, focus: bool) -> Option<bool> {
        if !file_menu::is_file_menu_id(id) {
            if focus && !self.navigation_state().editor_ui.file_menu_open {
                self.navigation_state().editor_ui.file_menu_return_focus = false;
            }
            return None;
        }
        if !file_menu::available(self.navigation_state()) {
            return Some(false);
        }
        if id == file_menu::FILE_MENU_TRIGGER_ID && !focus {
            self.navigation_blur();
            self.navigation_state()
                .editor_ui
                .editor_menus
                .returned_focus = None;
            op_editor_core::host_press_transitions::toggle_file_menu(
                &mut self.navigation_state().editor_ui,
            );
            self.navigation_invalidate();
            return Some(true);
        }
        let (w, h, _) = self.navigation_metrics();
        let anchor = self.navigation_file_anchor(w);
        let action = file_menu::semantic_action(self.navigation_state(), id, focus, anchor, (w, h));
        Some(action.is_some_and(|action| finish_file_menu_key(self, action)))
    }

    /// Both input hosts keep the real selection and commit an in-flight
    /// field the same way when assistive technology activates chrome.
    fn workspace_control_action(&mut self, target: u64, is_focus: bool) -> bool {
        use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
        let Some(control) = crate::workspace_accessibility::control_for_id(target) else {
            return false;
        };
        let (w, h, now) = self.navigation_metrics();
        if !crate::accessibility_regions::chrome_control_present(
            self.navigation_state(),
            target,
            w,
            h,
        ) {
            return false;
        }
        self.navigation_blur();
        let state = self.navigation_state();
        state.editor_ui.editor_chrome_motion.keyboard_focus = Some(control);
        if !is_focus {
            match control {
                ChromeControl::Play => return self.navigation_play(),
                ChromeControl::Sidebar => super::host_canvas_geometry::toggle_editor_sidebar(state),
                ChromeControl::Inspector => toggle_inspector(state),
                ChromeControl::WorkspaceTab(tab) => {
                    super::slides_panel_flow::select_tab_at(state, tab, now);
                }
            }
        }
        self.navigation_invalidate();
        true
    }

    fn toggle_editor_navigation(&mut self, view: View) {
        if !nav::search_available(self.navigation_state()) {
            return;
        }
        self.navigation_blur();
        let (_, _, now) = self.navigation_metrics();
        nav::toggle(self.navigation_state(), view, now);
        self.navigation_invalidate();
    }

    fn press_editor_navigation(&mut self, point: Point2D, w: f32, h: f32) -> bool {
        path_inspector::blur(self);
        super::ai_chat_team_navigation::clear_focus(self);
        self.clear_editor_menu_focus_on_press(point, w, h);
        self.navigation_state().editor_ui.file_menu_return_focus = false;
        let (_, _, now) = self.navigation_metrics();
        if let Some(changed) = super::dashboard::press(self.navigation_state(), point, w, h, now) {
            if changed {
                self.navigation_invalidate();
            }
            return true;
        }
        if let Some(composer) = self.navigation_composer(w, h) {
            if run_settings::opening_press(self.navigation_state(), composer, point) {
                self.commit_inputs_for_run_settings();
            }
            if run_settings::press(self.navigation_state(), composer, (w, h), point, now) {
                self.navigation_invalidate();
                return true;
            }
        }
        let outcome = nav::press(self.navigation_state(), point, w, h, now);
        self.finish_editor_navigation(outcome, w, h) == Some(true)
            || path_inspector::press(self, point)
    }

    fn dismiss_editor_navigation(&mut self) -> bool {
        let (_, _, now) = self.navigation_metrics();
        let was_visible = nav::available(self.navigation_state());
        if self
            .navigation_state()
            .editor_ui
            .editor_navigation
            .view
            .is_none()
        {
            return false;
        }
        nav::dismiss(self.navigation_state(), now);
        self.navigation_invalidate();
        was_visible
    }

    fn editor_navigation_a11y_action(&mut self, id: u64, focus: bool) -> Option<bool> {
        if let Some(result) = path_inspector::access_action(self, id, focus) {
            return Some(result);
        }
        if let Some(result) =
            super::property_panel::mixed_stroke_edges::access_action(self, id, focus)
        {
            return Some(result);
        }
        if let Some(view) = nav::trigger_view(id) {
            if !focus && nav::search_available(self.navigation_state()) {
                self.toggle_editor_navigation(view);
                return Some(true);
            }
            return None;
        }
        let (w, h, now) = self.navigation_metrics();
        let outcome = nav::action_for_node(self.navigation_state(), id, focus, w, h, now)?;
        self.finish_editor_navigation(outcome, w, h)
    }

    fn insert_editor_navigation_text(&mut self, text: &str) -> bool {
        let (_, _, now) = self.navigation_metrics();
        if !run_settings::text(self.navigation_state(), text, now)
            && !nav::text(self.navigation_state(), text, now)
        {
            return false;
        }
        self.navigation_invalidate();
        true
    }

    fn insert_editor_navigation_char(&mut self, ch: char) -> bool {
        self.insert_editor_navigation_text(ch.encode_utf8(&mut [0; 4]))
    }

    fn press_inspector_disclosure(&mut self, point: Point2D, width: f32) -> bool {
        let (_, height, _) = self.navigation_metrics();
        if !super::editor_panel_chrome::inspector_button_at(self.navigation_state(), width, height)
            .is_some_and(|rect| rect.contains(point))
        {
            return super::editor_panel_chrome::collapsed_inspector_header(
                self.navigation_state(),
                width,
            )
            .is_some_and(|header| header.contains(point));
        }
        self.navigation_blur();
        toggle_inspector(self.navigation_state());
        self.navigation_invalidate();
        true
    }

    fn hover_editor_navigation(&mut self, point: Point2D) -> Option<bool> {
        let (w, h, now) = self.navigation_metrics();
        if let Some(changed) = super::dashboard::hover(self.navigation_state(), point, w, h, now) {
            return Some(changed);
        }
        if let Some(composer) = self.navigation_composer(w, h) {
            if let Some(changed) =
                run_settings::hover(self.navigation_state(), composer, (w, h), point, now)
            {
                if changed {
                    self.navigation_invalidate();
                }
                return Some(changed);
            }
        }
        if super::editor_panel_chrome::inspector_hover(self.navigation_state(), point, w) {
            self.navigation_invalidate();
            return Some(true);
        }
        let changed = nav::hover(self.navigation_state(), point, w, h, now)?;
        if changed {
            self.navigation_invalidate();
        }
        Some(changed)
    }

    fn scroll_editor_navigation(
        &mut self,
        point: Point2D,
        delta: f32,
        w: f32,
        h: f32,
    ) -> Option<bool> {
        let (_, _, now) = self.navigation_metrics();
        if let Some(changed) =
            super::dashboard::scroll(self.navigation_state(), point, delta, w, h, now)
        {
            return Some(changed);
        }
        if let Some(composer) = self.navigation_composer(w, h) {
            if let Some(changed) =
                run_settings::scroll(self.navigation_state(), composer, (w, h), point, delta, now)
            {
                if changed {
                    self.navigation_invalidate();
                }
                return Some(changed);
            }
        }
        if self.navigation_state().editor_ui.file_menu_open {
            let anchor = self.navigation_file_anchor(w);
            let changed = file_menu::scroll(self.navigation_state(), anchor, (w, h), point, delta)?;
            if changed {
                self.navigation_invalidate();
            }
            return Some(changed);
        }
        let changed =
            nav::scroll(self.navigation_state(), point, delta, w, h, now).or_else(|| {
                super::editor_menus::scroll(self.navigation_state(), point, delta, (w, h), now)
            })?;
        if changed {
            self.navigation_invalidate();
        }
        Some(changed)
    }

    fn apply_run_settings_a11y(&mut self, id: u64, is_focus: bool) -> Option<bool> {
        let (w, h, now) = self.navigation_metrics();
        let rect = self.navigation_composer(w, h)?;
        if id == run_settings::accessibility::TRIGGER_ID
            && !is_focus
            && !run_settings::visible(self.navigation_state())
        {
            self.commit_inputs_for_run_settings();
        }
        let action = run_settings::accessibility::action(
            self.navigation_state(),
            id,
            is_focus,
            rect,
            (w, h),
            now,
        );
        if action == Some(true) {
            self.navigation_invalidate();
        }
        if action.is_none() && is_focus && !run_settings::visible(self.navigation_state()) {
            if self
                .navigation_state()
                .editor_ui
                .run_settings
                .focus
                .take()
                .is_some()
            {
                self.navigation_invalidate();
            }
        }
        action
    }

    fn commit_inputs_for_run_settings(&mut self) {
        let composer_focused = self.navigation_state().chat.focused;
        self.navigation_blur();
        self.navigation_state().chat.focused = composer_focused;
    }

    fn open_editor_context_menu(
        &mut self,
        hit: Option<LayerPanelHit>,
        point: Point2D,
        w: f32,
        h: f32,
    ) -> press_flow::LayerContextMenuPress {
        context::open(self, hit, point, w, h)
    }

    /// `None` means the editor may keep dispatching. `Some(false)` means
    /// the navigation surface owns this input but needs its platform text
    /// or paste event rather than a second insertion on keydown.
    fn apply_editor_navigation_key(
        &mut self,
        key: &str,
        code: &str,
        value: Option<&str>,
        modifiers: (bool, bool, bool),
        dom_text: bool,
    ) -> Option<bool> {
        let (w, h, now) = self.navigation_metrics();
        if let Some(handled) =
            super::dashboard::key(self.navigation_state(), key, modifiers, w, h, now)
        {
            if handled {
                self.navigation_invalidate();
            }
            return Some(handled);
        }
        if let Some(handled) = super::scene_template_panel::goodies_keyboard::route(
            self.navigation_state(),
            key,
            modifiers,
            w,
            h,
            now,
        ) {
            if handled {
                self.navigation_invalidate();
            }
            return Some(handled);
        }
        if let Some(composer) = self.navigation_composer(w, h) {
            if let Some(handled) = run_settings::key(
                self.navigation_state(),
                composer,
                (w, h),
                key,
                value,
                modifiers,
                dom_text,
                now,
            ) {
                if handled {
                    self.navigation_invalidate();
                }
                return Some(handled);
            }
        }
        if self.navigation_state().editor_ui.file_menu_open {
            let anchor = self.navigation_file_anchor(w);
            if let Some(action) =
                file_menu::key(self.navigation_state(), anchor, (w, h), key, modifiers)
            {
                return Some(finish_file_menu_key(self, action));
            }
        }
        let outcome = nav::key(
            self.navigation_state(),
            key,
            value,
            modifiers,
            dom_text,
            (w, h),
            now,
        );
        if let Some(handled) = self.finish_editor_navigation(outcome, w, h) {
            return Some(handled);
        }
        if let Some(effect) =
            super::editor_menus::keyboard(self.navigation_state(), key, modifiers, now)
        {
            return Some(self.navigation_menu_effect(effect));
        }
        if let Some(result) = self.navigation_scale_key(key, modifiers) {
            return Some(result);
        }
        if let Some(result) =
            super::property_panel::mixed_stroke_edges::key(self, key, modifiers, w, h, now)
        {
            return Some(result);
        }
        if let Some(result) = path_inspector::key(self, key, modifiers) {
            return Some(result);
        }
        if self.navigation_input_active() || !nav::search_available(self.navigation_state()) {
            return None;
        }
        let (modified, shift, alt) = modifiers;
        if modified && !shift && !alt {
            let view = if key.eq_ignore_ascii_case("p") {
                Some(View::Commands)
            } else if key.eq_ignore_ascii_case("f") {
                Some(View::Layers)
            } else {
                None
            };
            if let Some(view) = view {
                self.toggle_editor_navigation(view);
                return Some(true);
            }
        }
        let action = nav::zoom_shortcut(key, code, modified, shift, alt)?;
        self.finish_editor_navigation(Outcome::Run(action), w, h)
    }

    fn finish_editor_navigation(&mut self, outcome: Outcome, w: f32, h: f32) -> Option<bool> {
        let (_, _, now) = self.navigation_metrics();
        match outcome {
            Outcome::Ignored => return None,
            Outcome::DeferText => return Some(false),
            Outcome::Handled => {}
            Outcome::Run(action) => match action {
                Action::Toolbar(button) => self.navigation_toolbar(button),
                Action::Tool(tool) => self.navigation_tool(tool),
                Action::Dashboard => {
                    super::dashboard::open(self.navigation_state(), now);
                }
                Action::Duplicate => self.navigation_duplicate(),
                Action::Delete => self.navigation_delete(),
                Action::MotionTimeline => self.navigation_state().toggle_motion_timeline(),
                Action::ZoomPercent(percent) => {
                    nav::zoom_percent(self.navigation_state(), percent, w, h)
                }
                Action::ZoomStep(increase) => super::host_overlay_geometry::status_bar_zoom(
                    self.navigation_state(),
                    increase,
                    w,
                    h,
                ),
                _ => {
                    let (state, scene) = self.navigation_scene();
                    match action {
                        Action::ZoomFit => {
                            super::host_overlay_geometry::zoom_to_fit(state, scene, w, h)
                        }
                        Action::ZoomSelection => nav::zoom_selection(state, scene, w, h),
                        Action::SelectLayer(id) => nav::select_result(state, scene, id, w, h),
                        _ => unreachable!(),
                    }
                }
            },
        }
        self.navigation_invalidate();
        Some(true)
    }
}

fn finish_file_menu_key(host: &mut (impl NavigationHost + ?Sized), action: FileMenuKey) -> bool {
    if let FileMenuKey::Run(choice) = action {
        file_menu::close(&mut host.navigation_state().editor_ui, false);
        host.navigation_file_choice(choice);
    }
    host.navigation_invalidate();
    true
}

/// Both host skins expose the same state and event hooks. Expand the
/// adapters next to each host so the shared widget code does not depend on
/// host crates or require exposing their private fields as public API.
#[macro_export]
macro_rules! impl_professional_editor_host {
    ($host:ty) => {
        impl $crate::widgets::editor_navigation_host::NavigationHost for $host {
            fn navigation_state(&mut self) -> &mut op_editor_core::EditorState {
                &mut self.editor_state
            }

            fn navigation_scene(
                &mut self,
            ) -> (
                &mut op_editor_core::EditorState,
                &$crate::layout_scene::LayoutScene,
            ) {
                self.refresh_layout_scene();
                (&mut self.editor_state, &self.layout_scene)
            }

            fn navigation_cached_scene(
                &self,
            ) -> (
                &op_editor_core::EditorState,
                &$crate::layout_scene::LayoutScene,
            ) {
                (&self.editor_state, &self.layout_scene)
            }

            fn navigation_metrics(&self) -> (f32, f32, u64) {
                (self.last_viewport_w, self.last_viewport_h, self.now_ms)
            }
            fn navigation_composer(&self, w: f32, h: f32) -> Option<$crate::Rect> {
                self.ai_chat_rect(w, h)
            }

            fn navigation_input_active(&self) -> bool {
                self.input_active()
            }
            fn navigation_invalidate(&mut self) {
                self.mark_dirty();
            }
            fn navigation_tool(&mut self, tool: op_editor_core::Tool) {
                self.apply_set_tool(tool);
            }
            fn navigation_toolbar(&mut self, action: op_editor_core::ToolbarAction) {
                self.dispatch_toolbar_action(action);
            }

            fn navigation_duplicate(&mut self) {
                self.apply_duplicate();
            }

            fn navigation_delete(&mut self) {
                self.apply_delete();
            }

            fn navigation_play(&mut self) -> bool {
                self.activate_top_bar_play()
            }

            fn navigation_scale_key(
                &mut self,
                key: &str,
                modifiers: (bool, bool, bool),
            ) -> Option<bool> {
                self.numeric_scale_key(key, modifiers)
            }

            fn navigation_menu_effect(
                &mut self,
                effect: $crate::widgets::editor_menus::Effect,
            ) -> bool {
                use op_editor_core::editor_ui_state::LayerContextTarget;
                use $crate::widgets::editor_menus::Effect;
                match effect {
                    Effect::Handled => {}
                    Effect::Shape(choice) => {
                        let action = $crate::widgets::press_flow::apply_shape_picker_choice(
                            &mut self.editor_state,
                            Some(choice),
                        );
                        return self.finish_shape_picker_press(action);
                    }
                    Effect::Tool(tool) => self.apply_set_tool(tool),
                    Effect::RailAction(action) => return self.dispatch_toolbar_action(action),
                    Effect::Layer(action, target) => {
                        self.dispatch_layer_context_action(action, target);
                        let ui = &mut self.editor_state.editor_ui;
                        if !action.restores_layer_row()
                            || !op_editor_core::editor_ui_state::editor_menus::dismiss(
                                ui,
                                op_editor_core::editor_ui_state::editor_menus::MenuKind::Layer,
                                true,
                                self.now_ms,
                            )
                        {
                            ui.layer_context_menu = None;
                        }
                    }
                    Effect::CopyAsPng(id) => {
                        if $crate::widgets::editor_menus::finish_layer_png_copy(
                            &mut self.editor_state,
                            &id,
                            self.now_ms,
                        ) {
                            self.deliver_layer_copy_png(id);
                        }
                    }
                    Effect::CopyAsText(format, id) => {
                        if let Some(text) = $crate::widgets::editor_menus::copy_layer_text(
                            &mut self.editor_state,
                            &id,
                            format,
                            self.now_ms,
                        ) {
                            self.deliver_layer_copy_text(format, text);
                        }
                    }
                    Effect::Eye(id) => self.dispatch_layer_context_action(
                        $crate::widgets::layer_context_menu::LayerContextAction::ToggleVisibility,
                        LayerContextTarget::Layer(id),
                    ),
                    Effect::Select(id) => self.editor_state.set_single_selection(id),
                }
                self.mark_dirty();
                true
            }

            fn navigation_file_anchor(&self, w: f32) -> $crate::Rect {
                self.editor_file_anchor(w)
            }

            fn navigation_file_choice(
                &mut self,
                choice: $crate::widgets::file_menu::FileMenuChoice,
            ) {
                self.activate_editor_file_choice(choice);
            }

            fn navigation_blur(&mut self) {
                self.editor_state.editor_ui.mixed_stroke_edge = None;
                self.editor_state.editor_ui.path_alignment_focus = None;
                self.editor_state.editor_ui.path_context_focus = None;
                self.blur_text_inputs_on_blank_press();
                self.set_space_pan(false);
            }

            fn clear_editor_menu_focus_on_press(&mut self, point: $crate::Point2D, w: f32, h: f32) {
                if self
                    .editor_state
                    .editor_ui
                    .editor_menus
                    .returned_focus
                    .is_some()
                    && !$crate::widgets::editor_menus::return_target_contains(
                        &self.editor_state,
                        &self.layer_panel(),
                        (w, h),
                        point,
                    )
                {
                    self.editor_state.editor_ui.editor_menus.returned_focus = None;
                }
            }
        }

        impl $host {
            pub fn editor_rail_menu_active(&self) -> bool {
                use $crate::widgets::editor_menus::{layer_open, shape_open};
                shape_open(&self.editor_state) || layer_open(&self.editor_state)
            }
            pub(super) fn apply_editor_menu_a11y(
                &mut self,
                target: u64,
                focus: bool,
            ) -> Option<bool> {
                use $crate::widgets::editor_navigation_host::NavigationHost;
                let panel = self.layer_panel();
                let (w, h, now) = self.navigation_metrics();
                let effect = $crate::widgets::editor_menus::accessibility_action(
                    &mut self.editor_state,
                    &panel,
                    (w, h),
                    target,
                    focus,
                    now,
                )?;
                Some(self.navigation_menu_effect(effect))
            }

            pub(super) fn dispatch_file_menu_press(&mut self, x: f32, y: f32, w: f32) {
                $crate::widgets::editor_navigation_host::NavigationHost::press_editor_file_menu(
                    self,
                    $crate::Point2D::new(x, y),
                    w,
                );
            }

            pub(super) fn file_menu_rect(&self, w: f32) -> Option<$crate::Rect> {
                let ui = &self.editor_state.editor_ui;
                ui.file_menu_open.then(|| {
                    $crate::widgets::file_menu::FileMenu::from_editor_ui(ui, 0).rect_in(
                        self.editor_file_anchor(w),
                        w,
                        self.last_viewport_h,
                    )
                })
            }

            pub(super) fn paint_run_settings(
                &self,
                backend: &mut dyn $crate::RenderBackend,
                w: f32,
                h: f32,
            ) {
                if $crate::widgets::ai_chat_run_settings::visible(&self.editor_state) {
                    if let Some(rect) = self.ai_chat_rect(w, h) {
                        $crate::widgets::ai_chat_run_settings::draw(
                            backend,
                            &self.editor_state,
                            rect,
                            (w, h),
                            self.now_ms,
                        );
                    }
                }
            }

            pub(super) fn run_settings_ime_anchor(&self, w: f32, h: f32) -> Option<$crate::Rect> {
                if !$crate::widgets::ai_chat_run_settings::search_active(&self.editor_state) {
                    return None;
                }
                $crate::widgets::ai_chat_run_settings::ime_rect(
                    &self.editor_state,
                    self.ai_chat_rect(w, h)?,
                    (w, h),
                    self.now_ms,
                )
            }

            pub fn set_modifier_direct_select(&mut self, held: bool) {
                self.editor_state.editor_ui.canvas_direct_select_held = held;
            }

            // Same inspector rect and image-popover dispatch on both hosts.
            // The cached caret/selection geometry remains host-owned.
            pub(super) fn dismiss_image_popovers_on_press(
                &mut self,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            ) -> bool {
                use $crate::widgets::{PropertyPanel, PropertyPanelAction as A};
                let panel_state = &self.editor_state.editor_ui.image_panel;
                if !panel_state.search_open && !panel_state.generate_open {
                    return false;
                }
                self.refresh_layout_scene();
                if let Some(panel) = PropertyPanel::for_selection(&self.editor_state) {
                    let rect = self.property_rect(w, h);
                    let point = $crate::Point2D::new(x, y);
                    if let Some(
                        action @ (A::RunImageSearch
                        | A::SelectImageSearchResult(_)
                        | A::RunImageGenerate
                        | A::ApplyGeneratedImage
                        | A::RetryImageGenerate
                        | A::OpenImageGenSettings
                        | A::ToggleImageSearchPopover
                        | A::ToggleImageGeneratePopover),
                    ) = panel.hit_test_action(rect, point)
                    {
                        self.apply_property_action(action);
                        return true;
                    }
                    if let Some((kind, offset)) = self.image_popover_input_at(&panel, rect, point) {
                        self.begin_image_input_selection_drag(kind, offset);
                        return true;
                    }
                    if panel.image_popovers_contain(rect, point) {
                        return true;
                    }
                }
                self.clear_image_input_selection_drag();
                self.editor_state.editor_ui.image_panel.close_popovers();
                self.mark_dirty();
                true
            }
        }
    };
}
