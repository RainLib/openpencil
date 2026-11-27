//! Web property-input commit glue. The commit bodies and the matching
//! draft-seeding (`property_focus_initial`) both live in
//! `op_editor_ui::widgets::property_panel_commit`; what stays here is
//! the web-side ordering (variables-panel drafts first) plus
//! `mark_dirty`.

use super::super::WidgetHost;
use op_editor_core::PropertyFocus;
use op_editor_ui::widgets::property_panel_commit as commit;
use op_editor_ui::widgets::property_panel_shader_model::ShaderEditError;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(module = "/src/shader_source_authoring.js")]
extern "C" {
    #[wasm_bindgen(js_name = prepareShaderCompiler)]
    fn prepare_shader_compiler();

    #[wasm_bindgen(js_name = validateShaderSource)]
    fn compile_shader_source(source: &str) -> String;
}

fn validate_shader_source(source: &str) -> Result<(), ShaderEditError> {
    #[cfg(target_arch = "wasm32")]
    {
        let response = compile_shader_source(source);
        match response.as_str() {
            "" => Ok(()),
            "pending" => Err(ShaderEditError::CompilerPending),
            "unavailable" => Err(ShaderEditError::CompilerUnavailable),
            "children" => Err(ShaderEditError::ChildShader),
            _ => Err(ShaderEditError::Compile(response)),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Native unit tests exercise the Web widget host without the browser.
        let _ = source;
        Err(ShaderEditError::CompilerUnavailable)
    }
}

impl WidgetHost {
    #[cfg(target_arch = "wasm32")]
    pub(in crate::widget_host) fn prepare_shader_source_compiler(&self) {
        prepare_shader_compiler();
    }

    /// Commit the floating image-fill editor's numeric draft before an action
    /// hides or replaces that editor. Keeping this guard here gives every
    /// close path the same focus/draft cleanup without disturbing unrelated
    /// property inputs.
    pub(in crate::widget_host) fn commit_image_tile_scale_focus_if_any(&mut self) -> bool {
        if self.editor_state.ui.property_focus != Some(PropertyFocus::ImageTileScale) {
            return false;
        }
        self.commit_property_focus_if_any();
        true
    }

    pub(in crate::widget_host) fn commit_effect_param_focus_if_any(&mut self) {
        if commit::commit_effect_param_focus(&mut self.editor_state) {
            self.mark_dirty();
        }
    }

    pub(in crate::widget_host) fn commit_property_focus_if_any(&mut self) {
        self.commit_variables_panel_header_focus_if_any();
        self.commit_variable_row_focus_if_any();
        self.commit_effect_param_focus_if_any();
        if commit::commit_property_focus(&mut self.editor_state, validate_shader_source) {
            self.mark_dirty();
        }
    }
}
