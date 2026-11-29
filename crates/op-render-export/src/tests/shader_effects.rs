use super::{decode_rgba, pixel_at};
use crate::{render_node_raster_bytes, render_page_raster_bytes, RasterFormat};
use jian_ops_schema::style::{PenEffect, ShaderEffectBody};
use op_editor_core::{EditorCommand, EditorState, NodeId};
use op_pen_loader::{editor_state_to_layout_scene, load_canonical, EditorMeta};

const STACK: &str = "layer-blur-sample";

fn open(source: &str) -> EditorState {
    EditorState::from_document(load_canonical(source).expect("reopen authored .op").value)
}

fn sample() -> EditorState {
    open(include_str!(
        "../../tests/fixtures/pen-dev-shader-effects.op"
    ))
}

fn render(state: &EditorState) -> (i32, i32, Vec<u8>) {
    let scene = editor_state_to_layout_scene(state);
    decode_rgba(
        &render_page_raster_bytes(scene.active_page().unwrap(), RasterFormat::Png, 1.0).unwrap(),
    )
}

fn differences(a: &(i32, i32, Vec<u8>), b: &(i32, i32, Vec<u8>), area: [i32; 4]) -> usize {
    let [left, top, right, bottom] = area;
    (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            pixel_at(a, x, y)
                .iter()
                .zip(pixel_at(b, x, y))
                .any(|(a, b)| a.abs_diff(b) > 12)
        })
        .count()
}

#[test]
fn shader_sources_and_order_survive_editing_reopen_and_png_export() {
    let mut state = sample();
    let ascii_first = render(&state);
    assert_eq!((ascii_first.0, ascii_first.1), (640, 400));
    assert_eq!(
        pixel_at(&ascii_first, 82, 336),
        [64, 255, 32, 255],
        "previous fill is not backdrop"
    );
    assert_eq!(
        pixel_at(&ascii_first, 183, 337),
        [245, 40, 20, 255],
        "external image left"
    );
    assert_eq!(
        pixel_at(&ascii_first, 254, 337),
        [30, 180, 246, 255],
        "external image right"
    );
    assert_eq!(
        pixel_at(&ascii_first, 560, 50),
        [247, 163, 74, 255],
        "existing root mask"
    );
    assert_eq!(
        pixel_at(&ascii_first, 514, 50),
        [16, 21, 34, 255],
        "outside the mask"
    );

    state.set_single_selection(NodeId::new(STACK));
    assert!(state.move_selected_effect(0, 1));
    let dispersion_first = render(&state);
    let changed = differences(&ascii_first, &dispersion_first, [32, 150, 277, 246]);
    assert!(
        changed > 1200,
        "only {changed} frame pixels changed when reversing order"
    );
    assert!(state.undo());
    assert_eq!(render(&state), ascii_first);
    assert!(state.redo());
    assert_eq!(render(&state), dispersion_first);

    let mut bytes = Vec::new();
    jian_ops_schema::image_table::write_document_with_extension(
        &mut bytes,
        &state.doc,
        &jian_ops_schema::image_thumbs::capture_snapshot(),
        "editorMeta",
        &EditorMeta::default(),
    )
    .unwrap();
    let mut reopened = open(std::str::from_utf8(&bytes).unwrap());
    assert_eq!(render(&reopened), dispersion_first);
    let scene = editor_state_to_layout_scene(&reopened);
    let exported = render_node_raster_bytes(&scene, STACK, RasterFormat::Png, 2.0).unwrap();
    assert!(decode_rgba(&exported)
        .2
        .chunks_exact(4)
        .any(|pixel| pixel[0] > 180));

    reopened.set_single_selection(NodeId::new(STACK));
    assert!(reopened.set_selected_effect_visible(1, false));
    assert_ne!(render(&reopened), dispersion_first);
    assert!(reopened.remove_selected_effect(1));
    assert!(reopened.add_selected_shader_effect("shader_ascii"));
    assert_eq!(render(&reopened), dispersion_first);
}

#[test]
fn moving_editable_background_updates_glass_and_group_transform_moves_filtered_children() {
    let mut state = sample();
    assert_eq!(
        editor_state_to_layout_scene(&state)
            .node_at_doc_point(op_editor_ui::Point2D::new(330.0, 264.0), 1.0)
            .as_deref(),
        Some("backdrop-vector"),
        "the SVG keeps exact editable anchors for canvas dragging",
    );
    let before = render(&state);
    state.set_single_selection(NodeId::new("backdrop-label"));
    assert!(state.translate_selected(32.0, -28.0));
    let moved_text = render(&state);
    assert!(
        differences(&before, &moved_text, [372, 194, 550, 278]) > 120,
        "glass did not update for moved text"
    );
    state.set_single_selection(NodeId::new("backdrop-vector"));
    assert!(state.translate_selected(20.0, 30.0));
    let moved_vector = render(&state);
    assert!(
        differences(&moved_text, &moved_vector, [380, 178, 555, 264]) > 500,
        "glass did not update for moved vector"
    );
    assert_eq!(
        pixel_at(&before, 355, 169),
        pixel_at(&moved_text, 355, 169),
        "the rounded corner does not sample the backdrop"
    );

    state.set_single_selection(NodeId::new(STACK));
    state.set_selected_rotation(0.18);
    let rotated = render(&state);
    assert!(differences(&moved_vector, &rotated, [32, 150, 277, 246]) > 1800);
    let scene = editor_state_to_layout_scene(&state);
    let page = scene.active_page().unwrap();
    let filtered = page.find(STACK).unwrap();
    assert!(filtered.rotation.abs() > 0.17 && filtered.find("stack-vector").is_some());
}

#[test]
fn bad_or_missing_child_stage_is_pass_through_and_saved_stages_are_not_lost() {
    let mut state = sample();
    let baseline = render(&state);
    let frame = state.doc.pages.as_mut().unwrap()[0]
        .children
        .iter_mut()
        .find_map(|n| match n {
            jian_ops_schema::node::PenNode::Frame(f) if f.base.id == "effect-board" => Some(f),
            _ => None,
        })
        .unwrap();
    let stack = frame
        .children
        .as_mut()
        .unwrap()
        .iter_mut()
        .find_map(|n| match n {
            jian_ops_schema::node::PenNode::Frame(f) if f.base.id == STACK => Some(f),
            _ => None,
        })
        .unwrap();
    stack.container.effects.as_mut().unwrap().splice(
        1..1,
        [
            PenEffect::Shader(ShaderEffectBody {
                pen_shader: None,
                visible: None,
                preset: None,
                sksl: Some("not a SkSL program".into()),
                uniforms: None,
            }),
            PenEffect::Shader(ShaderEffectBody {
                pen_shader: None,
                visible: None,
                preset: None,
                sksl: Some(
                    "uniform shader tex; half4 main(float2 p) { return tex.eval(p); }".into(),
                ),
                uniforms: None,
            }),
        ],
    );
    assert_eq!(render(&state), baseline);
    assert!(!state.apply(EditorCommand::MoveNodeEffect {
        node_id: NodeId::new(STACK),
        from: 99,
        to: 0
    }));
}

#[test]
fn backdrop_inside_pixel_mask_reads_that_run_not_the_page_under_it() {
    let state = open(
        r##"{
      "version":"1.1","children":[{"type":"frame","id":"board","width":112,"height":80,"layout":"none",
       "fill":[{"type":"solid","color":"#00FF00"}],"children":[
        {"type":"rectangle","id":"glass","width":100,"height":72,"effects":[{
          "type":"shader","sksl":"uniform shader tex; half4 main(float2 p) { return tex.eval(p - float2(20, 0)); }",
          "uniforms":{"tex":{"source":"backdrop"}}}]},
        {"type":"rectangle","id":"local","width":40,"height":72,"fill":[{"type":"solid","color":"#FF0000"}]},
        {"type":"rectangle","id":"mask","maskType":"alpha","width":55,"height":75,"fill":[{"type":"solid","color":"#FFFFFF"}]}
       ]}]}"##,
    );
    let image = render(&state);
    assert_eq!(
        pixel_at(&image, 50, 35),
        [255, 0, 0, 255],
        "sample sees preceding pixels of the mask run"
    );
    assert_eq!(
        pixel_at(&image, 60, 35),
        [0, 255, 0, 255],
        "mask clips the filtered run before compositing"
    );
}

#[test]
fn mixed_blur_stages_keep_their_positions_and_svg_reports_unsupported_effects() {
    let mut state = open(
        r##"{
      "version":"1.1","children":[{"type":"rectangle","id":"shape","x":20,"y":20,"width":60,"height":40,
       "fill":[{"type":"solid","color":"#2200FF"}], "effects":[
        {"type":"blur","radius":12},
        {"type":"shader","sksl":"uniform shader tex; half4 main(float2 p) { return tex.eval(p).a > 0.5 ? half4(1) : half4(0); }",
         "uniforms":{"tex":{"source":"object"}}},
        {"type":"blur","radius":4}
       ]}]}"##,
    );
    let scene = editor_state_to_layout_scene(&state);
    let plan = &scene
        .active_page()
        .unwrap()
        .find("shape")
        .unwrap()
        .effect_stack;
    assert_eq!(plan.len(), 3, "both blurs survive in the same ordered plan");
    assert!(crate::render_svg_bytes(&scene)
        .unwrap_err()
        .to_string()
        .contains("export as PNG"));
    let before = render(&state);
    state.set_single_selection(NodeId::new("shape"));
    assert!(state.move_selected_effect(1, 0));
    let after = render(&state);
    assert_eq!((before.0, before.1), (after.0, after.1));
    assert!(differences(&before, &after, [0, 0, before.0, before.1]) > 200);
}
