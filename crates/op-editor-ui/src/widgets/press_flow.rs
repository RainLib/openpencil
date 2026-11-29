//! Press-dispatch flow shared by the native and web widget hosts.
//!
//! The two `widget_host/press.rs` twins used to carry these blocks as
//! copy-pasted inline code. They now map their hit-test result through
//! the functions here and run only the platform tail each step asks for
//! (`mark_dirty`, `blur_text_inputs_on_blank_press`, viewport fits,
//! toolbar actions, …). Everything below is pure `EditorState` mutation
//! plus widget-layer types, so it stays wasm32-clean.

use op_editor_core::host_press_transitions as core_press;
use op_editor_core::svg_import::SvgLinearPlacement;
use op_editor_core::ui_draft::LayerContextTarget;
use op_editor_core::{editor_ui_state::EditorUiState, EditorState, ExportQuickRow, Locale, Tool};

use crate::widgets::export_quick_menu::{ExportQuickMenu, ExportQuickMenuHit};
use crate::widgets::layer_context_menu::{LayerContextAction, LayerContextMenu};
use crate::widgets::property_panel_fill;
use crate::widgets::{
    LayerPanel, LayerPanelHit, LocalePicker, PropertyPanel, PropertyPanelAction, ShapeChoice,
    ShapePicker, TopBarHit,
};
use crate::{Point2D, Rect};

pub use super::layer_context_flow::{
    apply_layer_context_action, apply_layer_context_action_with_allocator, LayerContextStep,
};
pub use super::prompt_center_press_flow::press_prompt_center;
pub use super::scene_template_press_flow::{
    fail_style_import_unreadable, hover_scene_template_center, import_style_guide_text,
    press_scene_template_center, press_scene_template_center_in_viewport,
    scroll_scene_template_center,
};

/// Screen rect of the right-hand property rail. Both hosts derive it
/// from the same two inputs, so the walk lives here instead of being
/// re-spelled at every popover hit-test site.
pub fn property_panel_rect(state: &EditorState, viewport_width: f32, viewport_height: f32) -> Rect {
    super::host_canvas_geometry::property_panel_rect(state, viewport_width, viewport_height)
}

// ─── Property-panel popovers ───────────────────────────────────────────

/// Outcome of a press routed to an open property-panel popover. Every
/// variant consumes the press.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyOverlayPress {
    /// A row was picked — the host dispatches this property action.
    Action(PropertyPanelAction),
    /// Popup chrome (not a row) — swallow and keep the popup open.
    Swallow,
    /// Outside press — the popup closed itself; the host marks dirty.
    Dismissed,
}

/// Fill-type dropdown press (host block `0c0`). Caller must have
/// checked `editor_ui.fill_type_picker.open`.
pub fn press_fill_type_picker(
    state: &mut EditorState,
    viewport_width: f32,
    viewport_height: f32,
    point: Point2D,
) -> PropertyOverlayPress {
    let property_rect = property_panel_rect(state, viewport_width, viewport_height);
    press_fill_type_picker_in_rect(state, property_rect, point)
}

pub fn press_fill_type_picker_in_rect(
    state: &mut EditorState,
    property_rect: Rect,
    point: Point2D,
) -> PropertyOverlayPress {
    if let Some(panel) = PropertyPanel::for_selection(state) {
        match panel.fill_type_picker_hit(property_rect, point) {
            property_panel_fill::SelectHit::Row(idx) => {
                if let Some(action) = super::property_panel_fill_picker::action_for_row(
                    state.editor_ui.fill_type_picker_index,
                    idx,
                    state.editor_ui.fill_type_picker_shader_sources,
                ) {
                    return PropertyOverlayPress::Action(action);
                }
            }
            property_panel_fill::SelectHit::Inside => return PropertyOverlayPress::Swallow,
            property_panel_fill::SelectHit::Outside => {}
        }
    }
    state.editor_ui.close_fill_type_picker();
    PropertyOverlayPress::Dismissed
}

/// Layer / mask / fill-blend compositing picker press (host block
/// `0c0a`). The popup is painted over the inspector body, so it owns
/// both its rows and its padded chrome; the first outside press
/// dismisses and is swallowed.
pub fn press_compositing_picker(
    state: &mut EditorState,
    viewport_width: f32,
    viewport_height: f32,
    point: Point2D,
) -> PropertyOverlayPress {
    let property_rect = property_panel_rect(state, viewport_width, viewport_height);
    press_compositing_picker_in_rect(state, property_rect, point)
}

pub fn press_compositing_picker_in_rect(
    state: &mut EditorState,
    property_rect: Rect,
    point: Point2D,
) -> PropertyOverlayPress {
    if let Some(panel) = PropertyPanel::for_selection(state) {
        if let Some(action) = panel.compositing_picker_action_at(property_rect, point) {
            return PropertyOverlayPress::Action(action);
        }
        if panel.compositing_picker_contains(property_rect, point) {
            return PropertyOverlayPress::Swallow;
        }
    }
    state.editor_ui.close_compositing_picker();
    PropertyOverlayPress::Dismissed
}

/// Effects "+" add-menu press (host block `0c1`).
pub fn press_effect_add_menu(
    state: &mut EditorState,
    viewport_width: f32,
    viewport_height: f32,
    point: Point2D,
) -> PropertyOverlayPress {
    let property_rect = property_panel_rect(state, viewport_width, viewport_height);
    press_effect_add_menu_in_rect(state, property_rect, point)
}

pub fn press_effect_add_menu_in_rect(
    state: &mut EditorState,
    property_rect: Rect,
    point: Point2D,
) -> PropertyOverlayPress {
    if let Some(panel) = PropertyPanel::for_selection(state) {
        match panel.effect_add_menu_hit(property_rect, point) {
            crate::widgets::EffectAddMenuHit::Row(action) => {
                return PropertyOverlayPress::Action(action)
            }
            crate::widgets::EffectAddMenuHit::Inside => return PropertyOverlayPress::Swallow,
            crate::widgets::EffectAddMenuHit::Outside => {}
        }
    }
    state.editor_ui.close_effect_add_picker();
    PropertyOverlayPress::Dismissed
}

/// Fill / stroke colour-variable picker press (host block `0c0a0`).
pub fn press_color_variable_picker(
    state: &mut EditorState,
    viewport_width: f32,
    viewport_height: f32,
    point: Point2D,
) -> PropertyOverlayPress {
    let property_rect = property_panel_rect(state, viewport_width, viewport_height);
    press_color_variable_picker_in_rect(state, property_rect, point)
}

pub fn press_color_variable_picker_in_rect(
    state: &mut EditorState,
    property_rect: Rect,
    point: Point2D,
) -> PropertyOverlayPress {
    if let Some(panel) = PropertyPanel::for_selection(state) {
        // The popup's own rows first: they are painted over the rail and
        // carry the list scroll, which the panel's ordinary control walk
        // knows nothing about. Without this the row press fell through to
        // the `contains` swallow below and the click was eaten.
        if let Some(action) = panel.color_variable_picker_action_at(property_rect, point) {
            return PropertyOverlayPress::Action(action);
        }
        // The `{}` trigger itself sits outside the popup and toggles it.
        if let Some(action) = panel.hit_test_action(property_rect, point) {
            if matches!(
                action,
                PropertyPanelAction::ToggleColorVariablePicker(_)
                    | PropertyPanelAction::BindColorVariable { .. }
                    | PropertyPanelAction::UnbindColorVariable(_)
            ) {
                return PropertyOverlayPress::Action(action);
            }
        }
        // Popup chrome (padding / scrollbar gutter) swallows the press —
        // only a press OUTSIDE the popup dismisses it.
        if panel.color_variable_picker_contains(property_rect, point) {
            return PropertyOverlayPress::Swallow;
        }
    }
    state.editor_ui.close_color_variable_picker();
    PropertyOverlayPress::Dismissed
}

// ─── Locale picker ─────────────────────────────────────────────────────

/// Outcome of a press routed to the open TopBar locale dropdown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LocalePickerPress {
    /// A row was picked: a ready locale is applied, or its catalog is queued
    /// while the old locale stays painted; the popup is closed either way.
    Selected,
    /// Popup chrome — swallow, keep it open.
    Swallow,
    /// Outside press — the host blurs its text inputs (a blank press),
    /// then closes the picker.
    Outside,
}

/// Locale-dropdown press (host block `0a`).
pub fn press_locale_picker(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> LocalePickerPress {
    let picker = LocalePicker::for_editor_ui(&state.editor_ui);
    match picker.hit_popup(panel_rect, point) {
        crate::widgets::locale_picker::SelectHit::Row(idx) => {
            if let Some(locale) = LocalePicker::locale_at(idx) {
                if select_locale(&mut state.editor_ui, locale, op_i18n::catalog_ready(locale)) {
                    op_editor_core::web_assets::request(&op_i18n::catalog_route(locale));
                }
            }
            core_press::close_locale_picker(&mut state.editor_ui);
            LocalePickerPress::Selected
        }
        crate::widgets::locale_picker::SelectHit::Inside => LocalePickerPress::Swallow,
        crate::widgets::locale_picker::SelectHit::Outside => LocalePickerPress::Outside,
    }
}

fn select_locale(ui: &mut EditorUiState, locale: Locale, catalog_ready: bool) -> bool {
    ui.set_locale_when_catalog_ready(locale, catalog_ready)
}

// ─── Export quick menu ─────────────────────────────────────────────────

/// Outcome of a press routed to the open TopBar export dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportQuickMenuPress {
    /// A row was picked: its file action is queued and the menu closed.
    Applied,
    /// Menu chrome — swallow, keep it open.
    Swallow,
    /// Outside press — the host blurs its text inputs (a blank press),
    /// then closes the menu.
    Outside,
}

/// Export-dropdown press. Caller must have checked
/// `editor_ui.export_quick_menu_open` and resolved `panel_rect`.
pub fn press_export_quick_menu(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> ExportQuickMenuPress {
    let menu = ExportQuickMenu::for_editor_ui(&state.editor_ui);
    match menu.hit(panel_rect, point) {
        ExportQuickMenuHit::Row(row) => {
            apply_export_quick_row(state, row);
            ExportQuickMenuPress::Applied
        }
        ExportQuickMenuHit::Inside => ExportQuickMenuPress::Swallow,
        ExportQuickMenuHit::Outside => ExportQuickMenuPress::Outside,
    }
}

/// Queue the file action behind an export-menu row and close the menu.
///
/// Every row reuses the File menu's own action, so nothing new happens
/// downstream: the same host handler runs whichever entry point raised it.
/// PDF is the one row that skips a dialog — it sets the format the export
/// dialog would have set and commits straight to the save picker, because
/// picking PDF *is* the choice the dialog would have asked for.
///
/// No collaboration gate here: every export maps to
/// `CollabGateAction::LocalUi`, which the policy admits unconditionally.
pub fn apply_export_quick_row(state: &mut EditorState, row: ExportQuickRow) {
    use op_editor_core::editor_ui_state::{ExportFormat, FileAction};
    let action = match row {
        ExportQuickRow::Pptx => FileAction::ExportPptx,
        ExportQuickRow::Pdf => {
            state.editor_ui.export_format = ExportFormat::Pdf;
            FileAction::ExportImageConfirm
        }
        ExportQuickRow::SlideshowHtml => FileAction::ExportSlideshowHtml,
        ExportQuickRow::Image => FileAction::ExportImage,
        ExportQuickRow::AllFrames => FileAction::ExportAllFrames,
    };
    state.editor_ui.pending_file_action = Some(action);
    core_press::close_export_quick_menu(&mut state.editor_ui);
}

// ─── Shape picker ──────────────────────────────────────────────────────

/// Outcome of a press routed to the open toolbar shape dropdown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShapePickerPress {
    /// A tool row was picked — the host applies the tool, then closes
    /// the picker.
    SetTool(Tool),
    /// A non-tool row applied its state change — the host closes the
    /// picker.
    Close,
    /// Row resolved to no choice, or the press hit popup chrome —
    /// swallow and keep the picker open.
    Swallow,
    /// Outside press — the host blurs its text inputs (a blank press),
    /// then closes the picker.
    Outside,
}

/// Shape-dropdown press. Caller must have checked
/// `editor_ui.shape_picker.open` and resolved `panel_rect`.
pub fn press_shape_picker(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> ShapePickerPress {
    let picker = ShapePicker::for_editor_ui(&state.editor_ui);
    match picker.hit_popup(panel_rect, point) {
        crate::widgets::shape_picker::SelectHit::Row(idx) => {
            apply_shape_picker_choice(state, picker.choice_at(idx))
        }
        crate::widgets::shape_picker::SelectHit::Inside => ShapePickerPress::Swallow,
        crate::widgets::shape_picker::SelectHit::Outside => ShapePickerPress::Outside,
    }
}

/// Run a shape picker choice from the shared popup or a native menu.
pub fn apply_shape_picker_choice(
    state: &mut EditorState,
    choice: Option<ShapeChoice>,
) -> ShapePickerPress {
    match choice {
        Some(ShapeChoice::Tool(tool)) => ShapePickerPress::SetTool(tool),
        Some(ShapeChoice::OpenIconPicker) => {
            state.editor_ui.open_icon_picker(false);
            ShapePickerPress::Close
        }
        Some(ShapeChoice::InsertGenerator(index)) => {
            if let Some(starter) = op_editor_core::generator::GENERATOR_STARTERS.get(index) {
                let runner = op_editor_core::generator::installed_generator_runner();
                let _ = state.insert_generator_starter(starter, runner);
            }
            ShapePickerPress::Close
        }
        Some(ShapeChoice::ImportImageOrSvg) => {
            // Neither host owns a file-picker service here — both
            // raise the same pending flag for their host loop.
            state.editor_ui.pending_file_action = Some(
                op_editor_core::editor_ui_state::FileAction::ImportImageOrSvg(
                    SvgLinearPlacement::PenEndpoints,
                ),
            );
            ShapePickerPress::Close
        }
        None => ShapePickerPress::Swallow,
    }
}

// ─── TopBar ────────────────────────────────────────────────────────────

/// Outcome of a TopBar hit routed through the shared arms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TopBarPress {
    /// Handled — the host marks dirty and consumes the press.
    Handled,
    /// The file menu was toggled: the host also clears the layer-panel
    /// hover wash, then marks dirty and consumes the press.
    FileMenuToggled,
    /// Platform-specific hit (fullscreen / preview / git panel /
    /// account) — the host handles it itself.
    Platform,
}

/// Apply the TopBar hits whose behaviour is identical on both hosts.
/// The platform arms stay in each host's `press.rs`.
pub fn apply_shared_top_bar_hit(
    state: &mut EditorState,
    hit: TopBarHit,
    now_ms: u64,
) -> TopBarPress {
    state.editor_ui.dismiss_top_bar_tip();
    match hit {
        TopBarHit::ToggleSidebar => {
            crate::widgets::host_canvas_geometry::toggle_editor_sidebar(state);
            TopBarPress::Handled
        }
        TopBarHit::ToggleTheme => {
            state.editor_ui.theme_mode = state.editor_ui.theme_mode.flipped();
            TopBarPress::Handled
        }
        TopBarHit::ToggleLocale => {
            core_press::toggle_locale_picker(&mut state.editor_ui);
            TopBarPress::Handled
        }
        TopBarHit::OpenExportMenu => {
            core_press::toggle_export_quick_menu(&mut state.editor_ui);
            TopBarPress::Handled
        }
        // The full-size Asset Center supersedes open dropdowns.
        TopBarHit::OpenAssetCenter => {
            core_press::close_export_quick_menu(&mut state.editor_ui);
            core_press::close_locale_picker(&mut state.editor_ui);
            state.editor_ui.file_menu_open = false;
            state.editor_ui.file_menu.hover = None;
            state.editor_ui.import_menu_open = false;
            state.editor_ui.import_menu.open = false;
            state.editor_ui.import_menu.hover = None;
            state.editor_ui.account_menu_open = false;
            state.editor_ui.open_goodies(now_ms);
            state.chat.blur_input(now_ms);
            TopBarPress::Handled
        }
        TopBarHit::OpenAgentSettings => {
            state.editor_ui.agent_settings_open = true;
            state.chat.blur_input(now_ms);
            TopBarPress::Handled
        }
        TopBarHit::Collaboration => {
            let phase = state.editor_ui.collab.phase;
            let panel = &mut state.editor_ui.collab.panel;
            panel.open = !panel.open;
            panel.hover = None;
            if panel.open {
                panel.view = if phase.is_authenticated() {
                    op_editor_core::CollabPanelView::Session
                } else if phase == op_editor_core::CollabConnectionPhase::Discovering {
                    op_editor_core::CollabPanelView::Join
                } else {
                    op_editor_core::CollabPanelView::Home
                };
                state.editor_ui.file_menu_open = false;
                state.editor_ui.import_menu_open = false;
                state.editor_ui.import_menu.open = false;
                core_press::close_locale_picker(&mut state.editor_ui);
                state.editor_ui.account_menu_open = false;
            }
            state.chat.blur_input(now_ms);
            TopBarPress::Handled
        }
        TopBarHit::OpenImportMenu => {
            core_press::toggle_import_menu(&mut state.editor_ui);
            TopBarPress::Handled
        }
        TopBarHit::Home => {
            // The workspace Home button opens Dashboard. File → Studio
            // still opens the separate Studio surface.
            if !super::dashboard::open(state, now_ms) {
                state.editor_ui.pending_file_action =
                    Some(op_editor_core::editor_ui_state::FileAction::Home);
                state.editor_ui.file_menu_open = false;
                state.editor_ui.file_menu.hover = None;
            }
            TopBarPress::Handled
        }
        TopBarHit::FileTitle => TopBarPress::Handled,
        TopBarHit::NewFile => {
            state.editor_ui.pending_file_action = Some(op_editor_core::FileAction::New);
            TopBarPress::Handled
        }
        TopBarHit::PresentBrowser => {
            op_editor_core::browser_layer::request_presentation(state);
            TopBarPress::Handled
        }
        TopBarHit::ToggleFileMenu => {
            core_press::toggle_file_menu(&mut state.editor_ui);
            TopBarPress::FileMenuToggled
        }
        TopBarHit::ToggleFullscreen
        | TopBarHit::TogglePreview
        | TopBarHit::ReplayMotion
        | TopBarHit::ToggleGitPanel
        | TopBarHit::Account => TopBarPress::Platform,
    }
}

// ─── LayerPanel click ──────────────────────────────────────────────────

/// Residual host work after [`apply_layer_panel_click`]. Every variant
/// consumes the click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LayerPanelClick {
    /// Nothing left to do.
    Consumed,
    /// Host marks dirty.
    Dirty,
    /// Host re-fits the viewport on the (new) active page.
    Refit,
    /// The row selection changed. Native repaints off the consumed
    /// press; the web host additionally marks dirty (see its wrapper).
    SelectionChanged,
}

/// LayerPanel click dispatch — double-click rename detection, page
/// activation, row selection, and the history-guarded row toggles.
pub fn apply_layer_panel_click(
    state: &mut EditorState,
    panel: &LayerPanel,
    hit: LayerPanelHit,
    now_ms: u64,
    shift_held: bool,
) -> LayerPanelClick {
    // Build the op-editor-core context target for the double-click
    // rename detection.
    let toggle_row = state.editor_ui.canvas_direct_select_held;
    let target_for_double_click = match &hit {
        LayerPanelHit::Layer(_) if shift_held || toggle_row => {
            state.editor_ui.last_layer_click = None;
            None
        }
        LayerPanelHit::Layer(id) => Some(LayerContextTarget::Layer(id.clone())),
        LayerPanelHit::Page(idx) => Some(LayerContextTarget::Page(*idx)),
        _ => None,
    };
    if let Some(target) = target_for_double_click {
        if let Some((prev, prev_ms)) = state.editor_ui.last_layer_click.clone() {
            if prev == target && now_ms.saturating_sub(prev_ms) < 400 {
                let started = match &target {
                    LayerContextTarget::Layer(id) => state.start_rename_layer(id.clone()),
                    LayerContextTarget::Page(idx) => state.start_rename_page(*idx),
                    LayerContextTarget::Canvas => false,
                };
                if started {
                    if let Some(rename) = state.ui.layer_rename.as_mut() {
                        rename.input.touch(now_ms);
                    }
                }
                state.editor_ui.last_layer_click = None;
                return LayerPanelClick::Dirty;
            }
        }
        state.editor_ui.last_layer_click = Some((target, now_ms));
    }
    match hit {
        LayerPanelHit::Page(idx) => {
            let page_changed = idx != state.ui.active_page_index;
            let _ = state.set_active_page(idx);
            state.clear_selection();
            if page_changed {
                // Land centered on the new page's content instead of
                // keeping the previous page's pan/zoom.
                LayerPanelClick::Refit
            } else {
                // Clicking the already-active page may clear selection,
                // but must preserve the user's current canvas view.
                LayerPanelClick::Dirty
            }
        }
        LayerPanelHit::Layer(node_id) => {
            if shift_held && !panel.metrics.touch {
                panel.extend_selection_to(state, &node_id);
            } else if shift_held || toggle_row {
                state.toggle_selection(node_id);
            } else {
                state.set_single_selection(node_id);
            }
            LayerPanelClick::SelectionChanged
        }
        LayerPanelHit::ToggleHidden(node_id) => {
            // TS toggleVisibility → mutateWithHistory
            // (document-store-node-actions.ts:162-174).
            core_press::with_doc_history(state, |s| s.toggle_node_hidden(&node_id));
            LayerPanelClick::Dirty
        }
        LayerPanelHit::ToggleLocked(node_id) => {
            // TS toggleLock → mutateWithHistory
            // (document-store-node-actions.ts:176-188).
            core_press::with_doc_history(state, |s| s.toggle_node_locked(&node_id));
            LayerPanelClick::Dirty
        }
        LayerPanelHit::ToggleCollapsed(node_id) => {
            // Collapse is a tree-view-only concern (not document state),
            // so it stays OUT of history.
            state.toggle_node_collapsed(&node_id);
            LayerPanelClick::Dirty
        }
        LayerPanelHit::AddPage => {
            // TS addPage pushes history before the insert
            // (document-store-pages.ts:19-49).
            if core_press::with_doc_history(state, |s| s.add_page().is_some()) {
                LayerPanelClick::Refit
            } else {
                LayerPanelClick::Consumed
            }
        }
        LayerPanelHit::DeletePage(idx) => {
            // TS removePage pushes history after its last-page guard
            // (document-store-pages.ts:51-63) — `with_doc_history` skips
            // the push when the guard rejects the delete.
            let deleting_active = idx == state.ui.active_page_index;
            if core_press::with_doc_history(state, |s| s.remove_page(idx)) {
                if deleting_active {
                    LayerPanelClick::Refit
                } else {
                    LayerPanelClick::Dirty
                }
            } else {
                LayerPanelClick::Consumed
            }
        }
    }
}

// ─── LayerPanel context menu ───────────────────────────────────────────

/// Outcome of a right-press routed to the LayerPanel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LayerContextMenuPress {
    /// A context menu opened on the pressed row.
    Opened,
    /// No row was hit but an open menu was dismissed.
    Dismissed,
    /// Nothing was hit — the host treats it as a blank press.
    Missed,
}

/// Canvas and Layers use the same target depth and action handlers.
/// Secondary presses never advance the primary double-click tracker.
pub fn canvas_context_target(
    state: &EditorState,
    scene: &crate::layout_scene::LayoutScene,
    point: Point2D,
    width: f32,
    height: f32,
) -> Option<LayerPanelHit> {
    if state.editor_ui.preview.mode
        || state.editor_ui.workspace.visible
        || state.editor_ui.home.visible
    {
        return None;
    }
    let point =
        super::host_canvas_geometry::canvas_doc_point(state, point.x, point.y, width, height)?;
    let path: Vec<_> = scene
        .node_path_at_doc_point(point, state.viewport.zoom)?
        .into_iter()
        .map(op_editor_core::NodeId::new)
        .collect();
    let id = path
        .iter()
        .rev()
        .find(|id| state.is_selected(id))
        .cloned()
        .or_else(|| {
            op_editor_core::selection_resolve::resolve_canvas_depth_targets(
                &path,
                state.editor_ui.entered_container.as_ref(),
            )
            .map(|targets| targets.primary)
        })?;
    Some(LayerPanelHit::Layer(id))
}

pub fn open_context_menu_in_viewport(
    state: &mut EditorState,
    hit: Option<LayerPanelHit>,
    point: Point2D,
    width: f32,
    height: f32,
) -> LayerContextMenuPress {
    let outcome = open_layer_context_menu(state, hit, point.x, point.y);
    if outcome == LayerContextMenuPress::Opened {
        anchor_context_menu(state, width, height);
    }
    outcome
}

pub(super) fn anchor_context_menu(state: &mut EditorState, width: f32, height: f32) {
    let Some(menu) = state.editor_ui.layer_context_menu.clone() else {
        return;
    };
    let size = LayerContextMenu::for_state(state, menu).rect().size;
    let rail = super::editor_menus::layer_open(state);
    let menu = state.editor_ui.layer_context_menu.as_mut().unwrap();
    if rail {
        let edge = 5.0;
        let max_x = (width - size.x - edge).max(edge);
        let mut x = menu.anchor_x + 2.0;
        if menu.target == LayerContextTarget::Canvas && x > max_x {
            let left = menu.anchor_x - 2.0 - size.x;
            if left >= edge {
                x = left;
            }
        }
        menu.anchor_x = x.clamp(edge, max_x);
        menu.anchor_y = (menu.anchor_y - 5.0).clamp(edge, (height - size.y - edge).max(edge));
    } else {
        menu.anchor_x = menu.anchor_x.min((width - size.x - 8.0).max(0.0));
        menu.anchor_y = menu.anchor_y.min((height - size.y - 8.0).max(0.0));
    }
}

/// Open the layer / page context menu for a right-press hit, or
/// dismiss an already-open menu.
pub fn open_layer_context_menu(
    state: &mut EditorState,
    hit: Option<LayerPanelHit>,
    anchor_x: f32,
    anchor_y: f32,
) -> LayerContextMenuPress {
    use op_editor_core::editor_ui_state::LayerContextMenuState;
    match hit {
        Some(LayerPanelHit::Layer(id)) => {
            // Right-clicking a row that's part of a multi-selection keeps
            // the whole selection (so context-menu Delete / Duplicate act
            // on every selected layer); right-clicking outside the
            // selection retargets to just that row.
            if !(state.is_selected(&id) && state.selection_count() > 1) {
                state.set_single_selection(id.clone());
            }
            state.editor_ui.layer_context_menu = Some(LayerContextMenuState {
                target: LayerContextTarget::Layer(id),
                canvas_paste_point: None,
                anchor_x,
                anchor_y,
                menu: Default::default(),
            });
            LayerContextMenuPress::Opened
        }
        Some(LayerPanelHit::Page(idx)) => {
            state.editor_ui.layer_context_menu = Some(LayerContextMenuState {
                target: LayerContextTarget::Page(idx),
                canvas_paste_point: None,
                anchor_x,
                anchor_y,
                menu: Default::default(),
            });
            LayerContextMenuPress::Opened
        }
        _ => {
            if state.editor_ui.layer_context_menu.take().is_some() {
                LayerContextMenuPress::Dismissed
            } else {
                LayerContextMenuPress::Missed
            }
        }
    }
}

/// Outcome of a press routed to the OPEN layer/page context menu.
#[derive(Debug, Clone, PartialEq)]
pub enum OpenLayerMenuPress {
    /// A row was picked — the host dispatches the action, then closes
    /// the menu and marks dirty.
    Action {
        action: LayerContextAction,
        target: LayerContextTarget,
    },
    /// Menu chrome, or a row that mapped to no action — swallow the
    /// press and keep the menu open.
    Swallow,
    /// Outside press — the host blurs its text inputs (a blank press),
    /// then closes the menu and marks dirty.
    Outside,
}

/// Route a press against the open layer/page context menu. `None` when
/// no menu is open (the press falls through to lower layers).
pub fn press_open_layer_context_menu(
    state: &EditorState,
    point: Point2D,
) -> Option<OpenLayerMenuPress> {
    press_open_layer_context_menu_at(state, point, None)
}

pub fn press_open_layer_context_menu_at(
    state: &EditorState,
    point: Point2D,
    now: Option<u64>,
) -> Option<OpenLayerMenuPress> {
    use crate::widgets::layer_context_menu::{LayerContextMenu, MenuHit};
    let menu_state = state.editor_ui.layer_context_menu.clone()?;
    if state
        .editor_ui
        .editor_menus
        .closing(op_editor_core::editor_ui_state::editor_menus::MenuKind::Layer)
    {
        return Some(OpenLayerMenuPress::Swallow);
    }
    let menu = LayerContextMenu::for_state_at(state, menu_state.clone(), now);
    Some(match menu.hit(point) {
        MenuHit::Row(_) => match menu.hit_test(point) {
            Some(action) if action.disclosure() => OpenLayerMenuPress::Swallow,
            Some(action) => OpenLayerMenuPress::Action {
                action,
                target: menu_state.target,
            },
            None => OpenLayerMenuPress::Swallow,
        },
        MenuHit::Inside => OpenLayerMenuPress::Swallow,
        MenuHit::Outside => OpenLayerMenuPress::Outside,
    })
}

#[cfg(test)]
#[path = "press_flow_tests.rs"]
mod tests;
