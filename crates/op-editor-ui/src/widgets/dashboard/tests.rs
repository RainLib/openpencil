use op_editor_core::{
    editor_ui_state::{
        dashboard::{DashboardTab as Tab, DashboardTarget as Target},
        FileAction, RecentFile,
    },
    scene_template_catalog::TemplateScene,
    svg_import::SvgLinearPlacement,
    EditorCommand, EditorState, NodeId,
};

use super::{input, layout::DashboardLayout};
use crate::widgets::{press_flow, TopBarHit};
use crate::{Point2D, Rect};

const W: f32 = 1298.0;
const H: f32 = 1029.0;

#[test]
fn recent_label_is_the_local_filename_on_either_path_style() {
    for path in ["/design/note.op", r"C:\design\note.op"] {
        let recent = RecentFile {
            path: path.into(),
            modified_at: 1,
        };
        assert_eq!(recent.file_name(), "note.op");
    }
}

fn key(state: &mut EditorState, key: &str, t: u64) -> Option<bool> {
    input::key(state, key, (false, false, false), W, H, t)
}

#[test]
fn rest_box_and_both_css_ease_segments_scale_about_same_center() {
    let mut state = EditorState::new();
    input::open(&mut state, 1_000);
    let rect = DashboardLayout::new(&state, W, H).panel;
    assert_eq!(rect, Rect::xywh(99.0, 154.5, 1100.0, 720.0));
    let dash = &mut state.editor_ui.home.dashboard;
    dash.begin_frame(1000);
    for (time, expected) in [(1000, 0.0), (1100, 0.8024), (1200, 1.0)] {
        let m = dash.motion(time, false).unwrap();
        assert!((m.opacity - expected).abs() < 0.001);
        assert!((m.scale - (0.95 + 0.05 * expected)).abs() < 0.0001);
        let pivot = rect.origin + rect.size * 0.5;
        let box_at_time = super::layout::scale_rect(rect, pivot, m.scale);
        assert!((box_at_time.origin + box_at_time.size * 0.5).distance(pivot) < 0.001);
    }
    assert_eq!(dash.next_frame(1199, false), Some(1200));
    dash.close(1400, false);
    dash.begin_frame(1400);
    assert!((dash.motion(1500, false).unwrap().opacity - 0.1976).abs() < 0.001);
    assert!(dash.motion(1600, false).is_none());
}

#[test]
fn close_and_tab_never_change_selected_dirty_document_or_camera() {
    let mut state = EditorState::new();
    state.doc = serde_json::from_value(serde_json::json!({
        "version": "1.0",
        "children": [{"id":"a", "type":"rectangle", "x":140, "y":90, "width":220, "height":120}]
    }))
    .unwrap();
    state.apply(EditorCommand::SetSelection {
        node_id: NodeId::new("a"),
    });
    state.viewport.zoom = 0.73;
    state.mark_document_changed();
    state.editor_ui.file_name_display = Some("fixture.op".into());
    let doc = state.doc.clone();
    let viewport = state.viewport;
    let selection = state.selection.clone();
    press_flow::apply_shared_top_bar_hit(&mut state, TopBarHit::Home, 1000);
    state.editor_ui.home.dashboard.begin_frame(1000);
    assert!(state.editor_ui.home.dashboard.interactive());
    let recents = Target::Tab(Tab::Recents);
    input::activate(&mut state, recents, 1250);
    assert_eq!(key(&mut state, "Tab", 1260), Some(true));
    assert_eq!(
        state.editor_ui.home.dashboard.focus,
        Some(Target::Tab(Tab::Drafts))
    );
    assert_eq!(state.editor_ui.home.dashboard.tab, Tab::Recents);
    assert_eq!(key(&mut state, "Enter", 1270), Some(true));
    assert_eq!(state.editor_ui.home.dashboard.tab, Tab::Drafts);
    assert_eq!(
        state
            .editor_ui
            .home
            .dashboard
            .motion(1270, false)
            .unwrap()
            .scale,
        1.0
    );
    assert_eq!(key(&mut state, "Delete", 1300), Some(true));
    assert_eq!(key(&mut state, "Escape", 1400), Some(true));
    state.editor_ui.home.dashboard.begin_frame(1400);
    assert_eq!(key(&mut state, "Escape", 1480), Some(true));
    assert_eq!(key(&mut state, "Escape", 1600), None);
    assert!(state.editor_ui.home.dashboard.return_to_trigger);
    assert_eq!(state.doc, doc);
    assert_eq!(state.selection, selection);
    assert_eq!(state.viewport, viewport);
    assert_eq!(
        state.editor_ui.file_name_display.as_deref(),
        Some("fixture.op")
    );
    assert!(state.is_dirty() && state.editor_ui.pending_file_action.is_none());
}

#[test]
fn narrow_panel_scrolls_the_real_recent_grid_without_leaking_hits() {
    let mut state = EditorState::new();
    for i in 0..5 {
        state
            .editor_ui
            .touch_recent_file(format!("/local/file-{i}.op"), 10 + i);
    }
    input::open(&mut state, 1000);
    state.editor_ui.home.dashboard.begin_frame(1000);
    let first = DashboardLayout::new(&state, 520.0, 530.0);
    let hidden = first
        .controls
        .iter()
        .find(|c| c.target == Target::Recent(4))
        .unwrap();
    assert!(!first.visible(*hidden));
    assert_eq!(first.panel, Rect::xywh(16.0, 16.0, 488.0, 498.0));
    let point = first.body.origin + Point2D::splat(30.0);
    assert_eq!(
        input::scroll(&mut state, point, -2048.0, 520.0, 530.0, 1300),
        Some(true)
    );
    let last = DashboardLayout::new(&state, 520.0, 530.0);
    let card = last
        .controls
        .iter()
        .find(|c| c.target == Target::Recent(4))
        .unwrap();
    assert!(last.visible(*card));
    assert!(last
        .hit(first.panel.origin + Point2D::new(40.0, 18.0))
        .is_none());
    assert_eq!(
        input::press(
            &mut state,
            card.rect.origin + card.rect.size * 0.5,
            520.0,
            530.0,
            1320
        ),
        Some(true)
    );
    assert_eq!(
        state.editor_ui.pending_file_action,
        Some(FileAction::OpenRecent(4))
    );
}

#[test]
fn real_entries_delegate_to_local_actions_and_leave_before_an_import() {
    let mut state = EditorState::new();
    for (target, expected) in [
        (Target::New, FileAction::New),
        (Target::Open, FileAction::Open),
        (Target::Studio, FileAction::Home),
        (
            Target::Image,
            FileAction::ImportImageOrSvg(SvgLinearPlacement::SvgAppearance),
        ),
    ] {
        input::open(&mut state, 1000);
        assert!(input::activate(&mut state, target, 1200));
        assert_eq!(state.editor_ui.pending_file_action.take(), Some(expected));
        assert!(state.editor_ui.home.dashboard.motion(1200, false).is_none());
    }
    input::open(&mut state, 1300);
    assert!(input::activate(&mut state, Target::Figma, 1510));
    assert!(state.editor_ui.figma_import_open);
    assert_eq!(key(&mut state, "Escape", 1520), None);
    state.editor_ui.figma_import_open = false;
    input::open(&mut state, 1600);
    assert!(input::activate(
        &mut state,
        Target::Templates(Some(TemplateScene::Slides)),
        1810
    ));
    assert!(state.editor_ui.scene_template_center.open);
    assert_eq!(
        state.editor_ui.scene_template_center.filter,
        op_editor_core::SceneFilter::Scene(TemplateScene::Slides)
    );
}

#[test]
fn a_blocking_editor_modal_takes_input_before_dashboard() {
    let mut state = EditorState::new();
    assert!(input::open(&mut state, 1000));
    state.editor_ui.home.dashboard.begin_frame(1000);
    state.editor_ui.missing_fonts_modal_open = true;
    assert_eq!(key(&mut state, "Escape", 1250), None);
    assert!(state.editor_ui.escape_missing_fonts());
    assert!(state.editor_ui.home.dashboard.interactive());
    assert_eq!(key(&mut state, "Escape", 1300), Some(true));
}
