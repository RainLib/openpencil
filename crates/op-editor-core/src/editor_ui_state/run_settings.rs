//! Transient Run Settings UI. Neither animation nor search is persisted.

use jian_core::text_input::TextInputState;

use super::editor_chrome_motion::bezier;
use crate::EditorState;

pub const RUN_SETTINGS_MOTION_MS: u64 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunControl {
    Trigger,
    Count(u32),
    SplitScreens,
    WholeVersions,
    Explore,
    /// Extra iterations displayed after the first version. Zero is Off.
    ExploreOption(u8),
    Iteration(crate::chat::IterationMode),
    Version(usize),
    ResetModels,
    Search,
    Model(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunChildKind {
    Explore,
    Version(usize),
}

impl RunChildKind {
    pub fn opener(self) -> RunControl {
        match self {
            Self::Explore => RunControl::Explore,
            Self::Version(slot) => RunControl::Version(slot),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Track {
    from: f32,
    opening: bool,
    started: u64,
}

impl Track {
    fn value(self, now: u64, reduce: bool) -> f32 {
        let target = f32::from(self.opening);
        if reduce || self.done(now) {
            return target;
        }
        let t = now.saturating_sub(self.started) as f32 / RUN_SETTINGS_MOTION_MS as f32;
        self.from + (target - self.from) * bezier(t, 0.4, 0.0, 0.2, 1.0)
    }

    fn done(self, now: u64) -> bool {
        now.saturating_sub(self.started) >= RUN_SETTINGS_MOTION_MS
            || self.from == f32::from(self.opening)
    }

    fn deadline(self, now: u64) -> u64 {
        self.started
            .saturating_add(RUN_SETTINGS_MOTION_MS)
            .min(now.saturating_add(16))
            .max(now.saturating_add(1))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RunChild {
    pub kind: RunChildKind,
    pub open: bool,
    motion: Option<Track>,
}

impl RunChild {
    pub fn amount(self, now: u64, reduce: bool) -> f32 {
        self.motion
            .map_or(f32::from(self.open), |t| t.value(now, reduce))
    }
}

#[derive(Debug, Clone, Default)]
pub struct RunSettingsState {
    root: Option<Track>,
    restore_composer: bool,
    pub focus: Option<RunControl>,
    pub keyboard_focus: bool,
    pub hover: Option<RunControl>,
    pub child: Option<RunChild>,
    pub search: TextInputState,
    pub first_model: usize,
}

impl RunSettingsState {
    pub fn visible(&self, open: bool) -> bool {
        open || self.root.is_some()
    }

    pub fn amount(&self, open: bool, now: u64, reduce: bool) -> f32 {
        self.root.map_or(f32::from(open), |t| t.value(now, reduce))
    }

    pub fn search_active(&self) -> bool {
        self.focus == Some(RunControl::Search) && self.child.is_some_and(|child| child.open)
    }

    pub fn deadline(&self, now: u64) -> Option<u64> {
        self.root
            .into_iter()
            .chain(self.child.and_then(|child| child.motion))
            .map(|track| track.deadline(now))
            .min()
    }

    pub fn open_child(&mut self, kind: RunChildKind, focus: RunControl, now: u64) {
        self.child = Some(RunChild {
            kind,
            open: true,
            motion: Some(Track {
                from: 0.0,
                opening: true,
                started: now,
            }),
        });
        self.search = TextInputState::default();
        self.first_model = 0;
        self.focus = Some(focus);
        self.hover = None;
    }

    pub fn close_child(&mut self, now: u64, reduce: bool) {
        if let Some(child) = self.child.as_mut().filter(|child| child.open) {
            child.motion = Some(Track {
                from: child.amount(now, reduce),
                opening: false,
                started: now,
            });
            child.open = false;
            self.hover = None;
        }
    }
}

pub fn open(state: &mut EditorState, initial_focus: RunControl, now: u64) {
    let ui = &mut state.editor_ui;
    let run = &mut ui.run_settings;
    let from = run.amount(ui.parallel_agents_picker_open, now, ui.reduced_motion);
    *run = RunSettingsState {
        root: Some(Track {
            from,
            opening: true,
            started: now,
        }),
        focus: Some(initial_focus),
        ..RunSettingsState::default()
    };
    ui.parallel_agents_picker_open = true;
    tick(state, now);
}

pub fn close(state: &mut EditorState, restore_composer: bool, now: u64) {
    let ui = &mut state.editor_ui;
    if !ui.parallel_agents_picker_open {
        return;
    }
    let run = &mut ui.run_settings;
    run.root = Some(Track {
        from: run.amount(true, now, ui.reduced_motion),
        opening: false,
        started: now,
    });
    run.restore_composer = restore_composer;
    run.hover = None;
    ui.parallel_agents_picker_open = false;
    tick(state, now);
}

/// Settle on the host's paint clock, including the final focus handoff.
pub fn tick(state: &mut EditorState, now: u64) {
    let ui = &mut state.editor_ui;
    let run = &mut ui.run_settings;
    let finished = |track: Track| ui.reduced_motion || track.done(now);
    if run.root.is_some_and(finished) {
        run.root = None;
        if !ui.parallel_agents_picker_open {
            let restore = run.restore_composer;
            *run = RunSettingsState::default();
            if restore {
                state.chat.focused = true;
                state.chat.input.touch(now);
            }
            return;
        }
    }
    if let Some(child) = run.child.as_mut() {
        if child.motion.is_some_and(finished) {
            child.motion = None;
            if !child.open {
                run.focus = Some(child.kind.opener());
                run.child = None;
                run.search = TextInputState::default();
                run.first_model = 0;
            }
        }
    }
}
