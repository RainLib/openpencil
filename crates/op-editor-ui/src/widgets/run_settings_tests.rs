use super::*;
use op_editor_core::{AgentProvider, ModelEntry};

const WIDE: (f32, f32) = (1298.0, 1029.0);
const NARROW: (f32, f32) = (380.0, 660.0);
const PLAIN: (bool, bool, bool) = (false, false, false);

fn composer((w, h): (f32, f32)) -> Rect {
    Rect::xywh(8.0, h - 99.0, 378.0_f32.min(w - 16.0), 91.0)
}

fn point(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

fn click(state: &mut EditorState, target: Control, size: (f32, f32), now: u64) {
    let crop = composer(size);
    let r = if target == Control::Trigger {
        layout::trigger(state, crop).unwrap()
    } else {
        let geom = layout::resolve(state, crop, size, now).unwrap();
        if let Some(child) = geom.child {
            child.popup.frame(
                child
                    .rows
                    .iter()
                    .find(|row| row.control == target)
                    .unwrap()
                    .rect,
            )
        } else {
            geom.root.frame(geom.find(target).unwrap().rect)
        }
    };
    assert!(press(state, crop, size, point(r), now));
}

#[test]
fn run_settings_frames_match_the_measured_anchor_and_reflow_in_a_narrow_window() {
    let mut state = EditorState::new();
    assert!(!visible(&state));
    let trigger = layout::trigger(&state, composer(WIDE)).unwrap();
    assert_eq!(trigger, Rect::xywh(296.0, 988.5, 27.0, 24.0));
    click(&mut state, Control::Trigger, WIDE, 1000);
    let start = layout::resolve(&state, composer(WIDE), WIDE, 1000).unwrap();
    assert_eq!(start.root.rect, Rect::xywh(296.0, 756.5, 340.0, 228.25));
    assert_eq!(start.root.scale(), 0.95);
    assert_eq!(start.root.alpha, 0.0);
    assert_eq!(state.editor_ui.run_settings.focus, Some(Control::Count(1)));
    let halfway = layout::resolve(&state, composer(WIDE), WIDE, 1075).unwrap();
    assert!((halfway.root.alpha - 0.7756).abs() < 0.001);
    assert_eq!(halfway.root.frame(halfway.root.rect).origin.x, 296.0);
    let narrow = layout::resolve(&state, composer(NARROW), NARROW, 1150).unwrap();
    assert_eq!(
        narrow.root.rect.origin.x + narrow.root.rect.size.x,
        NARROW.0 - 8.0
    );
    assert!(narrow
        .rows
        .iter()
        .all(|row| narrow.root.rect.contains(point(row.rect))));
}

#[test]
fn run_settings_escape_retires_each_layer_before_its_own_focus_handoff() {
    let mut state = EditorState::new();
    state.chat.input.set_text("Retain me");
    click(&mut state, Control::Trigger, WIDE, 1000);
    motion::tick(&mut state, 1150);
    click(&mut state, Control::Explore, WIDE, 1200);
    assert_eq!(
        state.editor_ui.run_settings.focus,
        Some(Control::ExploreOption(0))
    );
    let at = |state: &EditorState, t| layout::resolve(state, composer(WIDE), WIDE, t).unwrap();
    let root = at(&state, 1200).root.rect;
    let child = at(&state, 1275).child.unwrap();
    assert!(child.popup.alpha > 0.0 && child.popup.alpha < 1.0);
    assert!(child.rows.iter().skip(1).all(|row| !row.enabled));
    motion::tick(&mut state, 1350);
    assert!(escape(&mut state, 1400));
    assert_eq!(at(&state, 1475).root.rect, root);
    assert_eq!(at(&state, 1475).root.alpha, 1.0);
    assert!(at(&state, 1475).child.unwrap().popup.alpha < 1.0);
    assert!(!state.chat.focused);
    motion::tick(&mut state, 1550);
    assert_eq!(state.editor_ui.run_settings.focus, Some(Control::Explore));
    assert!(state.editor_ui.run_settings.child.is_none());
    assert!(escape(&mut state, 1600));
    motion::tick(&mut state, 1749);
    assert!(!state.chat.focused);
    motion::tick(&mut state, 1750);
    assert!(!visible(&state));
    assert!(state.chat.focused);
    assert_eq!(state.chat.input.text(), "Retain me");
    assert_eq!(state.editor_ui.run_settings.deadline(1750), None);
}

#[test]
fn run_settings_works_in_reduced_motion_and_does_not_enable_online_versions() {
    let mut state = EditorState::new();
    state.editor_ui.reduced_motion = true;
    state.editor_ui.home.variants_unavailable = true;
    click(&mut state, Control::Trigger, WIDE, 2);
    assert_eq!(state.editor_ui.run_settings.deadline(2), None);
    click(&mut state, Control::WholeVersions, WIDE, 3);
    assert!(!state.chat.team_build_separate);
    click(&mut state, Control::Count(6), WIDE, 4);
    assert_eq!(state.chat.agent_team_size, 6);
    click(&mut state, Control::Explore, WIDE, 5);
    assert_eq!(state.editor_ui.run_settings.deadline(5), None);
    click(&mut state, Control::ExploreOption(2), WIDE, 6);
    assert!(state.editor_ui.run_settings.child.is_some());
    assert_eq!(state.chat.agent_team_size, 6);
    assert!(escape(&mut state, 7));
    assert_eq!(state.editor_ui.run_settings.focus, Some(Control::Explore));
    assert!(escape(&mut state, 8));
    assert!(state.chat.focused);
    assert_eq!(state.editor_ui.run_settings.deadline(8), None);
}

#[test]
fn run_settings_search_commit_and_reset_use_the_real_tab_scoped_model_catalog() {
    for daemon in [false, true] {
        let mut state = EditorState::new();
        state.editor_ui.reduced_motion = true;
        state.editor_ui.external_cli_available = !daemon;
        state.editor_ui.agent_settings.web_served_models = daemon;
        let prefix = if daemon { "daemon-builtin:" } else { "" };
        state.chat.available_models = vec![
            ModelEntry::builtin(
                AgentProvider::CodexCli,
                format!("{prefix}alpha"),
                "builtin:alpha:azure",
                "Azure",
            ),
            ModelEntry::builtin(
                AgentProvider::CodexCli,
                format!("{prefix}beta"),
                "builtin:beta:ember",
                "Ember",
            ),
            ModelEntry::acp("unsupported", "Unsupported ACP"),
        ];
        click(&mut state, Control::Trigger, WIDE, 1);
        click(&mut state, Control::WholeVersions, WIDE, 2);
        assert!(state.chat.team_build_separate);
        click(&mut state, Control::Count(2), WIDE, 2);
        assert_eq!(state.chat.agent_team_size, 2);
        click(&mut state, Control::Version(1), WIDE, 3);
        assert!(search_active(&state));
        click(&mut state, Control::Model(3), WIDE, 4);
        assert!(state.chat.version_models(2)[1].is_none());
        assert!(text(&mut state, "EmB", 5));
        assert_eq!(
            models(&state)
                .iter()
                .map(|m| m.label.as_str())
                .collect::<Vec<_>>(),
            ["Ember"]
        );
        let crop = composer(WIDE);
        assert_eq!(
            key(&mut state, crop, WIDE, "ArrowDown", None, PLAIN, false, 6),
            Some(true)
        );
        assert_eq!(
            key(&mut state, crop, WIDE, "Enter", None, PLAIN, false, 7),
            Some(true)
        );
        assert_eq!(
            state.editor_ui.run_settings.focus,
            Some(Control::Version(1))
        );
        let choice = state.chat.version_models(2)[1].as_ref().unwrap();
        assert_eq!(
            state
                .chat
                .version_model_entry(choice, daemon)
                .unwrap()
                .display_name,
            "Ember"
        );
        assert!(state.chat.version_models(2)[0].is_none());
        assert_eq!(state.chat.selected_model, 0);
        click(&mut state, Control::ResetModels, WIDE, 8);
        assert!(state.chat.version_models(4).iter().all(Option::is_none));
        assert!(state.history.past.is_empty());
        assert!(!state.is_dirty());
    }
}

#[test]
fn count_is_additional_and_all_modes_and_six_slots_are_reachable() {
    use op_editor_core::chat::IterationMode;
    let mut state = EditorState::new();
    state.editor_ui.reduced_motion = true;
    state.editor_ui.agent_settings.web_served_models = true;
    let mut entry = ModelEntry::builtin(
        AgentProvider::CodexCli,
        "daemon-builtin:local",
        "builtin:local:fixture",
        "Fixture",
    );
    entry.local_sequential = true;
    state.chat.available_models = vec![entry];
    click(&mut state, Control::Trigger, WIDE, 1);
    let root = layout::resolve(&state, composer(WIDE), WIDE, 1).unwrap();
    assert!(
        !root
            .find(Control::Iteration(IterationMode::Style))
            .unwrap()
            .enabled
    );
    click(&mut state, Control::Explore, WIDE, 2);
    click(&mut state, Control::ExploreOption(1), WIDE, 3);
    assert_eq!(version_count(&state), 2);
    assert_eq!(exploration_label(&state, version_count(&state)), "1");
    click(
        &mut state,
        Control::Iteration(IterationMode::Style),
        WIDE,
        4,
    );
    assert_eq!(state.chat.iteration_mode, IterationMode::Style);
    click(&mut state, Control::Explore, WIDE, 5);
    click(&mut state, Control::ExploreOption(5), WIDE, 6);
    assert_eq!(version_count(&state), 6);
    click(
        &mut state,
        Control::Iteration(IterationMode::Creative),
        WIDE,
        7,
    );
    assert_eq!(state.chat.iteration_mode, IterationMode::Creative);
    let root = layout::resolve(&state, composer(WIDE), WIDE, 7).unwrap();
    assert!(root.find(Control::Version(5)).unwrap().enabled);
    click(&mut state, Control::WholeVersions, WIDE, 8);
    click(&mut state, Control::Count(5), WIDE, 9);
    assert_eq!(state.chat.sequential_exploration_count(), 0);
    assert_eq!(version_count(&state), 5);
    click(&mut state, Control::Count(6), WIDE, 10);
    assert_eq!(version_count(&state), 6);
}
