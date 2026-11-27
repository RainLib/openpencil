use super::{goodies_keyboard, goodies_shaders, SceneTemplatePanel};
use crate::widgets::host_overlay_geometry::scene_template_panel_rect;
use crate::widgets::{press_flow, TopBarHit};
use crate::{Point2D, Rect};
use jian_ops_schema::style::PenFill;
use op_editor_core::{
    editor_ui_state::{AssetCenterFocus as Focus, AssetCenterTab as Tab, AssetShaderCategory},
    EditorCommand, EditorState, NodeId,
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
    goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), 1_100);
    let view = SceneTemplatePanel::for_editor(&editor).unwrap();
    let layout = view.shader_layout(panel);
    assert_eq!(layout.cards.len(), 4);
    assert_eq!(layout.cards[0].rect.origin.x, layout.cards[1].rect.origin.x);
    let hidden_action = layout.cards[3].action;
    assert!(!goodies_shaders::intersects(hidden_action, layout.viewport));
    assert!(layout.max_scroll > 0.0);
    assert!(view
        .hit_test(panel, hidden_action.origin + Point2D::new(2.0, 2.0))
        .is_none());
    goodies_keyboard::set_focus(&mut editor, Focus::AddShader(3), panel);
    let layout = SceneTemplatePanel::for_editor(&editor)
        .unwrap()
        .shader_layout(panel);
    assert!(goodies_shaders::intersects(
        layout.cards[3].action,
        layout.viewport
    ));
    goodies_keyboard::activate(
        &mut editor,
        Focus::Category(AssetShaderCategory::Material),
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
    let read = |editor: &EditorState| {
        op_editor_core::fills::node_fills(editor.selected_node().unwrap())
            .unwrap()
            .clone()
    };
    let before = read(&editor);
    assert_eq!(before.len(), 2);
    gallery(&mut editor, WIDE.0, WIDE.1);
    goodies_keyboard::activate(&mut editor, Focus::Tab(Tab::Shaders), 1_150);
    assert!(goodies_keyboard::activate(
        &mut editor,
        Focus::AddShader(0),
        1_160
    ));
    assert!(!editor.editor_ui.scene_template_center.open);
    let after = read(&editor);
    assert_eq!(&after[1..], before);
    assert!(
        matches!(&after[0], PenFill::Shader(body) if body.preset.as_deref() == Some("iridescent_glass"))
    );
    editor.apply(EditorCommand::Undo);
    assert_eq!(read(&editor), before);
    editor.apply(EditorCommand::Redo);
    assert_eq!(read(&editor), after);
    let serialized = serde_json::to_value(&editor.doc).unwrap();
    let reopened = serde_json::from_value::<jian_ops_schema::PenDocument>(serialized).unwrap();
    assert_eq!(
        op_editor_core::fills::node_fills(&reopened.children[0]).unwrap(),
        &after
    );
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
