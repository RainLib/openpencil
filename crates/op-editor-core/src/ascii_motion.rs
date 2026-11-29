//! Canonical typed inputs for the original ASCII Motion effect.
//! The older fixed ASCII preset is intentionally separate.

use jian_ops_schema::style::{PenEffect, ShaderEffectBody, ShaderTexture, ShaderUniformValue};

use crate::{EditorState, PenNodeExt};

pub const PRESET: &str = "ascii_motion";
pub const ADD_KIND: &str = "shader_ascii_motion";
pub const SAMPLE_INPUT: &str = "sampleInput";

/// The composed object always provides coverage. This independent sampler
/// controls the reference colour. The implicit reference is the lower scene.
pub fn source(body: &ShaderEffectBody) -> ShaderTexture {
    match body.uniforms.as_ref().and_then(|map| map.get(SAMPLE_INPUT)) {
        Some(ShaderUniformValue::Texture(ShaderTexture::Object)) => ShaderTexture::Object,
        Some(ShaderUniformValue::Texture(ShaderTexture::Image { url }))
            if crate::project_images::is_relative_source(url.as_str()) =>
        {
            ShaderTexture::Image { url: url.clone() }
        }
        _ => ShaderTexture::Backdrop,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Rows,
    Key,
    Speed,
}

impl Field {
    pub const ALL: [Self; 3] = [Self::Rows, Self::Key, Self::Speed];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Rows => "Rows",
            Self::Key => "Key",
            Self::Speed => "Speed",
        }
    }

    pub const fn uniform(self) -> &'static str {
        match self {
            Self::Rows => "rows",
            Self::Key => "keyLevel",
            Self::Speed => "speed",
        }
    }

    pub const fn default_value(self) -> f32 {
        match self {
            Self::Rows => 68.08,
            Self::Key | Self::Speed => 1.0,
        }
    }

    pub const fn range(self) -> (f32, f32) {
        match self {
            Self::Rows => (16.0, 140.0),
            Self::Key => (0.0, 1.0),
            Self::Speed => (0.0, 4.0),
        }
    }

    pub fn clamp(self, value: f32) -> Option<f32> {
        let (min, max) = self.range();
        value.is_finite().then(|| value.clamp(min, max))
    }

    pub fn value(self, body: &ShaderEffectBody) -> f32 {
        match body
            .uniforms
            .as_ref()
            .and_then(|map| map.get(self.uniform()))
        {
            Some(ShaderUniformValue::Float(value)) => {
                self.clamp(*value).unwrap_or(self.default_value())
            }
            _ => self.default_value(),
        }
    }

    pub fn display(self, value: f32) -> String {
        match self {
            Self::Rows => format!("{:.0}", value.round()),
            _ => format!("{value:.2}"),
        }
    }
}

pub fn body(effect: &PenEffect) -> Option<&ShaderEffectBody> {
    match effect {
        PenEffect::Shader(value) if value.preset.as_deref() == Some(PRESET) => Some(value),
        _ => None,
    }
}

/// Follow only visible, unlocked ancestors. A filter may render locked
/// children of its target, but editing a child of a locked node is disallowed.
pub(crate) fn can_edit(state: &EditorState) -> bool {
    use jian_ops_schema::node::PenNode;

    fn find(nodes: &[PenNode], id: &str) -> bool {
        nodes.iter().any(|node| {
            let base = node.base();
            base.locked != Some(true)
                && base.visible != Some(false)
                && if node.id_str() == id {
                    crate::fills::node_supports_effects(node)
                } else {
                    node.children_ref()
                        .is_some_and(|children| find(children, id))
                }
        })
    }
    let phase = state.editor_ui.collab.phase;
    let anchor = &state.selection.anchor;
    !phase.is_authenticated()
        && !phase.freezes_document()
        && state.selection_count() == 1
        && state.selection.set.last() == Some(anchor)
        && anchor.is_real()
        && state.instance_write_virtual_anchor.is_none()
        && find(state.active_children(), anchor.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NodeId, PropertyFocus};

    fn witness() -> EditorState {
        let doc = jian_ops_schema::load_str(
            r##"{"version":"1.1","children":[
            {"type":"frame","id":"f","width":318,"height":275,"layout":"none",
             "fill":[{"type":"solid","color":"#E6DFD5"}],
             "effects":[{"type":"blur","radius":1},{"type":"shader","preset":"ascii"},
                        {"type":"shader","preset":"ascii_motion","uniforms":{"rows":68.08}}],
             "children":[{"type":"rectangle","id":"child","x":90,"y":164,"width":60,"height":46}]},
            {"type":"frame","id":"locked","width":220,"height":220,"locked":true,
             "children":[{"type":"text","id":"locked-child","content":"Locked",
                "effects":[{"type":"shader","preset":"ascii_motion"}]}]},
            {"type":"text","id":"peer","content":"Editable text"}]}"##,
        )
        .unwrap()
        .value;
        let mut state = EditorState::from_document(doc);
        state.set_single_selection(NodeId::new("f"));
        state
    }

    fn rows(state: &EditorState) -> f32 {
        Field::Rows.value(body(&crate::node_effects(state.selected_node().unwrap())[2]).unwrap())
    }

    #[test]
    fn ascii_motion_source_is_an_independent_undoable_project_binding() {
        use crate::project_images::{relative_image_sources, ProjectImages};
        use ShaderTexture::{Backdrop, Image, Object, PreviousFill};

        let mut state = witness();
        let before = state.doc.clone();
        let image = || Image {
            url: "assets/swatches.png".into(),
        };
        assert!(!state.set_selected_ascii_motion_source(2, Backdrop));
        assert!(!state.set_selected_ascii_motion_source(2, image()));
        assert!(!state.set_selected_ascii_motion_source(2, PreviousFill));
        assert!(
            !state.set_selected_ascii_motion_source(1, Object),
            "fixed ASCII stays fixed"
        );
        assert!(
            !state.undo(),
            "none of the no-op/unsupported changes enter history"
        );

        state.project_images = ProjectImages::from_wire(serde_json::json!({
            "assets/swatches.png":
                "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg=="
        }));
        assert!(state.open_ascii_motion_pane(2));
        assert_eq!(
            source(state.focused_ascii_motion_effect().unwrap().1),
            Backdrop
        );
        assert!(state.set_selected_ascii_motion_source(2, Object));
        let object = state.doc.clone();
        assert_eq!(
            source(state.focused_ascii_motion_effect().unwrap().1),
            Object
        );
        assert!(!state.set_selected_ascii_motion_source(2, Object));
        assert!(state.set_selected_ascii_motion_source(2, image()));
        assert_eq!(
            source(state.focused_ascii_motion_effect().unwrap().1),
            image()
        );
        assert_eq!(rows(&state), 68.08);
        assert!(relative_image_sources(&state.doc).contains("assets/swatches.png"));
        let json = serde_json::to_string(&state.doc).unwrap();
        assert!(!json.contains("data:image/"));
        let mut reopened =
            EditorState::from_document(jian_ops_schema::load_str(&json).unwrap().value);
        reopened.set_single_selection(NodeId::new("f"));
        assert!(reopened.open_ascii_motion_pane(2));
        assert_eq!(
            source(reopened.focused_ascii_motion_effect().unwrap().1),
            image()
        );
        assert!(state.undo());
        assert_eq!(state.doc, object);
        assert!(state.redo());
        assert!(state.set_selected_ascii_motion_source(2, Backdrop));
        assert_eq!(
            state.doc, before,
            "only the source override was added and removed"
        );
        assert!(state.undo());
        assert!(relative_image_sources(&state.doc).contains("assets/swatches.png"));
    }

    #[test]
    fn exact_effect_slot_and_one_step_per_changed_value() {
        let mut state = witness();
        let start = state.doc.clone();
        assert!(state.open_ascii_motion_pane(2));
        assert!(!state.set_selected_ascii_motion_field(1, Field::Rows, 23.0));
        assert!(!state.set_selected_ascii_motion_field(2, Field::Rows, f32::NAN));
        assert!(!state.set_selected_ascii_motion_field(2, Field::Rows, 68.08));
        assert!(!state.undo(), "opening and no-ops do not add history");
        assert!(state.set_selected_ascii_motion_field(2, Field::Rows, 24.0));
        assert!(state.set_selected_ascii_motion_field(2, Field::Rows, 112.0));
        assert_eq!(rows(&state), 112.0);
        assert!(state.undo());
        assert_eq!(rows(&state), 24.0);
        assert!(state.undo());
        assert_eq!(
            state.doc, start,
            "entire original stack, fill and child nodes"
        );
        assert!(state.redo());
        assert_eq!(rows(&state), 24.0);
        assert!(state.set_selected_ascii_motion_field(2, Field::Rows, 42.75));
        let serialized = serde_json::to_string(&state.doc).unwrap();
        assert!(serialized.contains(r#""rows":42.75"#));
        let mut cold =
            EditorState::from_document(jian_ops_schema::load_str(&serialized).unwrap().value);
        cold.set_single_selection(NodeId::new("f"));
        assert_eq!(rows(&cold), 42.75);
        assert!(cold.set_selected_ascii_motion_field(2, Field::Rows, -17.0));
        assert_eq!(rows(&cold), 16.0);
        assert!(cold.set_selected_ascii_motion_field(2, Field::Rows, 1000.0));
        assert_eq!(rows(&cold), 140.0);
    }

    #[test]
    fn selection_and_visibility_guards_prevent_stale_or_partial_writes() {
        let mut state = witness();
        let start = state.doc.clone();
        assert!(state.open_ascii_motion_pane(2));
        state.ui.property_focus = Some(PropertyFocus::AsciiMotion(Field::Rows));
        state.ui.property_input.set_text("39");
        state.toggle_selection(NodeId::new("peer"));
        assert!(state.ui.property_focus.is_none());
        assert!(state.ui.property_input.text().is_empty());
        assert!(!state.add_selected_shader_effect(ADD_KIND));
        assert!(!state.set_selected_ascii_motion_field(2, Field::Rows, 39.0));
        state.set_single_selection(NodeId::new("locked-child"));
        assert!(!state.open_ascii_motion_pane(0));
        assert!(!state.set_selected_ascii_motion_field(0, Field::Key, 0.2));
        assert_eq!(state.doc, start);

        state.set_single_selection(NodeId::new("peer"));
        assert!(state.add_selected_shader_effect(ADD_KIND));
        assert!(state.open_ascii_motion_pane(0));
        assert!(state.set_selected_ascii_motion_field(0, Field::Speed, 0.0));
        assert!(state.set_selected_effect_visible(0, false));
        assert!(!state.open_ascii_motion_pane(0));
        assert!(!state.set_selected_ascii_motion_field(0, Field::Speed, 1.0));
        assert!(state.focused_ascii_motion_effect().is_none());
    }
}

impl EditorState {
    pub fn can_edit_ascii_motion(&self) -> bool {
        can_edit(self)
    }

    pub fn open_ascii_motion_pane(&mut self, index: usize) -> bool {
        if !can_edit(self)
            || !self
                .selected_node()
                .and_then(|node| crate::node_effects(node).get(index))
                .and_then(body)
                .is_some_and(|effect| effect.visible != Some(false))
        {
            return false;
        }
        self.dismiss_ascii_effect_inspector();
        self.editor_ui.set_property_tab(crate::PropertyTab::Design);
        self.editor_ui.close_fill_type_picker();
        self.editor_ui.close_effect_add_picker();
        self.editor_ui.close_compositing_picker();
        self.editor_ui.inspector_alignment_focus = None;
        self.editor_ui.path_context_focus = None;
        self.editor_ui.path_appearance_focus = None;
        self.editor_ui.mixed_stroke_edge = None;
        self.editor_ui
            .focus_ascii_effect(self.selection.anchor.clone(), index, 0.0);
        true
    }

    pub fn dismiss_ascii_effect_inspector(&mut self) -> bool {
        if matches!(
            self.ui.property_focus,
            Some(crate::PropertyFocus::AsciiMotion(_))
        ) {
            crate::host_escape_transitions::escape_property_focus(self);
        }
        if self
            .ui
            .property_geometry_initial
            .as_ref()
            .is_some_and(|(focus, _)| matches!(focus, crate::PropertyFocus::AsciiMotion(_)))
        {
            self.ui.property_geometry_initial = None;
        }
        self.editor_ui.dismiss_ascii_effect_focus()
    }
}
