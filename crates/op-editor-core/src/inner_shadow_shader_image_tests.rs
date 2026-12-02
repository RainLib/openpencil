use super::*;
use crate::{fills, inner_shadow as model, NodeId};

const PNG: &[u8] = include_bytes!("../tests/fixtures/shader-texture-2x2.png");
const PROGRAM: &str = r#"
precision highp float;
/** @resolution */
uniform vec2 size;
/** @backdrop */
uniform sampler2D scene;
uniform sampler2D second;
void main() {
  vec2 uv = gl_FragCoord.xy / size;
  gl_FragColor = texture2D(scene, uv) + texture2D(second, uv) * 0.01;
}
"#;

fn open_state(document: jian_ops_schema::PenDocument) -> EditorState {
    let mut state = EditorState::from_document(document);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.shader_image_file_picker_supported = true;
    state.set_single_selection(NodeId::new("rect"));
    assert!(model::open(&mut state, 1));
    state
}

fn editor() -> EditorState {
    let source =
        serde_json::json!({"type":"shader", "penShader":{"url":"fixture.frag", "glsl":PROGRAM}});
    let doc = serde_json::json!({"version":"1.0", "children":[
        {"type":"rectangle","id":"rect","width":140,"height":90,
            "fill":[{"type":"solid","color":"#FF0000"}],"effects":[source.clone(),source]},
        {"type":"rectangle","id":"other","width":100,"height":100}
    ]});
    open_state(jian_ops_schema::load_str(&doc.to_string()).unwrap().value)
}

fn pick(state: &mut EditorState, param: usize) -> ShaderImageRequest {
    assert!(request_shader_image(state, param));
    take_shader_image_request(state).unwrap()
}

fn file() -> ShaderImageFile {
    ShaderImageFile::prepare("r206 # 绿.png", PNG.to_vec()).unwrap()
}

#[test]
fn shader_image_import_writes_one_effect_history_step_and_survives_canonical_reopen() {
    let mut state = editor();
    assert!(!can_choose_shader_image(&state, 0));
    assert!(model::set_shader_texture_mode(
        &mut state,
        0,
        ShaderTextureMode::Image
    ));
    assert_eq!(model::shader_image_reference(&state, 0), Some(""));
    let before = state.doc.clone();
    let sibling = fills::node_effects(state.selected_node().unwrap())[0].clone();
    let history = state.history.past.len();
    let req = pick(&mut state, 0);
    assert!(finish_shader_image(&mut state, req, Ok(Some(file()))));
    assert_eq!(state.history.past.len(), history + 1);
    assert_eq!(
        fills::node_effects(state.selected_node().unwrap())[0],
        sibling
    );
    let path = "images/r206 # 绿.png";
    assert_eq!(
        model::shader_parameter_draft(&state, 0).as_deref(),
        Some(path)
    );
    assert!(
        !model::set_shader_parameter(&mut state, 0, path),
        "unchanged blur must not discard the bytes"
    );
    let reference = model::shader_image_reference(&state, 0).unwrap().to_owned();
    let authored = state.doc.clone();
    assert!(state.undo());
    assert_eq!(state.doc, before);
    assert_eq!(model::shader_image_reference(&state, 0), Some(""));
    assert!(state.redo());
    assert_eq!(state.doc, authored);
    let mut saved = Vec::new();
    jian_ops_schema::image_table::write_document_with_extension(
        &mut saved,
        &state.doc,
        &jian_ops_schema::image_thumbs::capture_snapshot(),
        "editorMeta",
        &serde_json::Value::Null,
    )
    .unwrap();
    let reopened = open_state(
        jian_ops_schema::load_str(std::str::from_utf8(&saved).unwrap())
            .unwrap()
            .value,
    );
    assert!(reopened.project_images.is_empty());
    assert_eq!(
        model::shader_parameter_draft(&reopened, 0).as_deref(),
        Some(path)
    );
    let reopened_reference = model::shader_image_reference(&reopened, 0).unwrap();
    assert_eq!(reopened_reference, reference);
    assert_eq!(
        STANDARD
            .decode(reopened_reference.split_once(',').unwrap().1)
            .unwrap(),
        PNG
    );
}

#[test]
fn shader_image_cancel_failure_and_stale_completions_do_not_replace_the_texture() {
    let mut state = editor();
    assert!(model::set_shader_texture_mode(
        &mut state,
        0,
        ShaderTextureMode::Image
    ));
    let first = pick(&mut state, 0);
    assert!(finish_shader_image(&mut state, first, Ok(Some(file()))));
    let authored = state.doc.clone();
    let history = state.history.past.len();
    let cancelled = pick(&mut state, 0);
    let duplicate = cancelled.clone();
    assert!(!finish_shader_image(&mut state, cancelled, Ok(None)));
    assert!(!finish_shader_image(
        &mut state,
        duplicate,
        Ok(Some(file()))
    ));
    assert_eq!(shader_image_error(&state, 0), None);
    let invalid = pick(&mut state, 0);
    assert!(finish_shader_image(
        &mut state,
        invalid,
        Err(ShaderImageError::DecodeFailed)
    ));
    assert_eq!(
        shader_image_error(&state, 0),
        Some(ShaderImageError::DecodeFailed)
    );
    assert_eq!(shader_image_error(&state, 1), None);
    assert_eq!(state.doc, authored);
    assert_eq!(state.history.past.len(), history);

    let older_pick = pick(&mut state, 0);
    state.ui.property_focus = Some(PropertyFocus::ShaderEffectParameter(1, 0));
    state.ui.property_input.set_text("images/new-draft.png");
    assert!(!finish_shader_image(
        &mut state,
        older_pick,
        Ok(Some(file()))
    ));
    assert_eq!(state.ui.property_input.text(), "images/new-draft.png");
    crate::host_escape_transitions::escape_property_focus(&mut state);

    let old_slot = pick(&mut state, 0);
    let new_slot = pick(&mut state, 1);
    assert!(!old_slot.is_current(&state));
    assert!(new_slot.is_current(&state));
    assert!(!finish_shader_image(&mut state, old_slot, Ok(Some(file()))));
    assert!(model::set_shader_texture_mode(
        &mut state,
        1,
        ShaderTextureMode::Object
    ));
    assert!(!finish_shader_image(&mut state, new_slot, Ok(Some(file()))));
    let stale_row = pick(&mut state, 0);
    assert!(model::open(&mut state, 0));
    assert!(model::open(&mut state, 1));
    assert!(!finish_shader_image(
        &mut state,
        stale_row,
        Err(ShaderImageError::ReadFailed)
    ));
    assert_eq!(shader_image_error(&state, 0), None);
    let stale_document = pick(&mut state, 0);
    let replacement = state.doc.clone();
    state.replace_document(replacement.clone());
    state.set_single_selection(NodeId::new("rect"));
    assert!(model::open(&mut state, 1));
    assert!(!finish_shader_image(
        &mut state,
        stale_document,
        Ok(Some(file()))
    ));
    assert_eq!(state.doc, replacement);
}

#[test]
fn shader_image_caps_reject_nonraster_and_oversized_inputs_before_decode() {
    assert_eq!(file().mime(), "image/png");
    assert_eq!(
        ShaderImageFile::prepare("x.png", b"not an image".to_vec()).unwrap_err(),
        ShaderImageError::Unsupported
    );
    assert_eq!(
        ShaderImageFile::prepare("x.svg", b"<svg width='2' height='2'/>".to_vec()).unwrap_err(),
        ShaderImageError::Unsupported
    );
    let mut huge = PNG.to_vec();
    huge[16..20].copy_from_slice(&500_000_u32.to_be_bytes());
    huge[20..24].copy_from_slice(&500_000_u32.to_be_bytes());
    assert_eq!(
        ShaderImageFile::prepare("x.png", huge).unwrap_err(),
        ShaderImageError::TooLarge
    );
    let mut state = editor();
    assert!(model::set_shader_texture_mode(
        &mut state,
        0,
        ShaderTextureMode::Image
    ));
    state.editor_ui.shader_image_file_picker_supported = false;
    assert!(!request_shader_image(&mut state, 0));
}
