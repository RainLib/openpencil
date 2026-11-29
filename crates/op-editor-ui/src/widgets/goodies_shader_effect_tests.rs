use super::*;
use crate::widgets::scene_template_panel::{goodies_accessibility, goodies_keyboard};
use crate::widgets::{
    host_overlay_geometry::scene_template_panel_rect, press_flow,
    test_capture_backend::CaptureBackend, TopBarHit,
};
use op_editor_core::{AssetCenterTab, EditorCommand, PenNodeExt};

const WIDE: (f32, f32) = (1298.0, 1029.0);
const NARROW: (f32, f32) = (760.0, 760.0);

fn witness() -> EditorState {
    let doc = serde_json::from_str(include_str!(
        "../../../../docs/testing/r144-goodies-effect-reference/witness.op"
    ))
    .unwrap();
    let mut state = EditorState::from_document(doc);
    state.set_single_selection(NodeId::new("r144-frame"));
    state
}

fn gallery(state: &mut EditorState, (w, h): (f32, f32)) -> Rect {
    state.sync_inspector_viewport(w);
    press_flow::apply_shared_top_bar_hit(state, TopBarHit::OpenAssetCenter, 1);
    goodies_keyboard::activate(state, Focus::Tab(AssetCenterTab::Shaders), (w, h), 200);
    goodies_keyboard::activate(
        state,
        Focus::Category(op_editor_core::editor_ui_state::AssetShaderCategory::Texture),
        (w, h),
        200,
    );
    scene_template_panel_rect(state, w, h).unwrap()
}

fn tree(state: &EditorState, (w, h): (f32, f32)) -> accesskit::TreeUpdate {
    let mut update = accesskit::TreeUpdate {
        nodes: vec![(
            accesskit::NodeId(1),
            accesskit::Node::new(accesskit::Role::Window),
        )],
        tree: None,
        tree_id: accesskit::TreeId::ROOT,
        focus: accesskit::NodeId(1),
    };
    goodies_accessibility::extend(
        &mut update,
        state,
        Rect::xywh(w - 112.0, 12.0, 28.0, 28.0),
        w,
        h,
    );
    update
}

fn is_accessible(state: &EditorState, viewport: (f32, f32), name: &str) -> bool {
    tree(state, viewport)
        .nodes
        .iter()
        .any(|(_, button)| button.label() == Some(name))
}

fn hit(state: &EditorState, panel: Rect, point: Point2D) -> Option<SceneTemplateHit> {
    SceneTemplatePanel::for_editor(state)
        .unwrap()
        .hit_test(panel, point)
}

#[test]
fn ascii_stack_is_nested_clip_aware_and_only_owns_revealed_rows() {
    for (viewport, width, row_h) in [(WIDE, 277.5, 20.0), (NARROW, 154.203, 16.0)] {
        let mut state = witness();
        let panel = gallery(&mut state, viewport);
        let view = SceneTemplatePanel::for_editor(&state).unwrap();
        let layout = view.shader_layout(panel);
        let preview = layout.ascii_preview().unwrap();
        let menu = Menu::new(&state, preview, panel.size.x);
        assert!((preview.size.x - width).abs() < 0.002);
        assert!((menu.bounds.size.x - (width - 8.0)).abs() < 0.002);
        assert_eq!(menu.bounds.size.y, 8.0 + row_h * 2.0 + 2.0);
        assert!(
            (menu.bounds.origin.y + menu.bounds.size.y - (preview.origin.y + preview.size.y - 4.0))
                .abs()
                < 0.001
        );
        let rows: Vec<_> = menu.controls().collect();
        assert_eq!(
            rows.iter().map(|(focus, _)| *focus).collect::<Vec<_>>(),
            [Focus::AsciiExample, Focus::AsciiEffect]
        );
        assert_eq!(rows[0].1.origin.x - preview.origin.x, 8.0);
        assert_eq!(rows[1].1.origin.y - rows[0].1.origin.y, row_h + 2.0);
        let point = rows[1].1.origin + rows[1].1.size * 0.5;
        assert_eq!(
            hit(&state, panel, point),
            Some(SceneTemplateHit::FocusAsciiPreview)
        );
        assert!(!is_accessible(
            &state,
            viewport,
            "Apply Shader Effect · ASCII"
        ));
        let token = view.hover_at(panel, point);
        state.editor_ui.scene_template_center.hover = token;
        assert_eq!(
            hit(&state, panel, point),
            Some(SceneTemplateHit::ApplyAsciiEffect)
        );
        assert!(is_accessible(
            &state,
            viewport,
            "Apply Shader Effect · ASCII"
        ));
        state.editor_ui.scene_template_center.hover = None;
        assert_eq!(
            hit(&state, panel, point),
            Some(SceneTemplateHit::FocusAsciiPreview)
        );
        assert!(!is_accessible(
            &state,
            viewport,
            "Apply Shader Effect · ASCII"
        ));

        let key = |state: &mut EditorState, key| {
            goodies_keyboard::route(
                state,
                key,
                (false, false, false),
                viewport.0,
                viewport.1,
                205,
            )
        };
        let baseline = state.doc.clone();
        for target in [
            Focus::AddShader(3),
            Focus::AsciiPreview,
            Focus::AsciiExample,
            Focus::AsciiEffect,
        ] {
            assert_eq!(key(&mut state, "Tab"), Some(true));
            assert_eq!(state.editor_ui.scene_template_center.chrome_focus, target);
        }
        assert!(is_accessible(
            &state,
            viewport,
            "Apply Shader Effect · ASCII"
        ));
        assert_eq!(tree(&state, viewport).focus.0, 42_142);
        assert_eq!(key(&mut state, "Escape"), Some(true));
        assert!(!state.editor_ui.scene_template_center.open);
        assert_eq!(state.doc, baseline);
        assert_eq!(state.selection.anchor.as_str(), "r144-frame");
        assert!(!state.history.can_undo());
    }
}

fn expected_effect(state: &EditorState, target: &str) -> serde_json::Value {
    let mut expected = serde_json::to_value(&state.doc).unwrap();
    let frame = &mut expected["pages"][0]["children"][0];
    let target = if target == "r144-frame" {
        frame
    } else {
        &mut frame["children"][0]
    };
    let effect = serde_json::json!({"type": "shader", "preset": "ascii"});
    if let Some(effects) = target["effects"].as_array_mut() {
        effects.push(effect);
    } else {
        target["effects"] = serde_json::json!([effect]);
    }
    expected
}

#[test]
fn pointer_and_keyboard_apply_only_the_selected_effect_stack_and_undo_once() {
    for (id, viewport) in [("r144-frame", WIDE), ("r144-text", NARROW)] {
        let mut state = witness();
        state.set_single_selection(NodeId::new(id));
        let before = state.doc.clone();
        let expected = expected_effect(&state, id);
        let selected = state.selection.clone();
        let panel = gallery(&mut state, viewport);
        if id == "r144-frame" {
            let view = SceneTemplatePanel::for_editor(&state).unwrap();
            let preview = view.shader_layout(panel).ascii_preview().unwrap();
            let (_, row) = Menu::new(&state, preview, panel.size.x)
                .controls()
                .last()
                .unwrap();
            let p = row.origin + row.size * 0.5;
            let hover = view.hover_at(panel, p);
            state.editor_ui.scene_template_center.hover = hover;
            assert_eq!(
                press_flow::press_scene_template_center(&mut state, panel, p, viewport, 210),
                Some(true)
            );
        } else {
            goodies_keyboard::set_focus(&mut state, Focus::AsciiEffect, panel);
            assert_eq!(
                goodies_keyboard::route(
                    &mut state,
                    "Enter",
                    (false, false, false),
                    viewport.0,
                    viewport.1,
                    210,
                ),
                Some(true)
            );
        }
        assert!(!state.editor_ui.scene_template_center.open);
        assert_eq!(state.selection, selected);
        assert_eq!(serde_json::to_value(&state.doc).unwrap(), expected);
        let rendered = op_pen_loader::editor_state_to_layout_scene(&state);
        let node = rendered.active_page().unwrap().find(id).unwrap();
        assert!(node.uses_shader_textures);
        assert!(!node.needs_shader_backdrop);
        assert!(
            matches!(node.effect_stack.last(), Some(crate::layout_scene::SceneEffectStage::Shader(shader))
            if shader.textures.iter().any(|t| matches!(t.input, jian_ops_schema::style::ShaderTexture::Object)))
        );
        assert!(state.apply(EditorCommand::Undo));
        assert_eq!(state.selection, selected);
        assert_eq!(state.doc, before);
        assert!(!state.history.can_undo());
        assert!(state.apply(EditorCommand::Redo));
        assert_eq!(serde_json::to_value(&state.doc).unwrap(), expected);
        assert_eq!(state.selection, selected);
    }
}

#[test]
fn tube_button_routes_only_to_a_live_scoped_shader_effect() {
    use goodies_shaders::TUBE;
    use op_editor_core::editor_ui_state::AssetShaderCategory;
    use op_editor_core::inner_shadow::{self as model, ShaderSample, ShaderSourceKind};
    let mut state = witness();
    let panel = gallery(&mut state, WIDE);
    let switch = |state: &mut EditorState| {
        goodies_keyboard::activate(
            state,
            Focus::Category(AssetShaderCategory::Motion),
            WIDE,
            210,
        )
    };
    assert!(switch(&mut state));
    assert!(SceneTemplatePanel::for_editor(&state)
        .unwrap()
        .shader_layout(panel)
        .action_rect(TUBE)
        .is_none());
    assert!(model::add_shader(&mut state));
    state.editor_ui.scene_template_center.shader_effect_scope =
        model::ShaderGalleryScope::capture(&state);
    assert!(goodies_keyboard::set_focus(
        &mut state,
        Focus::AddShader(TUBE),
        panel
    ));
    let layout = SceneTemplatePanel::for_editor(&state)
        .unwrap()
        .shader_layout(panel);
    let preview = layout
        .cards
        .iter()
        .find(|c| c.index == TUBE)
        .unwrap()
        .previews[0];
    let button = layout.action_rect(TUBE).unwrap();
    assert_ne!(
        hit(&state, panel, preview.origin + Point2D::new(10.0, 4.0)),
        Some(SceneTemplateHit::ActivateShader(TUBE))
    );
    assert!(is_accessible(
        &state,
        WIDE,
        "Apply Shader Effect · Tube — Real usage scene"
    ));
    let pointer = button.origin + button.size * 0.5;
    assert_eq!(
        hit(&state, panel, pointer),
        Some(SceneTemplateHit::ActivateShader(TUBE))
    );
    let before = state.doc.clone();
    assert_eq!(
        press_flow::press_scene_template_center(&mut state, panel, pointer, WIDE, 210),
        Some(true)
    );
    assert!(state.editor_ui.scene_template_center.open);
    assert_eq!(state.doc, before);
    let request = model::take_shader_source_request(&mut state).unwrap();
    assert!(matches!(
        request.kind,
        ShaderSourceKind::Sample(ShaderSample::TubeRealUsage)
    ));
    state.set_single_selection(NodeId::new("r144-text"));
    assert!(!request.is_current(&state));
}

#[test]
fn unsupported_selection_never_falls_back_to_fill_or_mutates_the_anchor() {
    for target in [
        "mixed",
        "hidden",
        "child-of-locked",
        "r144-vector",
        "missing",
    ] {
        let mut state = witness();
        match target {
            "mixed" => state.toggle_selection(NodeId::new("r144-text")),
            "hidden" | "child-of-locked" => {
                let frame = &mut state.doc.pages.as_mut().unwrap()[0].children[0];
                if target == "hidden" {
                    frame.base_mut().visible = Some(false);
                } else {
                    frame.base_mut().locked = Some(true);
                    state.set_single_selection(NodeId::new("r144-text"));
                }
            }
            _ => state.set_single_selection(NodeId::new(target)),
        }
        let before = state.doc.clone();
        let selection = state.selection.clone();
        gallery(&mut state, WIDE);
        assert!(!is_accessible(&state, WIDE, "Apply Shader Effect · ASCII"));
        assert!(!goodies_keyboard::activate(
            &mut state,
            Focus::AsciiEffect,
            WIDE,
            210
        ));
        assert_eq!(state.doc, before);
        assert_eq!(state.selection, selection);
        assert!(!state.history.can_undo());
        assert!(state.editor_ui.scene_template_center.open);
    }
}

#[test]
fn example_inserts_editable_object_sample_and_keeps_original_frame() {
    let mut state = witness();
    let before = state.doc.clone();
    let panel = gallery(&mut state, WIDE);
    goodies_keyboard::set_focus(&mut state, Focus::AsciiExample, panel);
    assert!(goodies_keyboard::activate(
        &mut state,
        Focus::AsciiExample,
        WIDE,
        210
    ));
    assert_eq!(
        &state.active_children()[..1],
        &before.pages.as_ref().unwrap()[0].children[..]
    );
    let sample = state.selected_node().unwrap();
    assert_eq!(sample.children_ref().unwrap().len(), 3);
    assert!(
        matches!(op_editor_core::node_effects(sample), [jian_ops_schema::style::PenEffect::Shader(s)]
        if s.preset.as_deref() == Some("ascii"))
    );
    assert!(state.apply(EditorCommand::Undo));
    assert_eq!(state.doc, before);
    assert!(!state.history.can_undo());
}

#[test]
fn visible_stack_is_painted_and_ascii_display_moves_map_to_render_indices() {
    let mut state = witness();
    let panel = gallery(&mut state, WIDE);
    let paint = |state: &EditorState| {
        let view = SceneTemplatePanel::for_editor(state).unwrap();
        let mut backend = CaptureBackend::default();
        view.paint_shader_gallery(
            &mut PaintCx {
                backend: &mut backend,
            },
            panel,
        );
        backend
            .texts
            .into_iter()
            .filter(|(label, _)| label == "Apply Shader Effect")
            .count()
    };
    assert_eq!(paint(&state), 0);
    goodies_keyboard::set_focus(&mut state, Focus::AsciiEffect, panel);
    assert_eq!(paint(&state), 1);
    assert!(apply(&mut state));
    let snapshot = crate::widgets::property_panel::NodeSnapshot::from_node(
        state.selected_node().unwrap(),
        true,
    );
    let effects = &snapshot.effects;
    let actual = crate::widgets::property_panel_effects::display_effects(effects)
        .map(|(i, e)| (i, e.kind))
        .collect::<Vec<_>>();
    use crate::widgets::property_panel::EffectKind as Kind;
    assert_eq!(actual, [(1, Kind::ShaderAscii), (0, Kind::Shadow)]);
    assert_eq!(
        crate::widgets::property_panel_effects::effect_display_moves(effects, 1),
        [None, Some(0)]
    );
}
