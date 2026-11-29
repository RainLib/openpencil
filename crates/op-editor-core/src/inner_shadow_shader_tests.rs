use super::*;

const GLSL: &str = r#"
precision highp float;
/** @time */
uniform float elapsed;
/** @label Rows @default 48 @range 16, 140 */
uniform float rows;
/** @backdrop */
uniform sampler2D echo;
/** @default false */
uniform bool gate;
void main() { gl_FragColor = vec4(rows / 255.0 + elapsed, gate ? 1.0 : 0.0, 0.0, 1.0); }
"#;

fn editor() -> EditorState {
    let wire = r##"{"version":"1.0","children":[
        {"type":"rectangle","id":"shape","width":220,"height":160,"fill":[{"type":"solid","color":"#EE4466"}],
         "effects":[{"type":"background_blur","radius":7},{"type":"shadow","color":"#00000040",
                     "offsetX":0,"offsetY":4,"blur":4,"spread":0}]},
        {"type":"rectangle","id":"other","width":140,"height":160}]}"##;
    let doc = jian_ops_schema::load_str(wire).unwrap().value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.set_single_selection(crate::NodeId::new("shape"));
    state
}

fn file() -> ShaderSourceFile {
    ShaderSourceFile {
        name: "local.glsl".into(),
        glsl: GLSL.into(),
    }
}

fn start(state: &mut EditorState, kind: ShaderSourceKind) -> ShaderSourceRequest {
    assert!(request_shader_source(state, kind));
    take_shader_source_request(state).unwrap()
}

#[test]
fn install_and_typed_edits_each_take_one_owned_history_edge() {
    let mut state = editor();
    let siblings = fills::node_effects(state.selected_node().unwrap()).to_vec();
    assert!(add_shader(&mut state));
    assert_eq!(index(&state), Some(2));
    assert_eq!(state.history.past.len(), 1);
    let request = start(&mut state, ShaderSourceKind::File);
    assert!(finish_shader_source(
        &mut state,
        request,
        Ok(file()),
        |sksl| {
            assert!(sksl.contains("uniform float time;"));
            Ok(())
        }
    ));
    assert_eq!(state.history.past.len(), 2);
    assert_eq!(index(&state), Some(2));
    assert_eq!(shader_parameter_draft(&state, 0).as_deref(), Some("48"));
    assert!(set_shader_parameter(&mut state, 0, "42.75"));
    assert_eq!(shader_parameter_draft(&state, 0).as_deref(), Some("42.75"));
    assert!(set_shader_parameter(&mut state, 0, "1000"));
    assert_eq!(shader_parameter_draft(&state, 0).as_deref(), Some("140"));
    assert_eq!(
        shader_texture_mode(&state, 1),
        Some(ShaderTextureMode::Background)
    );
    assert!(set_shader_texture_mode(
        &mut state,
        1,
        ShaderTextureMode::Object
    ));
    assert!(set_shader_parameter(&mut state, 2, "true"));
    assert!(!set_shader_parameter(&mut state, 2, "true"));
    assert!(!set_shader_parameter(&mut state, 0, "nan"));
    assert_eq!(state.history.past.len(), 6);
    assert_eq!(
        &fills::node_effects(state.selected_node().unwrap())[..2],
        siblings.as_slice()
    );
    for _ in 0..5 {
        assert!(state.undo());
        assert_eq!(index(&state), Some(2));
    }
    assert!(body(&state).unwrap().pen_shader.is_none());
    for _ in 0..5 {
        assert!(state.redo());
        assert_eq!(index(&state), Some(2));
    }
    assert_eq!(shader_parameter_draft(&state, 2).as_deref(), Some("true"));
    assert_eq!(
        shader_texture_mode(&state, 1),
        Some(ShaderTextureMode::Object)
    );
}

#[test]
fn inline_sample_undo_keeps_the_card_and_redo_closes_it_without_losing_source() {
    let mut state = editor();
    assert!(add_shader(&mut state));
    let request = start(
        &mut state,
        ShaderSourceKind::Sample(ShaderSample::AsciiEchoAlternate),
    );
    assert!(finish_shader_source(
        &mut state,
        request,
        Ok(file()),
        |_| Ok(())
    ));
    let authored = body(&state).unwrap().clone();
    assert!(state.undo());
    assert_eq!(index(&state), Some(2));
    assert!(body(&state).unwrap().pen_shader.is_none());
    assert!(state.redo());
    assert_eq!(index(&state), None);
    assert_eq!(effect_at(&state, 2), Some(&PenEffect::Shader(authored)));
}

#[test]
fn scoped_tube_keeps_the_owner_and_commits_the_reference_and_typed_inputs_together() {
    let mut state = editor();
    let sample = ShaderSample::TubeRealUsage;
    assert_eq!(
        ShaderSample::verified_source_url(sample.source_url()),
        Some(sample.source_url())
    );
    assert_eq!(
        ShaderSample::verified_source_url("https://example.test/tube.glsl"),
        None
    );
    assert!(add_shader(&mut state));
    assert!(!apply_shader_gallery_sample(&mut state, sample));
    state.editor_ui.scene_template_center.shader_effect_scope = ShaderGalleryScope::capture(&state);
    let before = state.doc.clone();
    assert!(apply_shader_gallery_sample(&mut state, sample));
    let request = take_shader_source_request(&mut state).unwrap();
    assert!(matches!(
        request.kind,
        ShaderSourceKind::Sample(ShaderSample::TubeRealUsage)
    ));
    assert!(finish_shader_source(
        &mut state,
        request,
        Ok(file()),
        |_| Ok(())
    ));
    let effect = body(&state).unwrap();
    let source = effect.pen_shader.as_ref().unwrap();
    let values = effect.uniforms.as_ref().unwrap();
    assert_eq!(source.url, "shaders/tube.glsl");
    assert_eq!(source.glsl.as_deref(), Some(GLSL));
    assert_eq!(values.len(), 18);
    assert_eq!(values["u_key"], Value::Color("#ffffffff".into()));
    assert_eq!(values["u_loopDur"], Value::Float(7.3));
    assert_eq!(state.history.past.len(), 2);
    assert!(state.undo());
    assert_eq!(state.doc, before);
    assert_eq!(index(&state), Some(2));
}

#[test]
fn scoped_catalog_recipe_keeps_exact_defaults_and_rejects_incomplete_bitmap_entries() {
    use crate::pen_shader_catalog;
    let families = pen_shader_catalog::families().unwrap();
    let primary = families
        .iter()
        .position(|group| group.family == "Tube")
        .unwrap()
        * 5;
    let bitmap_entry = families
        .iter()
        .flat_map(|group| &group.tiles)
        .position(|tile| tile.has_bitmaps)
        .unwrap();
    let mut state = editor();
    assert!(add_shader(&mut state));
    assert!(!request_shader_source(
        &mut state,
        ShaderSourceKind::Catalog(primary)
    ));
    assert!(!apply_shader_catalog_entry(&mut state, primary));
    state.editor_ui.scene_template_center.shader_effect_scope = ShaderGalleryScope::capture(&state);
    let before = state.doc.clone();
    assert!(!apply_shader_catalog_entry(&mut state, bitmap_entry));
    assert!(!apply_shader_catalog_entry(&mut state, usize::MAX));
    assert!(apply_shader_catalog_entry(&mut state, primary));
    let request = take_shader_source_request(&mut state).unwrap();
    assert!(matches!(request.kind, ShaderSourceKind::Catalog(index) if index == primary));
    assert!(finish_shader_source(
        &mut state,
        request,
        Ok(file()),
        |_| Ok(())
    ));
    let effect = body(&state).unwrap();
    assert_eq!(effect.pen_shader.as_ref().unwrap().url, "shaders/tube.glsl");
    let values = effect.uniforms.as_ref().unwrap();
    assert_eq!(values["u_loopDur"], Value::Float(7.32));
    assert_eq!(values["u_thickness"], Value::Float(0.452));
    assert!(
        !values.contains_key("u_bloomAmt"),
        "keep the declared shader default sparse"
    );
    assert!(state.undo());
    assert_eq!(state.doc, before);
}

#[test]
fn expired_results_finishing_after_another_pick_or_card_reopen_cannot_write() {
    let mut state = editor();
    assert!(add_shader(&mut state));
    let superseded = start(&mut state, ShaderSourceKind::File);
    let dismissed = start(&mut state, ShaderSourceKind::File);
    assert!(super::super::close(&mut state));
    assert!(open(&mut state, 2));
    let active = start(&mut state, ShaderSourceKind::File);
    assert!(!finish_shader_source(
        &mut state,
        superseded,
        Ok(file()),
        |_| panic!("expired")
    ));
    assert!(!finish_shader_source(
        &mut state,
        dismissed,
        Ok(file()),
        |_| panic!("dismissed")
    ));
    assert!(active.is_current(&state));
    state.set_single_selection(crate::NodeId::new("other"));
    assert!(!finish_shader_source(
        &mut state,
        active,
        Ok(file()),
        |_| panic!("selection changed")
    ));
    assert_eq!(state.history.past.len(), 1);
}

#[test]
fn compiler_failure_preserves_previous_shader_but_a_missing_reference_is_stored() {
    let mut state = editor();
    assert!(add_shader(&mut state));
    let sample = start(
        &mut state,
        ShaderSourceKind::Sample(ShaderSample::AsciiEchoShaderOnly),
    );
    assert!(finish_shader_source(
        &mut state,
        sample,
        Ok(file()),
        |_| Ok(())
    ));
    let good = body(&state).unwrap().clone();
    let invalid = start(&mut state, ShaderSourceKind::File);
    assert!(finish_shader_source(
        &mut state,
        invalid,
        Ok(file()),
        |_| Err("GPU rejected".into())
    ));
    assert_eq!(body(&state), Some(&good));
    assert_eq!(state.history.past.len(), 2);
    assert_eq!(
        state
            .editor_ui
            .shader_effect_notice
            .as_ref()
            .unwrap()
            .message,
        "GPU rejected"
    );
    let missing = start(
        &mut state,
        ShaderSourceKind::Reference("./missing.glsl".into()),
    );
    assert!(finish_shader_source(
        &mut state,
        missing,
        Err("Not found".into()),
        |_| panic!("no source")
    ));
    let reference = body(&state).unwrap().pen_shader.as_ref().unwrap();
    assert_eq!(reference.url, "./missing.glsl");
    assert!(reference.glsl.is_none());
    assert_eq!(state.history.past.len(), 3);
    assert!(state.undo());
    assert_eq!(body(&state), Some(&good));
}

#[test]
fn sdf_source_does_not_reach_the_host_compiler_or_replace_a_working_effect() {
    let mut state = editor();
    assert!(add_shader(&mut state));
    let initial = start(&mut state, ShaderSourceKind::File);
    assert!(finish_shader_source(
        &mut state,
        initial,
        Ok(file()),
        |_| Ok(())
    ));
    let old = body(&state).unwrap().clone();
    let undo_edges = state.history.past.len();
    let request = start(&mut state, ShaderSourceKind::File);
    assert!(finish_shader_source(&mut state, request, Ok(ShaderSourceFile {
        name: "distance.glsl".into(),
        glsl: "/** @sdf */ uniform sampler2D field; void main() { gl_FragColor = texture2D(field, vec2(0.5)); }".into(),
    }), |_| panic!("compiler-only SDF must not enter the authoring validator")));
    assert_eq!(body(&state), Some(&old));
    assert_eq!(state.history.past.len(), undo_edges);
    assert!(state
        .editor_ui
        .shader_effect_notice
        .as_ref()
        .unwrap()
        .message
        .contains("@sdf"));
}
