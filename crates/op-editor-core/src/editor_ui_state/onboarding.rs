//! First-run tour and New Chat landing. Persistence and sound belong to the desktop shell.

pub const STEPS: [&str; 7] = [
    "Welcome",
    "Agent setup",
    "MCP connections",
    "Design features",
    "Import your project",
    "Code and canvas",
    "Stay connected",
];
pub const INTRO_MS: u64 = 4_967;
pub const TRANSITION_MS: u64 = 220;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryTarget {
    /// Open document tab ID, or a saved conversation when its document is closed.
    pub document: Option<u32>,
    pub conversation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub target: HistoryTarget,
    pub title: String,
    pub source: String,
}

#[derive(Clone, Debug, Default)]
pub struct Welcome {
    pub step: Option<usize>,
    pub landing: bool,
    pub muted: bool,
    pub completed: bool,
    pub save_requested: bool,
    pub entered_ms: u64,
    pub scroll: f32,
    pub keyboard_focus: Option<usize>,
    pub hover: Option<usize>,
    pub config_expanded: bool,
    /// Live and profile-archived conversations presented by the desktop host.
    pub history: Vec<HistoryEntry>,
    pub history_today: bool,
    pub workspace_name: Option<String>,
    pub history_expanded: bool,
    pub history_scroll: f32,
    pub history_error: Option<String>,
    pub suggestions_expanded: bool,
    pub close_confirm: bool,
    pub resume_step: Option<usize>,
    first_launch: bool,
}

impl Welcome {
    pub fn show(&mut self, now: u64, first_launch: bool) {
        self.first_launch = first_launch;
        self.go(
            if first_launch {
                self.resume_step.unwrap_or(0)
            } else {
                0
            },
            now,
        );
    }

    pub fn go(&mut self, step: usize, now: u64) {
        self.step = Some(step.min(STEPS.len() - 1));
        if self.first_launch {
            self.resume_step = self.step;
            self.save_requested = true;
        }
        self.close_confirm = false;
        self.entered_ms = now;
        self.scroll = 0.;
        self.keyboard_focus = None;
        self.hover = None;
        self.config_expanded = false;
    }

    pub fn postpone(&mut self) {
        self.resume_step = self.step;
        self.close_confirm = false;
        self.step = None;
        self.keyboard_focus = None;
        self.hover = None;
        self.save_requested = true;
        if self.first_launch {
            self.landing = true;
        }
        self.first_launch = false;
    }

    pub fn close(&mut self) {
        self.resume_step = None;
        self.close_confirm = false;
        self.step = None;
        self.keyboard_focus = None;
        self.hover = None;
        self.completed = true;
        self.save_requested = true;
        if self.first_launch {
            self.landing = true;
        }
        self.first_launch = false;
    }

    pub fn next(&mut self, now: u64) {
        if let Some(step) = self.step {
            if step + 1 < STEPS.len() {
                self.go(step + 1, now);
            } else {
                self.close();
            }
        }
    }

    pub fn animating(&self, now: u64, reduced_motion: bool) -> bool {
        !reduced_motion
            && !self.close_confirm
            && self.step.is_some()
            && now.saturating_sub(self.entered_ms)
                < if self.step == Some(0) {
                    INTRO_MS
                } else {
                    TRANSITION_MS
                }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn welcome_tour_back_skip_complete_and_replay() {
        let mut tour = Welcome::default();
        tour.show(10, true);
        assert!(tour.animating(20, false));
        assert!(!tour.animating(20, true));
        assert!(!tour.animating(10 + INTRO_MS, false));
        for index in 1..7 {
            tour.next(100 * index as u64);
            assert_eq!(tour.step, Some(index));
        }
        tour.next(1_000);
        assert!(tour.landing && tour.completed && tour.save_requested);
        tour.landing = false;
        tour.show(2_000, false);
        tour.go(3, 2_100);
        tour.go(2, 2_200);
        tour.close();
        assert!(!tour.landing && tour.step.is_none());
    }
}
