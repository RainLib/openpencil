use super::*;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use jian_ops_schema::style::PenFill;
use serde_json::Value;

const TILE: usize = 1; // ASCII Echo — Shader only.
const CENTER: Point2D = Point2D::new(193.0, 0.0);
// Original test fragment, not the official GLSL. Exercise the same
// reflection paths with a bounded, deterministic shader.
const GLSL: &str = r#"
precision highp float;
/** @resolution */ uniform vec2 u_resolution;
/** @backdrop */ uniform sampler2D u_backdrop;
uniform float u_rows;
/** @color */ uniform vec3 u_ink;
/** @color */ uniform vec3 u_paper;
void main() {
    vec4 lower = texture2D(u_backdrop, gl_FragCoord.xy / u_resolution);
    gl_FragColor = vec4(mix(u_paper, u_ink, lower.r / u_rows), 1.0);
}
"#;

#[derive(Debug, Clone, Copy)]
enum Context {
    Empty,
    Selected,
    Targeted,
    OrdinaryWithRow,
}

const CONTEXTS: [Context; 4] = [
    Context::Empty,
    Context::Selected,
    Context::Targeted,
    Context::OrdinaryWithRow,
];

fn scratch(context: Context) -> EditorState {
    let mut rectangle = json!({
        "type":"rectangle", "id":"scratch", "name":"Rectangle",
        "width":232, "height":200, "x":-215, "y":-220,
        "fill":[{"type":"solid", "color":"#CCCCCC"}],
    });
    if !matches!(context, Context::Empty) {
        rectangle["effects"] = json!([{
            "type":"shadow", "color":"#00000040", "offsetX":0, "offsetY":4, "blur":4, "spread":0,
        }]);
    }
    if matches!(context, Context::Targeted | Context::OrdinaryWithRow) {
        rectangle["effects"].as_array_mut().unwrap().push(json!({
            "type":"shader", "penShader":{"url":""},
        }));
    }
    let doc = serde_json::from_value(json!({"version":"1.0","children":[rectangle]})).unwrap();
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    if !matches!(context, Context::Empty) {
        state.set_single_selection(NodeId::new("scratch"));
    }
    if matches!(context, Context::Targeted | Context::OrdinaryWithRow) {
        assert!(inner_shadow::open(&mut state, 1));
    }
    open_gallery(&mut state, matches!(context, Context::Targeted));
    state
}

fn open_gallery(state: &mut EditorState, dedicated: bool) {
    let scope = dedicated.then(|| ShaderGalleryScope::capture(state).unwrap());
    state.editor_ui.open_goodies(100);
    let center = &mut state.editor_ui.scene_template_center;
    center.shader_effect_scope = scope;
    center.select_tab(AssetCenterTab::Shaders);
}

fn apply(state: &mut EditorState, action: CatalogAction) -> SourceRequest {
    assert!(activate(state, TILE, action, Some(CENTER)));
    take_source_request(state).unwrap()
}

#[test]
fn bundled_library_does_not_queue_catalogue_writes() {
    let mut state = scratch(Context::Empty).into_bundled_library();
    for action in [
        CatalogAction::UseExample,
        CatalogAction::AddFill,
        CatalogAction::ApplyEffect,
    ] {
        assert!(!can_activate(&state, TILE, action));
        assert!(!activate(&mut state, TILE, action, Some(CENTER)));
    }
    assert!(take_source_request(&mut state).is_none());
}

fn assets(example: Option<String>) -> Result<Assets, String> {
    Ok(Assets {
        glsl: GLSL.into(),
        example,
    })
}

fn finish(state: &mut EditorState, request: SourceRequest, result: Result<Assets, String>) -> bool {
    finish_source(
        state,
        request,
        result,
        1_000,
        |sksl| {
            assert!(sksl.contains("uniform shader ") && sksl.contains("half4 main"));
            Ok(())
        },
        |raw| {
            // The native host test also runs the actual Pen normalizer.
            let mut wrapper: Value = serde_json::from_str(raw).unwrap();
            let mut root = wrapper["children"][0].take();
            root["clipContent"] = root.as_object_mut().unwrap().remove("clip").unwrap();
            root["children"].as_array_mut().unwrap().reverse();
            serde_json::from_value(root).map_err(|err| err.to_string())
        },
    )
}

fn assert_fill(
    fill: &PenFill,
    uniforms: &std::collections::BTreeMap<String, jian_ops_schema::style::ShaderUniformValue>,
) {
    let PenFill::Shader(body) = fill else {
        panic!("not a Shader Fill")
    };
    let (source, sksl) = pen_glsl::catalog_fill::embedded_source(body).unwrap();
    assert_eq!(source.url, "shaders/ascii-echo.glsl");
    assert_eq!(source.glsl.as_deref(), Some(GLSL));
    assert_eq!(body.uniforms.as_ref(), Some(uniforms));
    assert!(sksl.contains("uniform shader "));
}

fn assert_effect(effect: &PenEffect) {
    let PenEffect::Shader(body) = effect else {
        panic!("not a Shader Effect")
    };
    assert_eq!(
        body.uniforms.as_ref(),
        Some(&catalog::tile(TILE).unwrap().1.uniforms)
    );
    assert_eq!(body.visible, None);
    let source = body.pen_shader.as_ref().unwrap();
    assert_eq!(source.url, "shaders/ascii-echo.glsl");
    assert_eq!(source.glsl.as_deref(), Some(GLSL));
}

fn fixture_example() -> Value {
    // Generated scratch equivalent with seven authored child layers,
    // not a copy of the shipped artifact. Only variant #1 is valid.
    let mut children: Vec<Value> = (0..6)
        .map(|i| {
            json!({
                "type":"rectangle", "name":format!("Scratch layer {i}"),
                "x":i*12, "y":i*8, "width":100, "height":80,
            })
        })
        .collect();
    children.push(json!({
        "type":"rectangle", "name":"Live backdrop shader", "width":512, "height":288,
        "fill":[{
            "type":"shader", "url":"goodies/shader-library/assets/ascii-echo.glsl",
            "uniforms":{"u_rows":68.08,"u_paper":"#004a25ff","u_ink":"#57f7ffff"},
        }],
    }));
    json!([null, {
        "type":"frame", "name":"Shader only", "width":512, "height":288,
        "layout":"none", "clip":true, "children":children,
        "fill":[{"type":"solid","color":"#EDEDEA"}],
    }, null, null, null])
}

#[test]
fn empty_selection_uses_json_only_for_example_and_preserves_the_old_root() {
    for action in [
        CatalogAction::UseExample,
        CatalogAction::AddFill,
        CatalogAction::ApplyEffect,
    ] {
        let mut state = scratch(Context::Empty);
        let old = state.doc.clone();
        let request = apply(&mut state, action);
        let plan = request.plan().unwrap();
        let example = action == CatalogAction::UseExample;
        assert_eq!(
            plan.glsl_url,
            "https://app.pen.dev/goodies/shader-library/assets/ascii-echo.glsl"
        );
        assert_eq!(
            plan.example_url.as_deref(),
            example.then_some(
                "https://app.pen.dev/goodies/shader-library/examples/ascii-echo.pen.json"
            )
        );
        assert!(finish(
            &mut state,
            request,
            assets(example.then(|| fixture_example().to_string()))
        ));
        assert!(
            !gallery_open(&state),
            "{action:?} did not commit: {:?}",
            state.editor_ui.editor_toast
        );
        assert_eq!(state.active_children().len(), 2);
        assert_eq!(&state.active_children()[0], &old.children[0]);
        let selected = state.selected_node().unwrap();
        let wire = serde_json::to_value(selected).unwrap();
        assert_eq!(wire["type"], "frame");
        assert_eq!(wire["name"], "ASCII Echo — Shader only");
        assert_eq!(
            [wire["x"].as_f64(), wire["y"].as_f64()],
            [Some(-63.0), Some(-144.0)]
        );
        assert_eq!(
            [wire["width"].as_f64(), wire["height"].as_f64()],
            [Some(512.0), Some(288.0)]
        );
        let uniforms = &catalog::tile(TILE).unwrap().1.uniforms;
        match action {
            CatalogAction::UseExample => {
                assert_eq!(wire["clipContent"], true);
                let children = selected.children().unwrap();
                assert_eq!(children.len(), 7);
                assert_eq!(
                    children[0].base().name.as_deref(),
                    Some("Live backdrop shader")
                );
                assert_fill(&fills::node_fills(&children[0]).unwrap()[0], uniforms);
                assert_ne!(children[0].id_str(), "catalog-example-2");
            }
            CatalogAction::AddFill => {
                assert!(selected.children().is_none_or(|nodes| nodes.is_empty()));
                assert_fill(&fills::node_fills(selected).unwrap()[0], uniforms);
                assert!(fills::node_effects(selected).is_empty());
            }
            CatalogAction::ApplyEffect => {
                assert!(selected.children().is_none_or(|nodes| nodes.is_empty()));
                assert!(
                    matches!(&fills::node_fills(selected).unwrap()[0], PenFill::Solid(fill) if fill.color == "#ffffff")
                );
                assert_effect(&fills::node_effects(selected)[0]);
            }
            CatalogAction::CopyFill => unreachable!(),
        }
        assert_eq!(state.history.past.len(), 1);
        assert!(state.undo());
        assert_eq!(state.doc, old);
        assert!(state.selection.is_empty());
    }
}

#[test]
fn selected_body_and_use_example_are_fill_append_in_both_gallery_entries() {
    for context in [
        Context::Selected,
        Context::Targeted,
        Context::OrdinaryWithRow,
    ] {
        for action in [CatalogAction::UseExample, CatalogAction::AddFill] {
            let mut state = scratch(context);
            let old = state.doc.clone();
            let old_selection = state.selection.clone();
            let request = apply(&mut state, action);
            assert!(request.plan().unwrap().example_url.is_none());
            assert!(finish(&mut state, request, assets(None)));
            assert_eq!(state.active_children().len(), 1);
            assert_eq!(state.selection, old_selection);
            assert!(!gallery_open(&state));
            let selected = state.selected_node().unwrap();
            let fills = fills::node_fills(selected).unwrap();
            assert_eq!(fills.len(), 2);
            assert_eq!(
                &fills[0],
                &super::fills::node_fills(&old.children[0]).unwrap()[0]
            );
            assert_fill(&fills[1], &catalog::tile(TILE).unwrap().1.uniforms);
            let order: Vec<_> =
                pen_glsl::catalog_fill::stack_order(fills, pen_glsl::catalog_fill::is_catalog)
                    .map(|(index, _)| index)
                    .collect();
            assert_eq!(order, [1, 0]);
            assert_eq!(
                super::fills::node_effects(selected),
                super::fills::node_effects(&old.children[0])
            );
            if matches!(context, Context::Targeted | Context::OrdinaryWithRow) {
                assert_eq!(inner_shadow::index(&state), Some(1));
            }
            assert_eq!(state.history.past.len(), 1);
            assert!(state.undo());
            assert_eq!(state.doc, old);
            assert_eq!(state.selection, old_selection);
        }
    }
}

#[test]
fn effect_only_replaces_the_active_row_in_either_entry_and_undo_restores_it() {
    for context in [
        Context::Selected,
        Context::Targeted,
        Context::OrdinaryWithRow,
    ] {
        let mut state = scratch(context);
        let old = state.doc.clone();
        let old_selection = state.selection.clone();
        let request = apply(&mut state, CatalogAction::ApplyEffect);
        assert!(request.plan().unwrap().example_url.is_none());
        assert!(finish(&mut state, request, assets(None)));
        assert!(!gallery_open(&state));
        let selected = state.selected_node().unwrap();
        assert_eq!(
            fills::node_fills(selected),
            fills::node_fills(&old.children[0])
        );
        let effects = fills::node_effects(selected);
        assert_eq!(effects.len(), 2);
        assert_eq!(&effects[0], &fills::node_effects(&old.children[0])[0]);
        assert_effect(&effects[1]);
        let replaced = !matches!(context, Context::Selected);
        assert_eq!(inner_shadow::index(&state), replaced.then_some(1));
        assert_eq!(state.history.past.len(), 1);
        assert_eq!(state.selection, old_selection);
        assert!(state.undo());
        assert_eq!(state.doc, old);
        assert_eq!(state.selection, old_selection);
        assert_eq!(inner_shadow::index(&state), replaced.then_some(1));
    }
}

fn copy(state: &mut EditorState) -> String {
    assert!(activate(state, TILE, CatalogAction::CopyFill, None));
    assert!(take_source_request(state).is_none());
    let req = take_copy_request(state).unwrap();
    assert!(take_copy_request(state).is_none());
    let html = copy_html(state, &req, || Some(0xb6b7)).unwrap();
    assert!(finish_copy(state, req, true, 150));
    html
}

#[test]
fn copy_is_property_html_only_and_same_document_paste_is_the_same_one_undo_fill_edit() {
    for context in CONTEXTS {
        let mut state = scratch(context);
        let old = state.doc.clone();
        let old_selection = state.selection.clone();
        let html = copy(&mut state);
        assert!(gallery_open(&state));
        let encoded = html
            .strip_prefix("<span data-pen-property-clipboard=\"")
            .unwrap()
            .strip_suffix("\"></span>")
            .unwrap();
        let data: Value = serde_json::from_slice(&STANDARD.decode(encoded).unwrap()).unwrap();
        let url = data["fills"]["url"].as_str().unwrap();
        assert!(url.starts_with("file:///op-shader-") && url.ends_with("/shaders/ascii-echo.glsl"));
        assert_eq!(
            data,
            json!({"fills":{"type":"shader","enabled":true,"url":url,
            "uniforms":{"u_rows":68.08,"u_paper":"#004a25ff","u_ink":"#57f7ffff"}}})
        );
        assert_eq!(state.doc, old);
        assert_eq!(state.selection, old_selection);
        assert_eq!(state.history.past.len(), 0);
        assert_eq!(state.document_revision(), 0);
        assert_eq!(
            state.editor_ui.editor_toast.as_ref().unwrap().i18n_key,
            "shaderCatalog.copied"
        );

        state.editor_ui.close_scene_template_center();
        state.set_single_selection(NodeId::new("scratch"));
        assert!(paste_property(&mut state, &html, 200));
        let request = take_source_request(&mut state).unwrap();
        assert!(request.plan().unwrap().example_url.is_none());
        assert!(finish(&mut state, request, assets(None)));
        assert_fill(
            &fills::node_fills(state.selected_node().unwrap()).unwrap()[1],
            &catalog::tile(TILE).unwrap().1.uniforms,
        );
        assert!(state.undo());
        assert_eq!(state.doc, old);

        let mut other = scratch(Context::Selected);
        assert!(paste_property(&mut other, &html, 200));
        assert!(take_source_request(&mut other).is_none());
        assert!(other.history.past.is_empty());
    }
}

#[test]
fn stale_document_row_tab_revision_and_drafts_never_author() {
    let mutate: [fn(&mut EditorState); 7] = [
        |state| {
            state.editor_ui.close_scene_template_center();
            open_gallery(state, true);
        },
        |state| {
            let document = state.doc.clone();
            state.replace_document(document);
            state.set_single_selection(NodeId::new("scratch"));
            inner_shadow::open(state, 1);
            open_gallery(state, true);
        },
        |state| {
            assert!(inner_shadow::open(state, 1));
        },
        |state| {
            state.ui.property_focus = Some(crate::PropertyFocus::ShaderEffectSource(1));
            state.ui.property_input.set_text("uncommitted.glsl");
        },
        |state| {
            state
                .editor_ui
                .scene_template_center
                .select_tab(AssetCenterTab::Templates);
            state
                .editor_ui
                .scene_template_center
                .select_tab(AssetCenterTab::Shaders);
        },
        |state| {
            state.commit_history();
            assert!(state.undo());
        },
        |state| {
            let _newer = apply(state, CatalogAction::ApplyEffect);
        },
    ];
    for update in mutate {
        let mut state = scratch(Context::Targeted);
        let request = apply(&mut state, CatalogAction::ApplyEffect);
        update(&mut state);
        let old = state.doc.clone();
        let history = state.history.past.len();
        assert!(!finish_source(
            &mut state,
            request,
            assets(None),
            0,
            |_| panic!("stale compiler"),
            |_| panic!("stale importer")
        ));
        assert_eq!(state.doc, old);
        assert_eq!(state.history.past.len(), history);
    }
}

#[test]
fn generated_sdf_cannot_author_a_tile_or_example() {
    for action in [
        CatalogAction::AddFill,
        CatalogAction::ApplyEffect,
        CatalogAction::UseExample,
    ] {
        let mut state = scratch(Context::Empty);
        let before = state.doc.clone();
        let request = apply(&mut state, action);
        let example = request
            .plan()
            .unwrap()
            .example_url
            .map(|_| fixture_example().to_string());
        assert!(finish_source(
            &mut state,
            request,
            Ok(Assets {
                glsl: GLSL.replace("@backdrop", "@sdf"),
                example,
            }),
            0,
            |_| panic!("generated SDF must be gated before the host validator"),
            |_| panic!("generated SDF must be gated before example insertion"),
        ));
        assert_eq!(state.doc, before);
        assert!(state.history.past.is_empty());
        assert!(gallery_open(&state));
        assert_eq!(
            state.editor_ui.editor_toast.as_ref().unwrap().i18n_key,
            "shaderCatalog.failed"
        );
    }
}

#[test]
fn failures_keep_original_shader_and_never_insert_example_dependencies() {
    let mut state = scratch(Context::Targeted);
    let node = &mut state.active_children_mut()[0];
    let PenEffect::Shader(body) = &mut fills::node_effects_mut(node).unwrap()[1] else {
        unreachable!();
    };
    body.pen_shader = Some(PenShaderSource {
        url: "old.glsl".into(),
        glsl: Some(GLSL.into()),
    });
    inner_shadow::open(&mut state, 1);
    open_gallery(&mut state, true);
    let before = state.doc.clone();
    let request = apply(&mut state, CatalogAction::ApplyEffect);
    assert!(finish_source(
        &mut state,
        request,
        assets(None),
        2_000,
        |_| Err("Skia rejected it.".into()),
        |_| unreachable!()
    ));
    assert_eq!(state.doc, before);
    assert!(state.history.past.is_empty());
    assert!(gallery_open(&state));
    assert_eq!(inner_shadow::index(&state), Some(1));

    let request = apply(&mut state, CatalogAction::ApplyEffect);
    // A blank optional sampler is legitimate; an authored colour in a
    // sampler slot is not an image and must not turn into an empty child.
    let bad =
        "uniform sampler2D u_paper; void main(){ gl_FragColor = texture2D(u_paper, vec2(1.0)); }";
    assert!(finish_source(
        &mut state,
        request,
        Ok(Assets {
            glsl: bad.into(),
            example: None
        }),
        2_000,
        |_| panic!("an invalid authored sampler must be refused before compilation"),
        |_| unreachable!(),
    ));
    assert_eq!(state.doc, before);

    let mut state = scratch(Context::Empty);
    let request = apply(&mut state, CatalogAction::UseExample);
    let mut artifact = fixture_example();
    artifact[1]["children"][6]["fill"][0]["url"] = json!("https://outside.test/payload.glsl");
    assert!(finish(
        &mut state,
        request,
        assets(Some(artifact.to_string()))
    ));
    assert_eq!(state.active_children().len(), 1);
    assert!(state.history.past.is_empty());
    assert!(gallery_open(&state));

    let index = catalog::families()
        .unwrap()
        .iter()
        .flat_map(|family| &family.tiles)
        .position(|tile| tile.has_bitmaps)
        .unwrap();
    assert!(activate(
        &mut state,
        index,
        CatalogAction::AddFill,
        Some(CENTER)
    ));
    let request = take_source_request(&mut state).unwrap();
    assert!(request.plan().is_err());
}
