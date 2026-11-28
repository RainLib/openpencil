//! System tab: the auto-update row and its click target.
//!
//! Split out of `agent_settings_panel_tests.rs` to keep that file under the
//! 800-line cap.

use super::*;
use crate::widgets::agent_settings_metrics::CONTENT_TAIL_PAD;
use crate::widgets::agent_settings_rows::{row_height, tab_intro_height, RowLines, FOOTNOTE_H};

/// System row heights, including the three independent canvas preferences.
const SYSTEM_ROWS: [RowLines; 8] = [
    RowLines::One,
    RowLines::One,
    RowLines::One,
    RowLines::One,
    RowLines::Two,
    RowLines::Two,
    RowLines::One,
    RowLines::Two,
];

/// Centre-y of System row `index`, below the tab's compact heading.
fn system_row_mid_y(rect: Rect, index: usize) -> f32 {
    let content = crate::widgets::agent_settings_panel::content_viewport(rect);
    let top: f32 = content.origin.y
        + tab_intro_height(true)
        + SYSTEM_ROWS[..index]
            .iter()
            .copied()
            .map(row_height)
            .sum::<f32>();
    top + row_height(SYSTEM_ROWS[index]) / 2.0
}

#[test]
fn system_auto_update_switch_has_click_target() {
    let mut state = EditorState::default();
    state.editor_ui.agent_settings.tab = AgentSettingsTab::System;
    let panel = AgentSettingsPanel::for_editor(&state);
    let rect = panel.rect(1200.0, 800.0);
    let content = crate::widgets::agent_settings_panel::content_viewport(rect);
    let point = crate::Point2D::new(
        content.origin.x + content.size.x - 18.0,
        system_row_mid_y(rect, 4),
    );

    assert_eq!(
        panel.hit_test(rect, point),
        AgentSettingsHit::ToggleAutoUpdate
    );
}

#[test]
fn system_agent_swarm_switch_toggles_the_flag() {
    let mut state = EditorState::default();
    state.editor_ui.agent_settings.tab = AgentSettingsTab::System;
    assert!(
        !state.editor_ui.agent_swarm_enabled,
        "the cursor swarm ships off"
    );
    let panel = AgentSettingsPanel::for_editor(&state);
    let rect = panel.rect(1200.0, 800.0);
    let content = crate::widgets::agent_settings_panel::content_viewport(rect);
    let point = crate::Point2D::new(
        content.origin.x + content.size.x - 18.0,
        system_row_mid_y(rect, 7),
    );
    let hit = panel.hit_test(rect, point);
    assert_eq!(hit, AgentSettingsHit::ToggleAgentSwarm);

    for expected in [true, false] {
        crate::widgets::agent_settings_press_flow::apply_agent_settings_hit(
            &mut state,
            hit,
            op_editor_core::host_settings_commit::SettingsCommitScope::Operator,
            0,
        );
        assert_eq!(state.editor_ui.agent_swarm_enabled, expected);
    }
}

#[test]
fn system_tab_reserves_space_for_update_status() {
    let mut state = EditorState::default();
    state.editor_ui.agent_settings.tab = AgentSettingsTab::System;
    let panel = AgentSettingsPanel::for_editor(&state);

    assert_eq!(
        panel.content_total_height(),
        tab_intro_height(true)
            + SYSTEM_ROWS.iter().copied().map(row_height).sum::<f32>()
            + FOOTNOTE_H
            + CONTENT_TAIL_PAD,
        "System tab includes all eight desktop rows and the version footnote"
    );
}

#[test]
fn pixel_grid_switch_is_labelled_clickable_and_keyboard_focusable() {
    use crate::widgets::agent_settings_system::apply_native_system_switch_key;
    let press = |state: &mut EditorState, key, repeat| {
        apply_native_system_switch_key(state, key, repeat, false)
    };
    use op_editor_core::agent_settings::SystemSwitchFocus;

    let mut state = EditorState::default();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.editor_ui.agent_settings.tab = AgentSettingsTab::System;
    state.editor_ui.agent_settings_open = true;
    assert!(state.editor_ui.agent_settings.show_pixel_grid);

    let panel = AgentSettingsPanel::for_editor(&state);
    let rect = panel.rect(1200.0, 800.0);
    let content = crate::widgets::agent_settings_panel::content_viewport(rect);
    let at = crate::Point2D::new(
        content.origin.x + content.size.x - 18.0,
        system_row_mid_y(rect, 1),
    );
    let hit = panel.hit_test(rect, at);
    assert_eq!(hit, AgentSettingsHit::TogglePixelGrid);
    let mut backend = CaptureBackend::default();
    panel.paint(
        &mut PaintCx {
            backend: &mut backend,
        },
        rect,
    );
    assert!(backend
        .text_effective_points
        .iter()
        .any(|(label, _)| label == "Show pixel grid"));
    drop(panel);

    crate::widgets::agent_settings_press_flow::apply_agent_settings_hit(
        &mut state,
        hit,
        op_editor_core::host_settings_commit::SettingsCommitScope::Operator,
        0,
    );
    assert!(!state.editor_ui.agent_settings.show_pixel_grid);
    assert!(!press(&mut state, " ", false));
    assert!(press(&mut state, "Tab", false));
    assert_eq!(
        state.editor_ui.agent_settings.system_switch_focus,
        Some(SystemSwitchFocus::PixelGrid)
    );
    assert!(press(&mut state, " ", false));
    assert!(press(&mut state, " ", true));
    assert!(state.editor_ui.agent_settings.show_pixel_grid);
    assert!(press(&mut state, "Enter", false));
    assert!(!state.editor_ui.agent_settings.show_pixel_grid);
    let revision = state.document_revision();
    assert!(press(&mut state, "Tab", false));
    assert_eq!(
        state.editor_ui.agent_settings.system_switch_focus,
        Some(SystemSwitchFocus::SnapPixelGrid)
    );
    assert!(press(&mut state, "Enter", false));
    assert!(!state.editor_ui.agent_settings.snap_to_pixel_grid);
    assert!(state.editor_ui.agent_settings.snap_to_objects);
    assert!(press(&mut state, "Tab", false));
    assert_eq!(
        state.editor_ui.agent_settings.system_switch_focus,
        Some(SystemSwitchFocus::SnapObjects)
    );
    assert!(press(&mut state, " ", false));
    assert!(!state.editor_ui.agent_settings.snap_to_objects);
    assert_eq!(state.document_revision(), revision);
    assert!(press(&mut state, "Tab", false));
    assert_eq!(state.editor_ui.agent_settings.system_switch_focus, None);
    assert!(!press(&mut state, "Enter", false));

    assert!(press(&mut state, "Tab", false));
    assert!(state.editor_ui.escape_agent_settings_modal());
    assert_eq!(state.editor_ui.agent_settings.system_switch_focus, None);
    assert!(!press(&mut state, " ", false));
}

#[test]
fn web_system_wheel_zoom_switch_is_labelled_and_clickable_not_a_desktop_control() {
    let mut state = EditorState::default();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.editor_ui.agent_settings.tab = AgentSettingsTab::System;
    state.editor_ui.agent_settings_open = true;
    assert!(!state.editor_ui.agent_settings.scroll_wheel_zoom);
    let doc_revision = state.document_revision();
    let hit = {
        let desktop = AgentSettingsPanel::for_editor(&state);
        let web = AgentSettingsPanel::for_web_editor(&state);
        let rect = web.rect(1200.0, 800.0);
        let content = web.resolved_content_viewport(rect);
        let point = crate::Point2D::new(
            content.origin.x + content.size.x - 18.0,
            content.origin.y + tab_intro_height(true) + 4.5 * row_height(RowLines::One),
        );
        assert_eq!(
            web.content_total_height() - desktop.content_total_height(),
            2.0 * row_height(RowLines::One)
        );
        assert_ne!(
            desktop.hit_test(rect, point),
            AgentSettingsHit::ToggleWheelZoom
        );
        for (panel, present) in [(&desktop, false), (&web, true)] {
            let mut backend = CaptureBackend::default();
            panel.paint(
                &mut PaintCx {
                    backend: &mut backend,
                },
                rect,
            );
            assert_eq!(
                backend
                    .text_effective_points
                    .iter()
                    .any(|(label, _)| label == "Use scroll wheel to zoom"),
                present,
            );
        }
        web.hit_test(rect, point)
    };
    assert_eq!(hit, AgentSettingsHit::ToggleWheelZoom);
    crate::widgets::agent_settings_press_flow::apply_agent_settings_hit(
        &mut state,
        hit,
        op_editor_core::host_settings_commit::SettingsCommitScope::Browser,
        0,
    );
    assert!(state.editor_ui.agent_settings.scroll_wheel_zoom);
    assert!(state.editor_ui.agent_settings.show_pixel_grid);
    assert_eq!(state.document_revision(), doc_revision);
}

#[test]
fn live_browser_camera_has_its_own_web_pointer_and_keyboard_control() {
    use crate::widgets::agent_settings_system::apply_web_system_switch_key;
    let mut state = EditorState::default();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.editor_ui.agent_settings.tab = AgentSettingsTab::System;
    state.editor_ui.agent_settings_open = true;
    let hit = {
        let web = AgentSettingsPanel::for_web_editor(&state);
        let desktop = AgentSettingsPanel::for_editor(&state);
        let rect = web.rect(1200.0, 800.0);
        let content = web.resolved_content_viewport(rect);
        let point = crate::Point2D::new(
            content.origin.x + content.size.x - 18.0,
            content.origin.y + tab_intro_height(true) + 5.5 * row_height(RowLines::One),
        );
        assert_ne!(
            desktop.hit_test(rect, point),
            AgentSettingsHit::ToggleBrowserCamera
        );
        web.hit_test(rect, point)
    };
    assert_eq!(hit, AgentSettingsHit::ToggleBrowserCamera);
    let revision = state.document_revision();
    assert!(state.editor_ui.agent_settings.fit_browser_on_activate);
    crate::widgets::agent_settings_press_flow::apply_agent_settings_hit(
        &mut state,
        hit,
        op_editor_core::host_settings_commit::SettingsCommitScope::Browser,
        0,
    );
    assert!(!state.editor_ui.agent_settings.fit_browser_on_activate);
    for _ in 0..5 {
        assert!(apply_web_system_switch_key(&mut state, "Tab", false, false));
    }
    assert_eq!(
        state.editor_ui.agent_settings.system_switch_focus,
        Some(op_editor_core::agent_settings::SystemSwitchFocus::BrowserCamera)
    );
    assert!(apply_web_system_switch_key(
        &mut state, "Enter", false, false
    ));
    assert!(state.editor_ui.agent_settings.fit_browser_on_activate);
    assert!(apply_web_system_switch_key(
        &mut state, "Enter", true, false
    ));
    assert!(state.editor_ui.agent_settings.fit_browser_on_activate);
    assert!(!state.editor_ui.agent_settings.scroll_wheel_zoom);
    assert_eq!(state.document_revision(), revision);
}

#[test]
fn system_tab_paints_each_update_probe_result() {
    let cases = [
        (op_editor_core::UpdateStatus::Idle, "Not checked yet"),
        (op_editor_core::UpdateStatus::Checking, "Checking…"),
        (op_editor_core::UpdateStatus::UpToDate, "Up to date"),
        (
            op_editor_core::UpdateStatus::Available {
                version: "9.8.7".to_string(),
            },
            "Update available v9.8.7",
        ),
        (op_editor_core::UpdateStatus::Error, "Check failed"),
    ];

    for (status, expected) in cases {
        let mut state = EditorState::default();
        state.editor_ui.locale = op_editor_core::Locale::EnUs;
        state.editor_ui.agent_settings.tab = AgentSettingsTab::System;
        state.editor_ui.update_status = status;
        let panel = AgentSettingsPanel::for_editor(&state);
        let rect = panel.rect(1200.0, 800.0);
        let mut backend = CaptureBackend::default();
        let mut cx = PaintCx {
            backend: &mut backend,
        };

        panel.paint(&mut cx, rect);

        assert!(
            backend
                .text_effective_points
                .iter()
                .any(|(text, _)| text == expected),
            "System tab should paint update status {expected:?}"
        );
    }
}
