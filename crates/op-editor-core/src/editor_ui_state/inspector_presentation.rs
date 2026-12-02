//! Effective Inspector chrome, separate from the user's explicit preference.

use super::{editor_chrome_motion::ChromeControl, EditorUiState};
use crate::{toolbar_state::EditorNavigationView, EditorState};

// In the professional workspace both rails fit at 768 logical px. Below
// that, an open sidebar gets the rail and the Inspector gets no surface.
const COMPACT_WIDTH: f32 = 768.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorPresentation {
    Full,
    Header,
    Hidden,
}

/// Transient Inspector workspace state, updated by the shared viewport API.
#[derive(Debug, Clone, Default)]
pub struct InspectorWorkspace {
    width: f32,
    // Initial professional-editor fold, retained across resizing until
    // the user makes an explicit choice. None before the first viewport.
    auto_folded: Option<bool>,
    last_presentation: Option<InspectorPresentation>,
    // The canvas badge temporarily reveals one row, not a document edit.
    ascii_effect_focus: Option<(crate::NodeId, usize, f32)>,
}

impl EditorUiState {
    pub fn focus_ascii_effect(&mut self, owner: crate::NodeId, index: usize, offset: f32) {
        let previous = self
            .inspector_workspace
            .ascii_effect_focus
            .take()
            .map_or(self.property_panel_scroll.offset, |(_, _, previous)| {
                previous
            });
        self.inspector_workspace.ascii_effect_focus = Some((owner, index, previous));
        self.property_panel_scroll.offset = offset;
    }

    pub fn focused_ascii_effect(&self, owner: &crate::NodeId) -> Option<usize> {
        let (current, index, _) = self.inspector_workspace.ascii_effect_focus.as_ref()?;
        (owner == current).then_some(*index)
    }

    pub fn dismiss_ascii_effect_focus(&mut self) -> bool {
        let Some((_, _, offset)) = self.inspector_workspace.ascii_effect_focus.take() else {
            return false;
        };
        self.property_panel_scroll.offset = offset;
        true
    }

    pub fn compact_inspector_workspace(&self, width: f32) -> bool {
        self.professional_canvas_visible() && width > 0.0 && width < COMPACT_WIDTH
    }

    fn inspector_presentation_at(&self, width: f32) -> InspectorPresentation {
        use InspectorPresentation::*;
        if self.touch_chrome() {
            return Full;
        }
        let compact = self.compact_inspector_workspace(width);
        let auto_folded = self.professional_canvas_visible()
            && self.inspector_workspace.auto_folded.unwrap_or(compact);
        if (self.professional_canvas_visible() && self.comments.mode)
            || self.editor_navigation.view == Some(EditorNavigationView::Layers)
            || (compact && self.sidebar_open)
        {
            Hidden
        } else if self.property_panel_collapsed || auto_folded {
            Header
        } else {
            Full
        }
    }

    pub fn inspector_suppressed_by_chrome(&self) -> bool {
        self.inspector_presentation_at(self.inspector_workspace.width)
            != InspectorPresentation::Full
    }
}

impl EditorState {
    pub fn inspector_presentation_at(&self, width: f32) -> InspectorPresentation {
        let mode = self.editor_ui.inspector_presentation_at(width);
        if mode != InspectorPresentation::Hidden && self.has_property_panel_content() {
            mode
        } else {
            InspectorPresentation::Hidden
        }
    }

    pub fn inspector_presentation(&self) -> InspectorPresentation {
        self.inspector_presentation_at(self.editor_ui.inspector_workspace.width)
    }

    /// The hosts publish their logical width before paint, pointer and AX
    /// dispatch. A resize must never write the explicit collapse preference.
    pub fn sync_inspector_viewport(&mut self, width: f32) {
        let ui = &self.editor_ui;
        let before = ui
            .inspector_workspace
            .last_presentation
            .unwrap_or_else(|| self.inspector_presentation());
        let ui = &mut self.editor_ui;
        if ui.inspector_workspace.auto_folded.is_none()
            && width > 0.0
            && ui.professional_canvas_visible()
        {
            ui.inspector_workspace.auto_folded = Some(ui.compact_inspector_workspace(width));
        }
        ui.inspector_workspace.width = width;
        self.reconcile_inspector_presentation(before);
    }

    pub fn toggle_inspector_disclosure(&mut self, width: f32) {
        use InspectorPresentation::*;
        if !self.editor_ui.professional_canvas_visible() {
            return;
        }
        self.sync_inspector_viewport(width);
        let before = self.inspector_presentation();
        if before == Hidden {
            return;
        }
        let ui = &mut self.editor_ui;
        ui.property_panel_collapsed = before == Full;
        ui.inspector_workspace.auto_folded = Some(false);
        ui.property_panel_disclosure_hovered = false;
        self.reconcile_inspector_presentation(before);
    }

    pub fn reconcile_inspector_presentation(&mut self, before: InspectorPresentation) {
        use InspectorPresentation::*;
        let after = self.inspector_presentation();
        self.editor_ui.inspector_workspace.last_presentation = Some(after);
        if before == after {
            return;
        }
        if after == Hidden {
            let motion = &mut self.editor_ui.editor_chrome_motion;
            if motion.keyboard_focus == Some(ChromeControl::Inspector) {
                motion.keyboard_focus = None;
            }
            self.editor_ui.property_panel_disclosure_hovered = false;
        }
        if before != Full {
            return;
        }
        // A disappearing Inspector cannot retain a draft or steal keys
        // from the working canvas. Unlike an explicit click's blur, this
        // discards unsubmitted text without applying a property change.
        crate::host_escape_transitions::escape_property_focus(self);
        crate::host_escape_transitions::escape_effect_param_focus(self);
        crate::inner_shadow::discard(self);
        self.ui.property_geometry_initial = None;
        self.ui.scale_inspector.button_focus = None;
        self.ui.scale_inspector.close_presets(0, true);
        let ui = &mut self.editor_ui;
        ui.dismiss_ascii_effect_focus();
        ui.inspector_alignment_focus = None;
        ui.path_context_focus = None;
        ui.path_appearance_focus = None;
        ui.mixed_stroke_edge = None;
        ui.close_fill_type_picker();
        ui.close_effect_add_picker();
        ui.close_color_variable_picker();
        ui.close_instance_component_picker();
        ui.close_interaction_menu();
        ui.close_corner_expand();
        if ui.font_picker_purpose == Some(super::FontPickerPurpose::PropertyText) {
            ui.close_font_picker();
        }
        ui.image_panel.close_popovers();
        ui.image_fill_popover_open = false;
        ui.export_scale_picker_open = false;
        ui.export_format_picker_open = false;
        ui.padding_mode_popover_open = false;
        ui.stroke_mode_popover_open = false;
        ui.compositing_picker = Default::default();
        ui.compositing_picker_target = None;
        if self
            .ui
            .color_picker
            .as_ref()
            .is_some_and(|picker| picker.variable.is_none())
        {
            self.close_color_picker();
        }
    }
}
