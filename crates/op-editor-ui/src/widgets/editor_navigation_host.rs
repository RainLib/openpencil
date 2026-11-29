//! Common routing for the two professional-editor hosts. The trait methods
//! at the end of the pipeline keep platform focus, clipboard, and history
//! ownership with the hosts.
use super::ai_chat_model_picker::composer as model_picker;
use super::ai_chat_pinned_composer as pinned_composer;
use super::ai_chat_run_settings as run_settings;
use super::ai_chat_workspace_header as pinned_chat;
use super::composer_context_menu as add_context;
use super::editor_navigation::{self as nav, Action, Outcome};
use super::file_menu::{self, FileMenu, FileMenuChoice, FileMenuKey, MenuHit};
use super::press_flow;
use super::property_panel::{alignment_input, move_alignment, path_inspector};
use super::{LayerPanelHit, TopBarHit};
use crate::{layout_scene::LayoutScene, Point2D, Rect};
use op_editor_core::{
    toolbar_state::EditorNavigationView as View, AlignAction, EditorState, Tool, ToolbarAction,
};

#[path = "editor_navigation_host_clipboard.rs"]
mod clipboard;
#[path = "editor_navigation_host_context.rs"]
mod context;
#[path = "editor_navigation_host_impl.rs"]
mod host_impl;

pub use clipboard::{copy_context_layer, copy_document_selection};

pub trait NavigationHost {
    fn navigation_state(&mut self) -> &mut EditorState;
    fn navigation_scene(&mut self) -> (&mut EditorState, &LayoutScene);
    fn navigation_cached_scene(&self) -> (&EditorState, &LayoutScene);
    fn navigation_metrics(&self) -> (f32, f32, u64);
    fn navigation_composer(&self, w: f32, h: f32) -> Option<Rect>;
    fn navigation_model_picker_bounds(&self, w: f32, h: f32) -> Option<Rect>;
    fn navigation_input_active(&self) -> bool;
    fn navigation_blur(&mut self);
    fn navigation_invalidate(&mut self);
    fn navigation_property_action(&mut self, action: super::PropertyPanelAction);
    fn navigation_chat_hit(&mut self, hit: super::AIChatHit) -> bool;
    fn navigation_tool(&mut self, tool: Tool);
    fn navigation_toolbar(&mut self, action: ToolbarAction);
    fn navigation_duplicate(&mut self);
    fn navigation_delete(&mut self);
    fn navigation_insert_component_ref(
        &mut self,
        origin: &op_editor_core::editor_ui_state::left_assets::ComponentOrigin,
        center: Point2D,
    );
    fn navigation_document_epoch(&self) -> u64;
    fn navigation_component_drop_covered(&self, point: Point2D, w: f32, h: f32) -> bool;
    fn navigation_play(&mut self) -> bool;
    fn navigation_menu_effect(&mut self, effect: super::editor_menus::Effect) -> bool;
    fn apply_editor_menu_a11y(&mut self, _: u64, _: bool) -> Option<bool> {
        None
    }
    fn navigation_scale_key(&mut self, _: &str, _: (bool, bool, bool)) -> Option<bool> {
        None
    }
    fn clear_editor_menu_focus_on_press(&mut self, point: Point2D, w: f32, h: f32);
    fn navigation_file_anchor(&self, w: f32) -> Rect;
    fn navigation_file_choice(&mut self, choice: FileMenuChoice);

    /// With automatic text, the Inspector needs the layout snapshot.
    fn apply_live_inspector_alignment(&mut self, action: &super::PropertyPanelAction) -> bool {
        use super::property_panel::shape::ShapeAction;
        let super::PropertyPanelAction::Shape(ShapeAction::Align(align)) = action else {
            return false;
        };
        if !move_alignment::uses_scene(self.navigation_state()) {
            return false;
        }
        alignment_input::activate(self, *align, true);
        true
    }

    /// Selection toolbar and context menu use the same resolved boxes when
    /// the professional editor's Inspector is collapsed.
    fn apply_editor_selection_alignment(&mut self, action: AlignAction) {
        alignment_input::activate(self, action, false);
    }

    fn press_mixed_stroke_edge(&mut self, point: Point2D, w: f32, h: f32) -> bool {
        super::property_panel::mixed_stroke_edges::press(self, point, w, h)
    }

    fn press_ascii_effect_badge(&mut self, point: Point2D, viewport: (f32, f32)) -> bool {
        let (state, scene) = self.navigation_cached_scene();
        if !super::ascii_effect_badge::hit(state, scene, point, viewport)
            || !super::ascii_effect_badge::reveal(self.navigation_state(), viewport)
        {
            return false;
        }
        self.navigation_invalidate();
        true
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
                ChromeControl::TopBar(button) => {
                    use op_editor_core::TopBarButton as B;
                    let hit = match button {
                        B::ToggleSidebar => TopBarHit::ToggleSidebar,
                        B::NewFile => TopBarHit::NewFile,
                        B::PresentBrowser => TopBarHit::PresentBrowser,
                        #[cfg(not(target_arch = "wasm32"))]
                        B::ActivateDocumentTab(id) => TopBarHit::ActivateDocumentTab(id),
                        #[cfg(not(target_arch = "wasm32"))]
                        B::CloseDocumentTab(id) => TopBarHit::CloseDocumentTab(id),
                        #[cfg(not(target_arch = "wasm32"))]
                        B::MoreDocumentTabs => {
                            let bar = super::TopBar::for_editor(state);
                            let top = super::editor_workspace::top_bar_rect(w);
                            let Some((_, action)) = bar
                                .document_tabs_layout(top)
                                .and_then(|layout| layout.overflow)
                            else {
                                return false;
                            };
                            TopBarHit::MoreDocumentTabs(action)
                        }
                        _ => return false,
                    };
                    super::press_flow::apply_shared_top_bar_hit(state, hit, now);
                }
                ChromeControl::Sidebar => super::host_canvas_geometry::toggle_editor_sidebar(state),
                ChromeControl::Inspector => state.toggle_inspector_disclosure(w),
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

    /// Route the physical zoom/timeline controls under the same composer
    /// overlap rule in both hosts. Covered controls remain in the AX tree.
    fn press_editor_status(
        &mut self,
        rect: Option<Rect>,
        point: Point2D,
        (w, h): (f32, f32),
    ) -> bool {
        use super::host_overlay_geometry::{status_bar_zoom, zoom_to_fit};
        use op_editor_core::StatusBarButton::*;
        let Some(button) =
            super::StatusBar::press_editor(self.navigation_state(), rect, point, (w, h))
        else {
            return false;
        };
        match button {
            ZoomMenu if nav::available(self.navigation_state()) => {
                self.toggle_editor_navigation(View::Zoom);
            }
            ZoomMenu => {
                let (state, scene) = self.navigation_scene();
                zoom_to_fit(state, scene, w, h);
            }
            ZoomOut | ZoomIn => status_bar_zoom(self.navigation_state(), button == ZoomIn, w, h),
            Timeline => self.navigation_state().toggle_motion_timeline(),
        }
        self.navigation_invalidate();
        true
    }

    fn press_editor_navigation(&mut self, point: Point2D, w: f32, h: f32) -> bool {
        if super::left_assets_panel::blur_pointer(self.navigation_state()) {
            self.navigation_invalidate();
        }
        let focus = &mut self.navigation_state().editor_ui.composer_model_focus;
        if *focus == Some(op_editor_core::editor_ui_state::pickers::ComposerModelFocus::Trigger) {
            *focus = None;
            self.navigation_invalidate();
        }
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
        let composer = self.navigation_composer(w, h);
        pinned_chat::dismiss_on_press(self, composer, point);
        if std::mem::take(
            &mut self
                .navigation_state()
                .editor_ui
                .pinned_composer_action_focused,
        ) {
            self.navigation_invalidate();
        }
        if let Some(composer) = composer {
            if add_context::press(self.navigation_state(), composer, point, now) {
                self.navigation_invalidate();
                return true;
            }
            if run_settings::opening_press(self.navigation_state(), composer, point) {
                self.commit_inputs_for_run_settings();
            }
            if run_settings::press(self.navigation_state(), composer, (w, h), point, now) {
                self.navigation_invalidate();
                return true;
            }
            if model_picker::press_child_or_dismiss(
                self.navigation_state(),
                composer,
                w,
                point,
                now,
            ) {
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

    fn composer_picker_child_contains(&self, point: Point2D, w: f32, h: f32) -> bool {
        model_picker::child_open(self.navigation_cached_scene().0)
            && self.navigation_composer(w, h).is_some_and(|composer| {
                model_picker::child_contains(self.navigation_cached_scene().0, composer, w, point)
            })
    }

    fn model_picker_overlay_contains(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let point = Point2D::new(x, y);
        self.navigation_model_picker_bounds(w, h)
            .is_some_and(|rect| rect.contains(point))
            || self.composer_picker_child_contains(point, w, h)
    }

    fn scroll_composer_model_picker(
        &mut self,
        point: Point2D,
        delta: f32,
        w: f32,
        h: f32,
    ) -> Option<bool> {
        if !model_picker::owns_keyboard(self.navigation_cached_scene().0) {
            return None;
        }
        let composer = self.navigation_composer(w, h)?;
        let changed = model_picker::scroll(self.navigation_state(), composer, w, point, delta)?;
        if changed {
            self.navigation_invalidate();
        }
        Some(changed)
    }

    fn editor_navigation_a11y_action(&mut self, id: u64, focus: bool) -> Option<bool> {
        if let Some(result) = super::property_panel::ascii_motion::access_action(self, id, focus) {
            return Some(result);
        }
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
        if add_context::open(self.navigation_state()) {
            return true;
        }
        let (_, _, now) = self.navigation_metrics();
        if !model_picker::text(self.navigation_state(), text, now)
            && !run_settings::text(self.navigation_state(), text, now)
            && !nav::text(self.navigation_state(), text, now)
            && !super::left_assets_panel::text(self.navigation_state(), text, now)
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
                height,
            )
            .is_some_and(|header| header.contains(point));
        }
        self.navigation_blur();
        self.navigation_state().toggle_inspector_disclosure(width);
        self.navigation_invalidate();
        true
    }

    fn hover_editor_navigation(&mut self, point: Point2D) -> Option<bool> {
        let (w, h, now) = self.navigation_metrics();
        if let Some(changed) = super::dashboard::hover(self.navigation_state(), point, w, h, now)
            .or_else(|| super::property_panel_inner_shadow::type_picker::hover(self, point))
        {
            return Some(changed);
        }
        if let Some(composer) = self.navigation_composer(w, h) {
            if let Some(changed) = add_context::hover(self.navigation_state(), composer, point) {
                if changed {
                    self.navigation_invalidate();
                }
                return Some(changed);
            }
            if let Some(changed) =
                run_settings::hover(self.navigation_state(), composer, (w, h), point, now)
            {
                if changed {
                    self.navigation_invalidate();
                }
                return Some(changed);
            }
            if model_picker::hover(self.navigation_state(), composer, w, point) {
                self.navigation_invalidate();
                return Some(true);
            }
        }
        if super::editor_panel_chrome::inspector_hover(self.navigation_state(), point, w, h) {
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
        if add_context::open(self.navigation_state()) {
            return Some(false);
        }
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
        if let Some(changed) = self.scroll_composer_model_picker(point, delta, w, h) {
            return Some(changed);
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
            && super::run_settings_layout::trigger(self.navigation_state(), rect).is_some()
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
        let input_active = self.navigation_input_active();
        let state = self.navigation_state();
        let composer_focused = state.chat.focused;
        // Unlike a blank press, opening this popover must not collapse the
        // pinned draft's selection or clear its active composition.
        if (composer_focused || !input_active) && pinned_composer::pinned(state) {
            return;
        }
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
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(handled) = super::left_assets_panel::locate_dialog::key(self, key, modifiers) {
            return Some(handled);
        }
        if key == "Escape"
            && !modifiers.0
            && self
                .navigation_state()
                .editor_ui
                .left_assets
                .cancel_component_placement()
        {
            return Some(true);
        }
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
            if let Some(handled) = add_context::key(self.navigation_state(), key, modifiers, now) {
                if handled {
                    self.navigation_invalidate();
                }
                return Some(handled);
            }
            if let Some(handled) = model_picker::key(
                self.navigation_state(),
                composer,
                w,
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
            if let Some(handled) = pinned_composer::input::key(self, composer, key, modifiers, now)
                .or_else(|| pinned_chat::key(self, composer, key, modifiers, now))
            {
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
        if let Some(result) = super::property_panel_inner_shadow::key(self, key, modifiers)
            .or_else(|| path_inspector::key(self, key, modifiers))
        {
            return Some(result);
        }
        if let Some(result) =
            super::left_assets_panel::host_key(self, key, value, modifiers, dom_text)
        {
            return Some(result);
        }
        if key == "Escape"
            && !modifiers.0
            && !self.navigation_input_active()
            && self.navigation_state().dismiss_ascii_effect_inspector()
        {
            self.navigation_invalidate();
            return Some(true);
        }
        if modifiers == (false, true, false) && key.eq_ignore_ascii_case("a") {
            if dom_text {
                return Some(false);
            }
            if self.navigation_input_active() {
                return None;
            }
            let state = self.navigation_state();
            let target = state.selection.anchor.clone();
            if nav::search_available(state)
                && !super::editor_menus::higher_surface(state, now)
                && state.editor_ui.layer_context_menu.is_none()
                && state.ui.path_anchor_menu.is_none()
                && super::layer_context_flow::can_add_flex(state, &target)
            {
                return Some(
                    self.navigation_menu_effect(super::editor_menus::Effect::Layer(
                        super::layer_context_menu::LayerContextAction::AddFlexLayout,
                        op_editor_core::editor_ui_state::LayerContextTarget::Layer(target),
                    )),
                );
            }
            // Shift+A is reserved for Add. It must not fall through to
            // the unshifted Frame tool on a selection we can't convert.
            return Some(true);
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
                Action::PresentBrowser => {
                    op_editor_core::browser_layer::request_presentation(self.navigation_state());
                }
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
                        Action::ZoomFit => nav::zoom_fit(state, scene, w, h),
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
