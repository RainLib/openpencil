use super::{goodies_keyboard, goodies_shaders, SceneTemplateHit, SceneTemplatePanel};
use crate::shader_clock;
use crate::widgets::host_overlay_geometry::scene_template_panel_rect;
use crate::widgets::test_capture_backend::CaptureBackend;
use crate::widgets::{press_flow, PaintCx, TopBarHit};
use crate::{Point2D, Rect};
use jian_ops_schema::{node::PenNode, style::PenFill};
use op_editor_core::{
    editor_ui_state::{AssetCenterFocus as Focus, AssetCenterTab as Tab, AssetShaderCategory},
    EditorCommand, EditorState, NodeId, PenNodeExt, Viewport,
};

const WIDE: (f32, f32) = (1298.0, 1029.0);
const NARROW: (f32, f32) = (562.0, 720.0);

fn state() -> EditorState {
    let mut editor = EditorState::new();
    editor.doc = serde_json::from_value(serde_json::json!({
        "version": "1.0",
        "children": [{
            "id": "sample", "type": "rectangle", "name": "Shader target",
            "width": 300, "height": 240, "x": 40, "y": 40,
            "fill": [
                {"type":"solid", "color": "#FFFFFF", "opacity": 0.8},
                {"type":"solid", "color": "#880011"}
            ]
        }]
    }))
    .unwrap();
    editor.apply(EditorCommand::SetSelection {
        node_id: NodeId::new("sample"),
    });
    editor
}

fn gallery(editor: &mut EditorState, w: f32, h: f32) -> Rect {
    press_flow::apply_shared_top_bar_hit(editor, TopBarHit::OpenAssetCenter, 1000);
    scene_template_panel_rect(editor, w, h).unwrap()
}

fn fills(editor: &EditorState) -> Vec<PenFill> {
    op_editor_core::fills::node_fills(editor.selected_node().unwrap())
        .unwrap()
        .clone()
}

#[test]
fn frame_and_alpha_match_g01_and_shrink_without_scaling() {
    let mut editor = state();
    let panel = gallery(&mut editor, WIDE.0, WIDE.1);
    assert_eq!(panel, Rect::xywh(16.0, 66.0, 1266.0, 897.0));
    for (time, expected) in [(1_000, 0.0), (1_075, 0.8024), (1_150, 1.0)] {
        let view = SceneTemplatePanel::for_editor_at(&editor, time).unwrap();
        assert!((view.entrance_alpha() - expected).abs() < 0.001);
        assert_eq!(
            scene_template_panel_rect(&editor, WIDE.0, WIDE.1),
            Some(panel)
        );
    }
    editor.editor_ui.reduced_motion = true;
    assert_eq!(
        SceneTemplatePanel::for_editor_at(&editor, 1_001)
            .unwrap()
            .entrance_alpha(),
        1.0
    );
    assert!(editor.editor_ui.escape_scene_template_center());
    assert!(scene_template_panel_rect(&editor, WIDE.0, WIDE.1).is_none());
}

#[test]
fn direct_escape_retains_trigger_and_tab_navigation_returns_to_root() {
    let mut editor = state();
    gallery(&mut editor, WIDE.0, WIDE.1);
    let key = |state: &mut EditorState, value| {
        goodies_keyboard::route(state, value, (false, false, false), WIDE.0, WIDE.1, 1_151)
    };
    assert!(!editor.editor_ui.scene_template_center.input_active());
    assert_eq!(key(&mut editor, "Escape"), Some(true));
    assert_eq!(
        editor.editor_ui.scene_template_center.chrome_focus,
        Focus::Trigger
    );
    gallery(&mut editor, WIDE.0, WIDE.1);
    assert_eq!(key(&mut editor, "Tab"), Some(true));
    assert_eq!(
        editor.editor_ui.scene_template_center.chrome_focus,
        Focus::Tab(Tab::Templates)
    );
    assert_eq!(key(&mut editor, "ArrowLeft"), Some(true));
    assert_eq!(editor.editor_ui.scene_template_center.tab, Tab::Shaders);
    assert_eq!(key(&mut editor, "Delete"), Some(true));
    assert_eq!(editor.selection_count(), 1);
    assert_eq!(key(&mut editor, "Escape"), Some(true));
    assert_eq!(
        editor.editor_ui.scene_template_center.chrome_focus,
        Focus::Editor
    );
}

#[test]
fn narrow_gallery_clips_the_painted_hit_regions_and_scroll_reveals_focus() {
    let mut editor = state();
    let panel = gallery(&mut editor, NARROW.0, NARROW.1);
    goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), NARROW, 1_100);
    let view = SceneTemplatePanel::for_editor(&editor).unwrap();
    let layout = view.shader_layout(panel);
    assert_eq!(layout.cards.len(), 5);
    assert_eq!(
        layout.cards[0].previews[0].origin.x,
        layout.cards[1].previews[0].origin.x
    );
    let hidden_action = layout.cards[3].action();
    assert!(!goodies_shaders::intersects(hidden_action, layout.viewport));
    assert!(layout
        .preview_at(layout.cards[3].previews[2].origin + Point2D::new(2.0, 2.0))
        .is_none());
    assert!(layout.max_scroll > 0.0);
    assert!(view
        .hit_test(panel, hidden_action.origin + Point2D::new(2.0, 2.0))
        .is_none());
    goodies_keyboard::set_focus(&mut editor, Focus::AddShader(3), panel);
    let layout = SceneTemplatePanel::for_editor(&editor)
        .unwrap()
        .shader_layout(panel);
    assert!(goodies_shaders::intersects(
        layout.cards[3].action(),
        layout.viewport
    ));
    goodies_keyboard::activate(
        &mut editor,
        Focus::Category(AssetShaderCategory::Material),
        NARROW,
        1_130,
    );
    let layout = SceneTemplatePanel::for_editor(&editor)
        .unwrap()
        .shader_layout(panel);
    assert_eq!(layout.offset, 0.0);
    assert_eq!(layout.cards.len(), 1);
    assert_eq!(layout.cards[0].index, 0);
}

#[test]
fn applying_adds_a_front_layer_without_replacing_old_fills_in_one_undo() {
    let mut editor = state();
    let before = fills(&editor);
    assert_eq!(before.len(), 2);
    gallery(&mut editor, WIDE.0, WIDE.1);
    goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), WIDE, 1_150);
    assert!(goodies_keyboard::activate(
        &mut editor,
        Focus::AddShader(0),
        WIDE,
        1_160
    ));
    assert!(!editor.editor_ui.scene_template_center.open);
    let after = fills(&editor);
    assert_eq!(&after[1..], before);
    assert!(
        matches!(&after[0], PenFill::Shader(body) if body.preset.as_deref() == Some("iridescent_glass"))
    );
    editor.apply(EditorCommand::Undo);
    assert_eq!(fills(&editor), before);
    editor.apply(EditorCommand::Redo);
    assert_eq!(fills(&editor), after);
    let serialized = serde_json::to_value(&editor.doc).unwrap();
    let reopened = serde_json::from_value::<jian_ops_schema::PenDocument>(serialized).unwrap();
    assert_eq!(
        op_editor_core::fills::node_fills(&reopened.children[0]).unwrap(),
        &after
    );
}

#[test]
fn a_preview_applies_its_preset_without_hover_or_extra_history() {
    for (index, sample, preset) in [
        (0, 0, "iridescent_glass"),
        (1, 1, "spark_burst"),
        (0, 2, "iridescent_glass"),
    ] {
        let mut editor = state();
        let before = fills(&editor);
        let panel = gallery(&mut editor, WIDE.0, WIDE.1);
        goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), WIDE, 1_150);
        let view = SceneTemplatePanel::for_editor(&editor).unwrap();
        let preview = view.shader_layout(panel).cards[index].previews[sample];
        // Away from the action chip at the bottom of the image.
        let image = preview.origin + preview.size * 0.25;
        assert_eq!(editor.editor_ui.scene_template_center.hover, None);
        assert_eq!(
            press_flow::press_scene_template_center(&mut editor, panel, image, WIDE, 1_175),
            Some(true)
        );
        assert!(!editor.editor_ui.scene_template_center.open);
        let after = fills(&editor);
        assert!(
            matches!(&after[0], PenFill::Shader(body) if body.preset.as_deref() == Some(preset))
        );
        assert_eq!(&after[1..], before);
        editor.apply(EditorCommand::Undo);
        assert_eq!(fills(&editor), before);
    }
}

#[test]
fn a_shader_example_inserts_once_in_the_existing_camera_and_selects_the_frame() {
    for ((w, h), center, inspector_collapsed) in [
        (WIDE, 868.0, false),
        ((548.0, 720.0), 493.0, false),
        (NARROW, 500.0, false),
        (NARROW, 500.0, true),
        ((760.0, 720.0), 599.0, false),
    ] {
        let mut editor = EditorState::new();
        editor.editor_ui.property_panel_collapsed = inspector_collapsed;
        editor.sync_inspector_viewport(w);
        editor.viewport = Viewport {
            pan_x: 109.0,
            pan_y: 90.0,
            zoom: 0.5,
        };
        let camera = editor.viewport;
        let panel = gallery(&mut editor, w, h);
        goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), (w, h), 1_150);
        let view = SceneTemplatePanel::for_editor(&editor).unwrap();
        let preview = view.shader_layout(panel).cards[0].previews[1];
        let caption = preview.origin + Point2D::new(4.0, preview.size.y + 12.0);
        assert_ne!(
            view.hover_at(panel, caption),
            Some(goodies_shaders::preview_hover(0, 1))
        );
        if panel.contains(caption) {
            assert!(matches!(
                view.hit_test(panel, caption),
                Some(SceneTemplateHit::Inside)
            ));
        }
        let image = preview.origin + preview.size * 0.25;
        assert_eq!(
            press_flow::press_scene_template_center(&mut editor, panel, image, (w, h), 1_175),
            Some(true)
        );
        assert_eq!(editor.selection_count(), 1);
        assert_eq!(editor.active_children().len(), 1);
        let frame = editor.selected_node().unwrap();
        let expected = camera.to_document(Point2D::new(center, h * 0.5));
        assert!(matches!(frame, PenNode::Frame(_)));
        assert_eq!(
            (frame.width_px(), frame.height_px()),
            (Some(512.0), Some(288.0))
        );
        assert!((frame.base().x.unwrap() - f64::from(expected.x - 256.0)).abs() < 0.001);
        assert_eq!(frame.base().y, Some(f64::from(expected.y - 144.0)));
        assert!(matches!(&fills(&editor)[0], PenFill::Shader(body)
            if body.preset.as_deref() == Some("iridescent_glass") && body.sksl.is_none()));
        assert!(!editor.editor_ui.scene_template_center.open);
        assert_eq!(
            editor.editor_ui.scene_template_center.chrome_focus,
            Focus::Editor
        );
        assert_eq!(editor.viewport, camera);
        if w < 768.0 {
            use crate::widgets::host_canvas_geometry as geometry;
            assert!(!editor.property_panel_visible());
            assert!(!crate::accessibility_regions::chrome_control_present(
                &editor, 2010, w, h
            ));
            assert!(geometry::over_canvas(&editor, center, h * 0.5, w, h));
        }
        assert_eq!(
            editor.editor_ui.property_panel_collapsed,
            inspector_collapsed
        );
        assert_eq!(editor.history.past.len(), 1);
        assert!(editor.apply(EditorCommand::Undo));
        assert!(editor.active_children().is_empty());
        assert_eq!(editor.selection_count(), 0);
        assert_eq!(editor.viewport, camera);
        assert_eq!(
            editor.editor_ui.property_panel_collapsed,
            inspector_collapsed
        );
        assert!(!editor.history.can_undo());
        assert!(editor.apply(EditorCommand::Redo));
        assert!(matches!(editor.selected_node(), Some(PenNode::Frame(_))));
    }
}

#[test]
fn a_shader_example_is_reachable_by_keyboard_and_preserves_an_empty_existing_frame() {
    let mut editor = state();
    editor.clear_selection();
    editor.doc.children.push(
        serde_json::from_value(serde_json::json!({
            "type": "frame", "id": "empty", "width": 200, "height": 100, "children": [],
        }))
        .unwrap(),
    );
    let before = editor.doc.clone();
    gallery(&mut editor, WIDE.0, WIDE.1);
    goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), WIDE, 1_150);
    let key = |state: &mut EditorState, value| {
        goodies_keyboard::route(state, value, (false, false, false), WIDE.0, WIDE.1, 1_151)
    };
    for _ in 0..5 {
        assert_eq!(key(&mut editor, "Tab"), Some(true));
    }
    assert_eq!(
        editor.editor_ui.scene_template_center.chrome_focus,
        Focus::AddShader(0)
    );
    assert_eq!(key(&mut editor, "Enter"), Some(true));
    assert_eq!(editor.active_children().len(), before.children.len() + 1);
    assert_eq!(
        &editor.active_children()[..before.children.len()],
        &before.children
    );
    assert!(matches!(editor.selected_node(), Some(PenNode::Frame(_))));
    assert!(editor.apply(EditorCommand::Undo));
    assert_eq!(editor.doc, before);
}

fn assert_selected_shader_fills(mut editor: EditorState, target_indices: &[usize]) {
    let before = editor.doc.clone();
    let selection = editor.selection.clone();
    let panel = gallery(&mut editor, WIDE.0, WIDE.1);
    goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), WIDE, 1_150);
    let view = SceneTemplatePanel::for_editor(&editor).unwrap();
    let preview = view.shader_layout(panel).cards[0].previews[1];
    let image = preview.origin + preview.size * 0.25;
    assert!(matches!(
        view.hit_test(panel, image),
        Some(SceneTemplateHit::ActivateShader(0))
    ));
    assert_eq!(
        press_flow::press_scene_template_center(&mut editor, panel, image, WIDE, 1_175),
        Some(true)
    );
    assert!(!editor.editor_ui.scene_template_center.open);
    assert_eq!(editor.selection, selection);
    assert_eq!(editor.active_children().len(), before.children.len());
    let mut expected = before.clone();
    for &index in target_indices {
        let fills = op_editor_core::fills::node_fills(&editor.active_children()[index]).unwrap();
        assert!(matches!(&fills[0], PenFill::Shader(body)
            if body.preset.as_deref() == Some("iridescent_glass") && body.sksl.is_none()));
        op_editor_core::fills::node_fills_mut(&mut expected.children[index])
            .unwrap()
            .insert(0, fills[0].clone());
    }
    assert_eq!(
        editor.doc, expected,
        "the only changes are the expected fills"
    );
    assert_eq!(editor.history.past.len(), 1);
    assert!(editor.apply(EditorCommand::Undo));
    assert_eq!(editor.doc, before);
    assert_eq!(editor.selection, selection);
    assert!(!editor.history.can_undo());
    assert!(editor.apply(EditorCommand::Redo));
    assert_eq!(editor.doc, expected);
    assert_eq!(editor.selection, selection);
}

fn second_rectangle() -> PenNode {
    serde_json::from_value(serde_json::json!({
        "type": "rectangle", "id": "second", "width": 100, "height": 60,
        "fill": [
            {"type": "solid", "color": "#123456", "opacity": 0.5},
            {"type": "solid", "color": "#903056"}
        ]
    }))
    .unwrap()
}

#[test]
fn two_selected_rectangles_receive_one_fill_each_in_one_undo_group() {
    for second_visible in [true, false] {
        let mut editor = state();
        let mut second = second_rectangle();
        second.base_mut().visible = Some(second_visible);
        editor.doc.children.push(second);
        editor.toggle_selection(NodeId::new("second"));
        assert_selected_shader_fills(editor, &[0, 1]);
    }
}

#[test]
fn a_hidden_selected_rectangle_gets_a_fill_without_changing_visibility() {
    let mut editor = state();
    editor.doc.children[0].base_mut().visible = Some(false);
    assert_selected_shader_fills(editor, &[0]);
}

#[test]
fn mixed_group_selection_only_changes_the_selected_rectangle() {
    let mut editor = state();
    editor.doc.children.push(
        serde_json::from_value(serde_json::json!({
            "type": "group", "id": "group",
            "children": [second_rectangle()]
        }))
        .unwrap(),
    );
    editor.toggle_selection(NodeId::new("group"));
    assert_selected_shader_fills(editor, &[0]);
}

#[test]
fn goodies_adds_a_shader_to_text_alone_and_with_a_shape_in_one_edit() {
    for mixed in [false, true] {
        let mut editor = state();
        editor.doc.children.push(
            serde_json::from_value(serde_json::json!({
                "type": "text", "id": "text", "content": "Shader ink",
                "fontSize": 32, "letterSpacing": 1.0,
                "fill": [{"type": "solid", "color": "#5fa890", "opacity": 0.8}]
            }))
            .unwrap(),
        );
        if mixed {
            editor.toggle_selection(NodeId::new("text"));
            assert_selected_shader_fills(editor, &[0, 1]);
        } else {
            editor.set_single_selection(NodeId::new("text"));
            assert_selected_shader_fills(editor, &[1]);
        }
    }
}

#[test]
fn ineligible_selected_layers_do_not_fall_back_to_examples() {
    for guard in [
        "locked",
        "locked-ancestor",
        "mixed-locked",
        "hidden-ancestor",
        "group-only",
        "missing",
        "stale-anchor",
    ] {
        let mut editor = state();
        match guard {
            "locked" => editor.doc.children[0].base_mut().locked = Some(true),
            "locked-ancestor" | "hidden-ancestor" => {
                let shape = editor.doc.children.pop().unwrap();
                editor.doc.children.push(
                    serde_json::from_value(serde_json::json!({
                        "type": "frame", "id": "ancestor", "width": 300, "height": 240,
                        "locked": guard == "locked-ancestor", "visible": guard != "hidden-ancestor",
                        "children": [shape]
                    }))
                    .unwrap(),
                );
            }
            "mixed-locked" => {
                let mut second = second_rectangle();
                second.base_mut().locked = Some(true);
                editor.doc.children.push(second);
                editor.toggle_selection(NodeId::new("second"));
            }
            "group-only" => {
                editor.doc.children[0] = serde_json::from_value(
                    serde_json::json!({"type": "group", "id": "sample", "children": []}),
                )
                .unwrap();
            }
            "missing" => editor.toggle_selection(NodeId::new("missing")),
            "stale-anchor" => editor.selection.set.clear(),
            _ => unreachable!(),
        }
        let before = editor.doc.clone();
        let selection = editor.selection.clone();
        let panel = gallery(&mut editor, WIDE.0, WIDE.1);
        goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), WIDE, 1_150);
        let view = SceneTemplatePanel::for_editor(&editor).unwrap();
        assert!(view
            .goodies_controls(panel)
            .iter()
            .all(|(focus, _)| !matches!(focus, Focus::AddShader(_))));
        let preview = view.shader_layout(panel).cards[0].previews[0];
        let image = preview.origin + preview.size * 0.25;
        assert!(matches!(
            view.hit_test(panel, image),
            Some(SceneTemplateHit::Inside)
        ));
        press_flow::press_scene_template_center(&mut editor, panel, image, WIDE, 1_175);
        assert!(!goodies_keyboard::activate(
            &mut editor,
            Focus::AddShader(0),
            WIDE,
            1_180
        ));
        assert!(editor.editor_ui.scene_template_center.open);
        assert_eq!(editor.doc, before);
        assert_eq!(editor.selection, selection);
        assert!(!editor.history.can_undo());
    }
}

#[test]
fn only_the_hovered_shader_tile_gets_the_action_and_a_live_clock() {
    assert_hover_motion(state(), "Add Shader Fill");
    assert_hover_motion(EditorState::new(), "Use Shader Example");
}

fn assert_hover_motion(mut editor: EditorState, label: &str) {
    let before = editor.doc.clone();
    let panel = gallery(&mut editor, WIDE.0, WIDE.1);
    goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), WIDE, 1_150);
    let previews = SceneTemplatePanel::for_editor(&editor)
        .unwrap()
        .shader_layout(panel)
        .cards[0]
        .previews;
    for (sample, reduced) in [
        (None, false),
        (Some(0), false),
        (Some(2), false),
        (Some(2), true),
        (None, false),
    ] {
        editor.editor_ui.reduced_motion = reduced;
        let hovered = sample.map(|i| previews[i]);
        let point = hovered.map_or(panel.origin, |rect| rect.origin + rect.size * 0.5);
        press_flow::hover_scene_template_center(&mut editor, panel, point);
        let mut backend = CaptureBackend::default();
        {
            let _clock = shader_clock::begin_frame(1_300);
            let view = SceneTemplatePanel::for_editor_at(&editor, 1_300).unwrap();
            view.paint_shader_gallery(
                &mut PaintCx {
                    backend: &mut backend,
                },
                panel,
            );
        }
        let actions: Vec<_> = backend
            .texts
            .iter()
            .filter(|(text, _)| text == label)
            .collect();
        assert_eq!(actions.len(), usize::from(hovered.is_some()));
        if let Some(rect) = hovered {
            assert!(rect.contains(actions[0].1));
        }
        assert_eq!(
            shader_clock::animated_shader_on_screen(),
            hovered.is_some() && !reduced
        );
        assert_eq!(editor.doc, before);
    }
}

#[test]
fn unsupported_or_empty_selection_cannot_add() {
    let mut editor = state();
    editor.apply(EditorCommand::ClearSelection);
    assert!(!goodies_shaders::add_fill(&mut editor, 0));
    assert_eq!(
        op_editor_core::fills::node_fills(&editor.active_children()[0])
            .unwrap()
            .len(),
        2
    );
}
