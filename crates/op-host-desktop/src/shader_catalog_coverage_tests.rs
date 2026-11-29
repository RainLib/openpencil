//! Offline inventory against the same translator and native authoring broker
//! used by the shipping gallery. Inputs are fetched separately for this test.

use std::{collections::BTreeMap, env, fs, path::Path};

use op_editor_core::{pen_glsl, pen_shader_catalog, AssetCenterTab, Point2D};
use serde_json::{json, Value};

use super::{catalog, finish_in_state, Assets, EditorState};
use catalog::CatalogAction as Action;

fn name(url: &str) -> &str {
    url.rsplit('/').next().expect("catalogue URL filename")
}

fn source_report(source: &str, out: &Path, label: &str) -> Value {
    let program = match pen_glsl::compile(source) {
        Ok(program) => program,
        Err(error) => return json!({"stage":"lowering", "line":error.line, "reason":error.message}),
    };
    fs::write(out.join(format!("{label}.sksl")), &program.sksl).unwrap();
    match skia_safe::RuntimeEffect::make_for_shader(&program.sksl, None) {
        Ok(_) => json!({"stage":"skia accepted", "parameters":program.parameters.len()}),
        Err(error) => json!({
            "stage":"skia", "reason":error.lines().find(|line| line.trim_start().starts_with("error:"))
                .unwrap_or("Skia rejected the translated program").chars().take(240).collect::<String>(),
        }),
    }
}

fn run_action(index: usize, action: Action, source: &str, example: &str) -> Value {
    let doc = serde_json::from_value(json!({
        "version":"1.0", "children":[{"type":"rectangle", "id":"unchanged", "width":64, "height":64}],
    }))
    .unwrap();
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.open_goodies(0);
    state
        .editor_ui
        .scene_template_center
        .select_tab(AssetCenterTab::Shaders);
    let before = state.doc.clone();
    assert!(catalog::activate(
        &mut state,
        index,
        action,
        Some(Point2D::ZERO)
    ));
    let request = catalog::take_source_request(&mut state).unwrap();
    let plan = request.plan();
    let assets = plan.as_ref().map(|plan| Assets {
        glsl: source.into(),
        example: plan.example_url.as_ref().map(|_| example.into()),
    });
    assert!(finish_in_state(
        &mut state,
        request,
        assets.map_err(Clone::clone),
        100
    ));
    if state.doc == before {
        assert!(state.editor_ui.scene_template_center.open);
        let toast = state
            .editor_ui
            .editor_toast
            .as_ref()
            .expect("action diagnostic");
        let reason = toast.args.iter().find(|(key, _)| key == "reason").unwrap();
        return json!({"stage":if plan.is_ok() {"authoring"} else {"plan"}, "reason":reason.1});
    }
    assert!(!state.editor_ui.scene_template_center.open);
    assert_eq!(state.active_children().len(), 2);
    assert!(state
        .active_children()
        .iter()
        .any(|node| node == &before.children[0]));
    assert!(state.selected_node().is_some());
    json!({"stage":"authored"})
}

#[test]
#[ignore = "requires the reviewed public catalogue capture, not stored in the repository"]
fn r219_catalogue_coverage() {
    let src = env::var_os("OPENPENCIL_CATALOG_AUDIT_SRC").expect("captured assets directory");
    let out = env::var_os("OPENPENCIL_CATALOG_AUDIT_OUT").expect("empty audit output directory");
    let src = Path::new(&src);
    let out = Path::new(&out);
    let translated = out.join("translated");
    fs::create_dir_all(&translated).unwrap();
    let mut programs = BTreeMap::new();
    let mut examples = BTreeMap::new();
    let mut cards = Vec::new();
    for (family_index, family) in pen_shader_catalog::families().unwrap().iter().enumerate() {
        for (offset, tile) in family.tiles.iter().enumerate() {
            let index = family_index * 5 + offset;
            let glsl_path = tile.source_url();
            let example_path = tile.example_url();
            let glsl_name = name(&glsl_path);
            let example_name = name(&example_path);
            let (glsl, _) = programs.entry(glsl_name.to_owned()).or_insert_with(|| {
                let source = fs::read_to_string(src.join("assets").join(glsl_name)).unwrap();
                let result = source_report(&source, &translated, glsl_name);
                (source, result)
            });
            let example = examples.entry(example_name.to_owned()).or_insert_with(|| {
                fs::read_to_string(src.join("examples").join(example_name)).unwrap()
            });
            cards.push(json!({
                "index":index, "family":family.family, "variant":tile.variant,
                "source":glsl_name, "example":example_name,
                "fill":run_action(index, Action::AddFill, glsl, example),
                "effect":run_action(index, Action::ApplyEffect, glsl, example),
                "editable":run_action(index, Action::UseExample, glsl, example),
            }));
        }
    }
    assert_eq!(
        (programs.len(), examples.len(), cards.len()),
        (102, 75, 375)
    );
    let programs: BTreeMap<_, _> = programs
        .into_iter()
        .map(|(name, (_, report))| (name, report))
        .collect();
    fs::write(
        out.join("native.json"),
        serde_json::to_vec_pretty(&json!({"programs":programs, "cards":cards})).unwrap(),
    )
    .unwrap();
}
