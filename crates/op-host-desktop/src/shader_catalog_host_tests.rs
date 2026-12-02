use super::*;

use op_editor_core::{fills, inner_shadow, AssetCenterTab, NodeId, PenNodeExt, Point2D};
use op_editor_ui::layout_scene::{SceneEffectStage, SceneFillLayer};
use serde_json::{json, Value};

use catalog::CatalogAction as Action;

// A locally authored shader, not the original Pen source.
const GLSL: &str = r#"
/** @resolution */ uniform vec2 res;
/** @backdrop */ uniform sampler2D u_backdrop;
uniform float u_rows;
void main() {
    vec4 lower = texture2D(u_backdrop, gl_FragCoord.xy / res);
    gl_FragColor = vec4(lower.rgb * u_rows / 100.0, 1.0);
}
"#;

fn canvas(mode: &str) -> EditorState {
    let mut rectangle = json!({
        "type":"rectangle", "id":"scratch", "width":232,"height":200,
        "x":-215,"y":-220,"fill":[{"type":"solid","color":"#CCCCCC"}],
    });
    if mode != "empty" {
        rectangle["effects"] = json!([{
            "type":"shadow","color":"#00000040","offsetX":0,"offsetY":4,"blur":4,"spread":0,
        }]);
    }
    if mode == "targeted" || mode == "ordinary-row" {
        rectangle["effects"].as_array_mut().unwrap().push(json!({
            "type":"shader", "penShader":{"url":""},
        }));
    }
    let doc = serde_json::from_value(json!({"version":"1.0","children":[rectangle]})).unwrap();
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    if mode != "empty" {
        state.set_single_selection(NodeId::new("scratch"));
    }
    if mode == "targeted" || mode == "ordinary-row" {
        assert!(inner_shadow::open(&mut state, 1));
    }
    state.editor_ui.open_goodies(0);
    let scope =
        (mode == "targeted").then(|| inner_shadow::ShaderGalleryScope::capture(&state).unwrap());
    state.editor_ui.scene_template_center.shader_effect_scope = scope;
    state
        .editor_ui
        .scene_template_center
        .select_tab(AssetCenterTab::Shaders);
    state
}

fn asset_fixture() -> String {
    let mut children: Vec<Value> = (0..6)
        .map(|i| {
            json!({
                "type":"rectangle","name":format!("Scratch {i}"),"x":i*10,"y":i*10,
                "width":50,"height":50,"fill":"#FF9966",
            })
        })
        .collect();
    children.push(json!({
        "type":"rectangle","name":"Live layer","width":512,"height":288,
        "fill":{"type":"shader","enabled":true,"url":"goodies/shader-library/assets/ascii-echo.glsl",
            "uniforms":{"u_rows":68.08,"u_paper":"#004a25ff","u_ink":"#57f7ffff"}},
    }));
    json!([null,{
        "type":"frame","name":"Scratch variant","layout":"none","clip":true,
        "width":512,"height":288,"fill":"#EDEDEA","children":children,
    },null,null,null])
    .to_string()
}

fn write_action(state: &mut EditorState, action: Action, example: Option<String>) {
    assert!(catalog::activate(
        state,
        1,
        action,
        Some(Point2D::new(193.0, 0.0))
    ));
    let request = catalog::take_source_request(state).unwrap();
    assert_eq!(
        request.plan().unwrap().example_url.is_some(),
        example.is_some()
    );
    assert!(finish_in_state(
        state,
        request,
        Ok(Assets {
            glsl: GLSL.into(),
            example
        }),
        100
    ));
    assert!(
        !state.editor_ui.scene_template_center.open,
        "{:?}",
        state.editor_ui.editor_toast
    );
}

#[test]
fn r213_desktop_uses_the_pen_loader_and_skia_for_the_three_catalogue_contexts() {
    let mut state = canvas("empty");
    let before = state.doc.clone();
    write_action(&mut state, Action::UseExample, Some(asset_fixture()));
    let frame = state.selected_node().unwrap();
    assert_eq!(
        frame.base().name.as_deref(),
        Some("ASCII Echo — Shader only")
    );
    assert_eq!(
        [frame.base().x, frame.base().y],
        [Some(-63.0), Some(-144.0)]
    );
    assert_eq!(frame.children().unwrap().len(), 7);
    assert_eq!(
        frame.children().unwrap()[0].base().name.as_deref(),
        Some("Live layer")
    );
    assert_eq!(serde_json::to_value(frame).unwrap()["clipContent"], true);
    assert!(state.undo());
    assert_eq!(state.doc, before);
    assert!(state.selection.is_empty());

    let mut state = canvas("selected");
    let before = state.doc.clone();
    write_action(&mut state, Action::AddFill, None);
    let selected = state.selected_node().unwrap();
    assert!(matches!(
        fills::node_fills(selected).unwrap().as_slice(),
        [
            jian_ops_schema::style::PenFill::Solid(_),
            jian_ops_schema::style::PenFill::Shader(_)
        ]
    ));
    let portable = serde_json::to_string(&state.doc).unwrap();
    let reopened = op_pen_loader::load_canonical(&portable).unwrap().value;
    let scene = op_pen_loader::pen_document_to_layout_scene(&reopened, &Default::default(), 0);
    let painted = &scene.active_page().unwrap().children[0];
    let [SceneFillLayer::Shader { shader, .. }, SceneFillLayer::Solid { .. }] =
        painted.fill_layers.as_slice()
    else {
        panic!("the renderer must put the Shader above the original solid");
    };
    assert_eq!(shader.textures.len(), 1);
    assert!(matches!(
        shader.textures[0].input,
        jian_ops_schema::style::ShaderTexture::Backdrop
    ));
    assert_eq!(state.history.past.len(), 1);
    assert!(state.undo());
    assert_eq!(state.doc, before);

    for context in ["selected", "targeted", "ordinary-row"] {
        let mut state = canvas(context);
        let before = state.doc.clone();
        write_action(&mut state, Action::ApplyEffect, None);
        let scene = op_pen_loader::pen_document_to_layout_scene(&state.doc, &Default::default(), 0);
        let painted = &scene.active_page().unwrap().children[0];
        assert!(matches!(
            painted.effect_stack.as_slice(),
            [
                SceneEffectStage::Ordinary(_),
                SceneEffectStage::PenShader(_)
            ]
        ));
        assert_eq!(
            inner_shadow::index(&state),
            (context != "selected").then_some(1)
        );
        assert_eq!(state.history.past.len(), 1);
        assert!(state.undo());
        assert_eq!(state.doc, before);
    }
}

#[test]
fn r213_desktop_copy_uses_injected_html_only_and_reports_the_real_result() {
    for succeeds in [false, true] {
        let mut state = canvas("targeted");
        let doc = state.doc.clone();
        let selection = state.selection.clone();
        assert!(catalog::activate(&mut state, 1, Action::CopyFill, None));
        assert!(deliver_copy(&mut state, 100, |html| {
            assert_eq!(catalog::COPY_MIME, "text/html");
            assert!(html.starts_with("<span data-pen-property-clipboard=\""));
            assert!(html.ends_with("\"></span>"));
            succeeds
        }));
        assert!(!deliver_copy(&mut state, 100, |_| panic!(
            "one clipboard write per intent"
        )));
        assert_eq!(
            state.editor_ui.editor_toast.as_ref().unwrap().i18n_key,
            if succeeds {
                "shaderCatalog.copied"
            } else {
                "shaderCatalog.copyFailed"
            }
        );
        assert_eq!(state.doc, doc);
        assert_eq!(state.selection, selection);
        assert!(state.history.past.is_empty());
        assert!(state.editor_ui.scene_template_center.open);
        assert_eq!(inner_shadow::index(&state), Some(1));
    }
}
