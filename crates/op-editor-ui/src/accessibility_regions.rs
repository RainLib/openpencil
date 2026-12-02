//! Editor-region enumeration for the accessibility tree — the half of
//! the a11y bridge both hosts used to spell out identically.
//!
//! [`accessibility`](crate::accessibility) is the generic assembler
//! (widget + rect → `accesskit::TreeUpdate`). This module is the
//! OpenPencil-specific layer above it: it pairs each always-present
//! editor region with the rect the paint pass places it at, in reading
//! order, and resolves the default focus target. The native
//! (`widget_host/a11y.rs`) and web (`widget_host/a11y_bridge.rs`) hosts
//! now only supply the geometry their own paint pass derived — the
//! canvas band, the floating chat rect, the status pill — and the widget
//! set / ordering / focus rules live here so the two trees cannot drift.
//!
//! Dashboard, Goodies and Run Settings expose their dialogs while active.

use op_editor_core::EditorState;

use crate::accessibility::{assemble_tree_update, PlacedWidget};
use crate::layout_scene::LayoutScene;
use crate::widgets::{
    AIChatPlaceholder, CanvasViewport, LayerPanel, PropertyPanel, StatusBar, Toolbar, TopBar,
    Widget, WidgetId, ROOT_WIDGET_ID,
};
use crate::workspace_accessibility::{self, ChromeButton};
use crate::{Point2D, Rect};

pub use crate::widgets::dashboard::{DASHBOARD_DIALOG_ID, DASHBOARD_TRIGGER_ID};
pub use crate::widgets::editor_menus::{
    is_rail_menu_root, LAYER_MENU_ID, MOVE_TOOLS_TRIGGER_ID, PRIMITIVES_MENU_ID,
};
pub use crate::widgets::editor_navigation::{
    is_zoom_menu_id, EDITOR_NAV_INPUT_ID, EDITOR_NAV_PANEL_ID, ZOOM_MENU_ID, ZOOM_TRIGGER_ID,
};
pub use crate::widgets::file_menu::{is_file_menu_id, FILE_MENU_ID, FILE_MENU_TRIGGER_ID};
pub use crate::widgets::primary_gradient::is_picker_control as is_gradient_picker_control;

/// Navigator IDs shared by the host and the platform accessibility mirror.
pub mod slides_a11y_ids {
    pub use crate::widgets::slides_panel_accessibility::{is_control, is_row, EXPORT, TREE};
}
pub mod left_assets_a11y_ids {
    pub use crate::widgets::left_assets_panel::{IMPORT_ID, LIST_ID, SEARCH_ID};
    pub fn owns_focus(id: u64) -> bool {
        crate::widgets::left_assets_panel::is_asset_control(id)
            || matches!(
                id,
                crate::workspace_accessibility::COMPONENTS_TAB_ID
                    | crate::workspace_accessibility::LIBRARIES_TAB_ID
            )
    }
}
pub mod scale_a11y_ids {
    pub use crate::widgets::property_panel::scale_accessibility::{owns_focus, text_focus};
}

/// Stable widget ids of the always-present regions, mirrored from each
/// widget's constructor (`WidgetId::new(..)`). Used for focus targeting
/// and action routing without constructing the widget twice.
pub const AI_CHAT_WIDGET_ID: u64 = 7000;
/// Property-panel region id.
pub const PROPERTY_PANEL_WIDGET_ID: u64 = 2000;
pub use crate::widgets::property_panel::alignment_input::owns_focus as is_inspector_alignment_focus;
pub use crate::widgets::property_panel::ascii_motion::{
    owns_focus as is_ascii_motion_focus, text_focus as is_ascii_motion_text_focus,
};
pub use crate::widgets::property_panel::mixed_stroke_edges::accessibility::owns_focus as is_mixed_stroke_edge_focus;
pub use crate::widgets::property_panel::path_appearance::input::{
    owns_focus as is_path_appearance_focus, text_focus as is_path_appearance_text_focus,
};
pub use crate::widgets::property_panel::path_context::input::{
    owns_focus as is_path_context_focus, text_focus as is_path_context_text_focus,
};
pub use crate::widgets::property_panel::path_stroke::accessibility::{
    owns_focus as is_path_stroke_focus, text_focus as is_path_stroke_text_focus,
};
pub use crate::widgets::property_panel_inner_shadow::accessibility::owns_focus as is_effect_inspector_focus;
/// Canvas region id.
pub const CANVAS_WIDGET_ID: u64 = 4000;

/// Toolbar region id.
pub const TOOLBAR_WIDGET_ID: u64 = 3000;
/// Asset-center entry and dialog IDs shared by native and DOM focus adapters.
pub const GOODIES_TRIGGER_ID: u64 = 42_100;
pub const GOODIES_DIALOG_ID: u64 = 42_101;
pub use crate::widgets::ai_chat_model_picker::composer as composer_model_a11y;
pub use crate::widgets::ai_chat_pinned_composer::input::{
    pinned_composer_footer_focus, ACTION_ID as PINNED_COMPOSER_ACTION_ID,
};
pub use crate::widgets::ai_chat_run_settings::accessibility::{
    ROOT_ID as RUN_SETTINGS_DIALOG_ID, SEARCH_ID as RUN_SETTINGS_SEARCH_ID,
    TRIGGER_ID as RUN_SETTINGS_TRIGGER_ID,
};
pub use crate::widgets::ai_chat_team_navigation::{
    is_control as is_team_roster_control, is_stop as is_team_roster_stop,
};
pub use crate::widgets::ai_chat_workspace_header::{
    is_control as is_pinned_chat_header_control, EXPAND_ID as PINNED_CHAT_EXPAND_ID,
    SESSIONS_ID as PINNED_CHAT_SESSIONS_ID,
};
pub use crate::widgets::composer_context_menu as composer_context_a11y;

pub fn is_chat_mention_suggestion(id: u64) -> bool {
    crate::widgets::ai_chat_mention_picker::is_suggestion(id)
}

/// Add the same model picker, suggestions and footer actions to every host of the composer.
pub fn extend_chat_composer(
    tree: &mut accesskit::TreeUpdate,
    panel: &AIChatPlaceholder<'_>,
    state: &EditorState,
    rect: Rect,
    viewport: (f32, f32),
    now_ms: u64,
) {
    crate::widgets::ai_chat_team_navigation::extend(tree, panel, state, rect);
    crate::widgets::ai_chat_run_settings::accessibility::extend(
        tree, state, rect, viewport, now_ms,
    );
    composer_model_a11y::extend(tree, panel, state, rect, viewport.0);
    composer_context_a11y::extend(tree, panel, rect);
    crate::widgets::ai_chat_mention_picker::extend(tree, panel, rect, viewport.1);
    crate::widgets::ai_chat_pinned_composer::input::extend(tree, panel, rect);
    panel.append_inline_layers_to_access_tree(tree, rect);
}

/// Host-resolved placement of the floating / band regions.
///
/// The fixed rails (top bar, layer panel, property panel) are derived
/// here from `EditorState` — both hosts computed them from the same two
/// fields — while the canvas band and the two floating panels come from
/// the host helpers paint uses, so the a11y tree and the painted frame
/// never drift.
#[derive(Debug, Clone, Copy)]
pub struct RegionPlacement {
    /// Logical viewport width.
    pub viewport_width: f32,
    /// Logical viewport height.
    pub viewport_height: f32,
    /// Floating chat panel rect, `None` when it does not fit.
    pub ai_chat_rect: Option<Rect>,
    /// Transcript cache owner shared with the host's paint and hit testing.
    pub chat_owner: u64,
    /// Floating status pill rect, `None` when the canvas is too narrow.
    pub status_bar_rect: Option<Rect>,
    /// Visible navigator rail (including the native touch sheet content rect).
    pub slides_rail: Option<Rect>,
    /// Exact painted anchor, including host window controls.
    pub dashboard_trigger: Rect,
    /// Exact painted TopBar file control.
    pub file_menu_trigger: Rect,
}

/// Assemble the accessibility tree for the current editor frame.
///
/// Hosts call this on the same cadence they paint (initial publish +
/// every dirty frame); the assembler suppresses no-op events on the
/// adapter side. `layer_panel` is passed in because each host owns its
/// own row-ownership seed for the panel widget.
pub fn editor_tree_update_with_prototype_link(
    state: &EditorState,
    scene: &LayoutScene,
    layer_panel: &LayerPanel,
    now_ms: u64,
    placement: RegionPlacement,
    link: Option<&crate::widgets::prototype_link::Layout>,
) -> accesskit::TreeUpdate {
    let mut tree = editor_tree_update(state, scene, layer_panel, now_ms, placement);
    if let Some(link) = link {
        crate::widgets::prototype_link::extend(&mut tree, state, link);
    }
    tree
}

pub fn editor_tree_update(
    state: &EditorState,
    scene: &LayoutScene,
    layer_panel: &LayerPanel,
    now_ms: u64,
    placement: RegionPlacement,
) -> accesskit::TreeUpdate {
    let RegionPlacement {
        viewport_width,
        viewport_height,
        ai_chat_rect,
        chat_owner,
        status_bar_rect,
        slides_rail,
        dashboard_trigger,
        file_menu_trigger,
    } = placement;

    let window_bounds = Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(viewport_width, viewport_height),
    };
    let ui = &state.editor_ui;
    use crate::widgets::{editor_workspace, host_canvas_geometry as geometry, slides_panel_flow};

    // The Goodies trigger below uses the same command geometry as paint.
    let top_bar = TopBar::for_editor(state);
    let top_bar_rect = editor_workspace::top_bar_rect(viewport_width);

    // 2. LayerPanel — left rail, only when the sidebar is open.
    let rail = geometry::layer_panel_rect_at(state, viewport_width, viewport_height);
    let layer_panel_rect = slides_panel_flow::layers_content_rect(state, rail);

    // 3. CanvasViewport — middle band (sidebar / right-rail aware).
    let canvas = CanvasViewport::from_editor(state, scene);
    let canvas_rect = geometry::usable_canvas_rect(state, viewport_width, viewport_height);
    let Point2D {
        x: canvas_width,
        y: canvas_height,
    } = canvas_rect.size;

    // 4. PropertyPanel — right rail, only with a selection.
    let property_panel = PropertyPanel::for_selection_at_with_scene(state, scene, now_ms);
    let property_rect = crate::widgets::host_canvas_geometry::property_panel_rect(
        state,
        viewport_width,
        viewport_height,
    );

    // 5. Toolbar — floating vertical column over the canvas.
    let toolbar = Toolbar::for_editor(state);
    let toolbar_rect = geometry::toolbar_rect_for(state, viewport_width, viewport_height);
    let toolbar_visible = geometry::toolbar_fits(canvas_width) && !ui.preview.mode;
    let chrome = ChromeButton::controls(state, viewport_width, viewport_height, rail, toolbar_rect);

    // 6. AIChatPlaceholder — floating chat panel.
    let chat = AIChatPlaceholder::from_editor_at(state, now_ms).owned_by(chat_owner);

    // 7. StatusBar — floating bottom-right zoom pill.
    let status = StatusBar::for_editor(state);

    // Assemble the ordered, present set. Order = reading order.
    let mut placed: Vec<PlacedWidget<'_>> = Vec::with_capacity(8);
    placed.push(PlacedWidget::new(&top_bar, top_bar_rect));
    for button in &chrome {
        placed.push(PlacedWidget::new(button, button.rect));
    }
    if ui.sidebar_open
        && !ui.preview.mode
        && (!editor_workspace::active(state) || rail.size.x > 0.0)
        && slides_panel_flow::layers_tab_active(state)
    {
        placed.push(PlacedWidget::new(layer_panel, layer_panel_rect));
    }
    if canvas_width > 0.0 && canvas_height > 0.0 {
        placed.push(PlacedWidget::new(&canvas, canvas_rect));
    }
    if let Some(panel) = property_panel.as_ref() {
        placed.push(PlacedWidget::new(panel, property_rect));
    }
    if toolbar_visible {
        placed.push(PlacedWidget::new(&toolbar, toolbar_rect));
    }
    if let Some(rect) = ai_chat_rect {
        placed.push(PlacedWidget::new(&chat, rect));
    }
    if let Some(rect) = status_bar_rect {
        placed.push(PlacedWidget::new(&status, rect));
    }

    let focus = if state.chat.focused && ai_chat_rect.is_none() {
        WidgetId::new(CANVAS_WIDGET_ID)
    } else {
        focus_target(state, canvas_width, canvas_height, property_panel.is_some())
    };
    let focus = if !state.chat.focused && state.ui.property_focus.is_none() {
        chrome
            .iter()
            .find(|b| ui.editor_chrome_motion.keyboard_focus == Some(b.control))
            .map_or(focus, Widget::id)
    } else {
        focus
    };
    let mut tree = assemble_tree_update(window_bounds, &placed, focus);
    #[cfg(not(target_arch = "wasm32"))]
    workspace_accessibility::group_document_tabs(&mut tree, &chrome, ui);
    crate::widgets::left_assets_panel::extend(&mut tree, state, rail, now_ms);
    crate::widgets::comment_sidebar::extend(&mut tree, state, (viewport_width, viewport_height));
    if let Some(rail) = slides_rail {
        crate::widgets::slides_panel_accessibility::extend(
            &mut tree,
            state,
            scene,
            rail,
            (viewport_width, viewport_height),
            now_ms,
        );
    }
    let ascii_motion = property_panel.as_ref().filter(|panel| {
        panel
            .ascii_motion_layout(panel.logical_rect(property_rect))
            .is_some()
    });
    if let Some(panel) = ascii_motion {
        crate::widgets::property_panel::ascii_motion::extend(&mut tree, panel, property_rect);
    } else if let Some(panel) = property_panel.as_ref() {
        if state.inspector_presentation_at(viewport_width)
            == op_editor_core::editor_ui_state::inspector_presentation::InspectorPresentation::Full
        {
            crate::widgets::browser_layer_ui::extend_inspector(&mut tree, panel, property_rect);
        }
        crate::widgets::property_panel::scale_accessibility::extend(
            &mut tree,
            state,
            panel,
            property_rect,
        );
        crate::widgets::property_panel::alignment_input::extend(
            &mut tree,
            state,
            panel,
            property_rect,
        );
        crate::widgets::property_panel::path_context::input::extend(
            &mut tree,
            state,
            panel,
            property_rect,
        );
        crate::widgets::property_panel::path_appearance::input::extend(
            &mut tree,
            state,
            panel,
            property_rect,
        );
        crate::widgets::property_panel::mixed_stroke_edges::accessibility::extend(
            &mut tree,
            state,
            panel,
            property_rect,
        );
        crate::widgets::property_panel::path_stroke::accessibility::extend(
            &mut tree,
            state,
            panel,
            property_rect,
        );
        crate::widgets::primary_gradient::accessibility::extend(
            &mut tree,
            state,
            panel,
            property_rect,
            viewport_width,
            viewport_height,
        );
        crate::widgets::property_panel_inner_shadow::accessibility::extend(
            &mut tree,
            state,
            panel,
            property_rect,
            (viewport_width, viewport_height),
        );
    }
    if !ui.preview.mode {
        crate::widgets::canvas_note_controls::extend(
            &mut tree,
            state,
            scene,
            (viewport_width, viewport_height),
        );
        crate::widgets::canvas_variant_controls::extend(
            &mut tree,
            state,
            scene,
            (viewport_width, viewport_height),
        );
        crate::widgets::ascii_effect_badge::extend(
            &mut tree,
            state,
            scene,
            (viewport_width, viewport_height),
        );
        crate::widgets::scene_template_panel::goodies_accessibility::extend(
            &mut tree,
            state,
            top_bar.asset_center_button_rect(top_bar_rect),
            viewport_width,
            viewport_height,
        );
    }
    crate::widgets::dashboard::extend_accessibility(
        &mut tree,
        state,
        dashboard_trigger,
        viewport_width,
        viewport_height,
        now_ms,
    );
    // Dashboard and Goodies replace the editor tree with a modal-only tree.
    // Do not append canvas or Layers descendants after removing their parents.
    if tree
        .nodes
        .iter()
        .any(|(id, _)| matches!(id.0, DASHBOARD_DIALOG_ID | GOODIES_DIALOG_ID))
    {
        return tree;
    }
    if !ui.preview.mode {
        if !crate::widgets::editor_navigation::owns_text(state) {
            if let Some(rect) = ai_chat_rect {
                extend_chat_composer(
                    &mut tree,
                    &chat,
                    state,
                    rect,
                    (viewport_width, viewport_height),
                    now_ms,
                );
                crate::widgets::ai_chat_workspace_header::extend(&mut tree, &chat, state, rect);
            }
        }
        crate::widgets::editor_navigation::extend_accessibility(
            &mut tree,
            state,
            viewport_width,
            viewport_height,
            now_ms,
            toolbar_rect,
        );
        if let Some(status) = status_bar_rect {
            crate::widgets::editor_navigation::extend_zoom_menu(
                &mut tree,
                state,
                viewport_width,
                viewport_height,
                now_ms,
                status,
            );
        }
        if !tree
            .nodes
            .iter()
            .any(|(id, _)| id.0 == RUN_SETTINGS_DIALOG_ID)
        {
            crate::widgets::file_menu::extend_accessibility(
                &mut tree,
                state,
                file_menu_trigger,
                (viewport_width, viewport_height),
            );
        }
    }
    crate::widgets::editor_menus::extend_accessibility(
        &mut tree,
        state,
        layer_panel,
        toolbar_visible.then_some(toolbar_rect),
        (viewport_width, viewport_height),
        now_ms,
    );
    crate::widgets::layer_copy_feedback::extend_accessibility(
        &mut tree,
        state,
        (viewport_width, viewport_height),
        now_ms,
    );
    if crate::widgets::editor_navigation::search_available(state) {
        crate::widgets::browser_layer_ui::extend_prompt(
            &mut tree,
            state,
            viewport_width,
            viewport_height,
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    crate::widgets::account_menu::accessibility::extend(&mut tree, state, viewport_width);
    tree
}

/// Pick a sensible default focus target for the a11y tree.
///
/// Order: focused chat input → property panel (when an editable
/// selection is up) → canvas (the editor's primary work surface) → root.
/// The chosen id must be a region actually present this frame, which the
/// assembler re-checks before emitting.
pub fn focus_target(
    state: &EditorState,
    canvas_width: f32,
    canvas_height: f32,
    property_panel_present: bool,
) -> WidgetId {
    if state.chat.focused {
        return WidgetId::new(AI_CHAT_WIDGET_ID);
    }
    if property_panel_present && state.ui.property_focus.is_some() {
        return WidgetId::new(PROPERTY_PANEL_WIDGET_ID);
    }
    if canvas_width > 0.0 && canvas_height > 0.0 {
        return WidgetId::new(CANVAS_WIDGET_ID);
    }
    ROOT_WIDGET_ID
}

/// Route an accessibility action targeting a known editor region back
/// into editor state. Returns `true` when state changed (so the host
/// repaints + re-publishes the tree).
///
/// `target` is the raw `accesskit::NodeId.0` (== `WidgetId.0`), and
/// `is_focus` distinguishes a focus request from a click / default
/// activation. v1 handles focusing the chat input (and activating it)
/// plus blurring the chat when focus moves to the canvas / a panel.
pub fn apply_region_action(
    host: &mut (impl crate::widgets::editor_navigation_host::NavigationHost + ?Sized),
    target: u64,
    is_focus: bool,
) -> bool {
    if let Some(acted) = crate::widgets::editor_canvas_conversation::action(host, target, is_focus)
    {
        return acted;
    }
    if target == crate::widgets::canvas_note_controls::ID && !is_focus {
        return crate::widgets::canvas_note_controls::action(host);
    }
    if target == crate::widgets::canvas_variant_controls::ID && !is_focus {
        return crate::widgets::canvas_variant_controls::action(host);
    }
    if target == crate::widgets::ascii_effect_badge::ID && !is_focus {
        return crate::widgets::ascii_effect_badge::action(host);
    }
    let (w, h, now_ms) = host.navigation_metrics();
    if let Some(changed) =
        crate::widgets::comment_sidebar::access_action(host, target, is_focus, (w, h))
    {
        return changed;
    }
    let state = host.navigation_state();
    if let Some(changed) =
        crate::widgets::dashboard::accessibility_action(state, target, is_focus, now_ms)
    {
        return changed;
    }
    if let Some(changed) = crate::widgets::scene_template_panel::goodies_accessibility::action(
        state,
        target,
        is_focus,
        (w, h),
        now_ms,
    ) {
        return changed;
    }
    let changed_focus = is_focus
        && state
            .editor_ui
            .editor_chrome_motion
            .keyboard_focus
            .take()
            .is_some();
    match target {
        // AIChat panel — focus or click/default both focus + ready the
        // chat input (mirrors `click.rs` `AIChatHit::FocusInput`).
        AI_CHAT_WIDGET_ID => {
            focus_chat_input(state, now_ms);
            true
        }
        // Canvas / Toolbar / Property panel — moving a11y focus off the
        // chat blurs the chat input so caret + send routing follow the
        // screen reader's focus. Only meaningful when the chat holds it.
        CANVAS_WIDGET_ID | TOOLBAR_WIDGET_ID | PROPERTY_PANEL_WIDGET_ID if is_focus => {
            if state.chat.focused {
                state.chat.focused = false;
                true
            } else {
                changed_focus
            }
        }
        _ => changed_focus,
    }
}

pub fn chrome_control_present(state: &EditorState, target: u64, w: f32, h: f32) -> bool {
    workspace_accessibility::control_for_id(target)
        .is_some_and(|control| workspace_accessibility::present(control, state, w, h))
}

/// Native and browser adapters route the same painted controls in the same order.
pub fn editor_control_action<H: crate::widgets::slides_panel_accessibility::Host>(
    host: &mut H,
    chat_owner: u64,
    id: u64,
    focus: bool,
) -> Option<bool> {
    use crate::widgets::property_panel_inner_shadow as effects;
    use crate::widgets::{
        ai_chat_team_navigation as team, ai_chat_workspace_header as header,
        slides_panel_accessibility as slides,
    };
    if effects::blend_picker::owns_accessibility(host)
        || effects::shader_color::accessibility::owns(host)
    {
        return Some(effects::accessibility::host_action(host, id, focus).unwrap_or(false));
    }
    crate::widgets::ai_chat_pinned_composer::input::host_action(host, id, focus)
        .or_else(|| header::host_action(host, id, focus))
        .or_else(|| composer_context_a11y::host_action(host, id, focus))
        .or_else(|| crate::widgets::ai_chat_mention_picker::host_action(host, id, focus))
        .or_else(|| composer_model_a11y::host_action(host, id, focus))
        .or_else(|| team::host_action(host, chat_owner, id, focus))
        .or_else(|| host.apply_run_settings_a11y(id, focus))
        .or_else(|| crate::widgets::primary_gradient::accessibility::host_action(host, id, focus))
        .or_else(|| {
            crate::widgets::property_panel_inner_shadow::accessibility::host_action(host, id, focus)
        })
        .or_else(|| host.editor_file_menu_a11y_action(id, focus))
        .or_else(|| host.editor_navigation_a11y_action(id, focus))
        .or_else(|| host.apply_editor_menu_a11y(id, focus))
        .or_else(|| slides::host_access_action(host, id, focus))
        .or_else(|| crate::widgets::left_assets_panel::host_action(host, id, focus))
        .or_else(|| {
            workspace_accessibility::control_for_id(id)
                .map(|_| host.workspace_control_action(id, focus))
        })
}

/// Focus the chat input from the hidden a11y mirror — mirrors
/// `widget_host/click.rs` `AIChatHit::FocusInput` (focus + clear stale
/// selections). The caret-blink anchor rides along through
/// `focus_input_at_end`, so the painted caret restarts its phase like a
/// real click; callers push `now_ms` first.
pub fn focus_chat_input(state: &mut EditorState, now_ms: u64) {
    state.chat.focus_input_at_end(now_ms);
    state.chat.transcript_selection = None;
}

/// Activate a tool from the hidden a11y toolbar — mirrors the painted
/// toolbar's `ToolbarHit::Tool` arm (tool write + shape-picker close).
pub fn set_tool(state: &mut EditorState, tool: op_editor_core::Tool) {
    if !state.editor_ui.collab.allows_canvas_tool(tool) {
        return;
    }
    op_editor_core::host_keyboard_transitions::set_active_tool(state, tool);
    state.editor_ui.shape_picker.open = false;
    state.editor_ui.shape_picker.hover = None;
    state.editor_ui.shape_picker.pressed = None;
}
