use super::*;
use crate::accessibility_regions::{editor_tree_update, RegionPlacement, TOOLBAR_WIDGET_ID};
use crate::layout_scene::LayoutScene;
use crate::widgets::{
    host_canvas_geometry as geometry, test_capture_backend::CaptureBackend, LayerPanel,
};
use op_editor_core::{AuthenticatedCollabSession, CollabConnectionPhase, CollabUiRole};

fn bound(state: &mut EditorState, phase: CollabConnectionPhase, role: CollabUiRole) {
    assert!(state.editor_ui.collab.set_authenticated_session(
        phase,
        AuthenticatedCollabSession {
            session_name: "Fixture".into(),
            role,
            share_endpoint: None
        },
        Vec::new(),
    ));
    state.reconcile_read_only_canvas_tool();
}

#[test]
fn live_viewer_uses_the_measured_two_bands_and_six_real_controls() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = true;
    state
        .editor_ui
        .set_host_locale_override(Some(op_i18n::Locale::EnUs));
    bound(
        &mut state,
        CollabConnectionPhase::Active,
        CollabUiRole::Viewer,
    );
    let bar = Toolbar::for_editor(&state);
    let panel = LayerPanel::from_editor(&state);
    let scene = LayoutScene::default();
    let ink = Color::rgb_u8(39, 39, 42);
    for (w, h, top) in [(1280.0, 1130.0, 461.0), (820.0, 760.0, 276.0)] {
        let rail = geometry::toolbar_rect_for(&state, w, h);
        assert_eq!(rail, Rect::xywh(394.0, top, 36.0, 208.0));
        let mut backend = CaptureBackend::default();
        bar.paint(
            &mut PaintCx {
                backend: &mut backend,
            },
            rail,
        );
        assert_eq!(
            backend.round_fills[0],
            (Rect::xywh(394.0, top, 36.0, 164.0), 18.0, ink)
        );
        assert_eq!(
            backend.round_fills[1],
            (Rect::xywh(394.0, top + 172.0, 36.0, 36.0), 18.0, ink)
        );

        let real = [
            ToolbarHit::Tool(Tool::Select),
            ToolbarHit::Tool(Tool::Hand),
            ToolbarHit::Action(ToolbarAction::ToggleComments),
            ToolbarHit::Action(ToolbarAction::ToggleVariablesPanel),
            ToolbarHit::Action(ToolbarAction::FindLayers),
            ToolbarHit::Action(ToolbarAction::CommandPalette),
        ];
        for (offset, expected) in [18.0, 50.0, 82.0, 114.0, 146.0, 190.0]
            .into_iter()
            .zip(real)
        {
            assert_eq!(
                bar.hit_test(rail, Point2D::new(412.0, top + offset)),
                Some(expected)
            );
        }
        let gap = Point2D::new(412.0, top + 168.0);
        assert!(!bar.consumes_press(rail, gap));
        assert!(geometry::over_canvas(&state, gap.x, gap.y, w, h));
        assert_eq!(bar.sidebar_button_rect(rail), Rect::ZERO);
        let tree = editor_tree_update(
            &state,
            &scene,
            &panel,
            0,
            RegionPlacement {
                viewport_width: w,
                viewport_height: h,
                ai_chat_rect: None,
                chat_owner: 0,
                status_bar_rect: None,
                slides_rail: None,
                dashboard_trigger: Rect::ZERO,
                file_menu_trigger: Rect::ZERO,
            },
        );
        let toolbar = tree
            .nodes
            .iter()
            .find(|(id, _)| id.0 == TOOLBAR_WIDGET_ID)
            .unwrap();
        let labels: Vec<_> = toolbar
            .1
            .children()
            .iter()
            .map(|id| {
                tree.nodes
                    .iter()
                    .find(|(candidate, _)| candidate == id)
                    .unwrap()
                    .1
                    .label()
                    .unwrap()
            })
            .collect();
        assert_eq!(
            labels,
            [
                "Move",
                "Hand",
                "Comment mode",
                "Variables",
                "Find layers",
                "Command palette"
            ]
        );
        assert!(!tree.nodes.iter().any(|(id, _)| id.0 == 3010));
    }
}

#[test]
fn ordinary_comments_and_active_editors_are_not_read_only() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.editor_ui.comments.mode = true;
    let height = geometry::toolbar_layout_height;
    let full = if Toolbar::for_editor(&state).hides_sidebar_circle() {
        424.0
    } else {
        468.0
    };
    assert_eq!(height(&state), full);
    bound(
        &mut state,
        CollabConnectionPhase::Active,
        CollabUiRole::Editor,
    );
    assert_eq!(height(&state), full - 32.0);
    op_editor_core::host_keyboard_transitions::set_active_tool(&mut state, Tool::Frame);
    assert_eq!(state.tool, Tool::Frame);
    let before = state.doc.clone();
    bound(
        &mut state,
        CollabConnectionPhase::Reconnecting,
        CollabUiRole::Editor,
    );
    assert_eq!(height(&state), 208.0);
    assert_eq!(state.tool, Tool::Select);
    assert_eq!(state.doc, before);
    op_editor_core::host_keyboard_transitions::set_active_tool(&mut state, Tool::Scale);
    assert_eq!(state.tool, Tool::Select);
    bound(
        &mut state,
        CollabConnectionPhase::Active,
        CollabUiRole::Editor,
    );
    assert_eq!(height(&state), full - 32.0);
    op_editor_core::host_keyboard_transitions::set_active_tool(&mut state, Tool::Scale);
    assert_eq!(state.tool, Tool::Scale);
}
