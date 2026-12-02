//! Transient state for the editor's in-place Dashboard, not a Home route.

use crate::scene_template_catalog::TemplateScene;
use jian_core::{action::services::Easing, motion::ease};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DashboardTab {
    #[default]
    Recents,
    Drafts,
    DesignSystems,
}

impl DashboardTab {
    pub const ALL: [Self; 3] = [Self::Recents, Self::Drafts, Self::DesignSystems];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashboardTarget {
    Close,
    New,
    Open,
    Studio,
    Templates(Option<TemplateScene>),
    Figma,
    Html,
    Image,
    Tab(DashboardTab),
    Grid,
    List,
    Recent(usize),
}

#[derive(Debug, Clone, Copy, Default)]
enum Phase {
    #[default]
    Closed,
    Open(Option<u64>),
    Closing {
        started: Option<u64>,
        from: f32,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct DashboardMotion {
    pub opacity: f32,
    pub scale: f32,
}

#[derive(Debug, Clone, Default)]
pub struct DashboardState {
    phase: Phase,
    pub tab: DashboardTab,
    pub list: bool,
    pub scroll: f32,
    pub focus: Option<DashboardTarget>,
    pub hover: Option<DashboardTarget>,
    pub return_to_trigger: bool,
}

impl DashboardState {
    pub const MOTION_MS: u64 = 200;

    pub fn open(&mut self) {
        self.phase = Phase::Open(None);
        self.tab = DashboardTab::Recents;
        self.scroll = 0.0;
        self.focus = None;
        self.hover = None;
        self.return_to_trigger = true;
    }

    pub fn interactive(&self) -> bool {
        matches!(self.phase, Phase::Open(_))
    }

    pub fn close(&mut self, now_ms: u64, reduced: bool) {
        if self.interactive() {
            let from = self.motion(now_ms, reduced).map_or(0.0, |m| m.opacity);
            self.phase = if reduced || from == 0.0 {
                Phase::Closed
            } else {
                Phase::Closing {
                    started: None,
                    from,
                }
            };
            self.focus = None;
            self.hover = None;
        }
    }

    /// Like the CSS segment, start on mount. Request-to-paint latency must
    /// not spend the entrance before a frame was rendered.
    pub fn begin_frame(&mut self, now_ms: u64) {
        match &mut self.phase {
            Phase::Open(started) | Phase::Closing { started, .. } => {
                started.get_or_insert(now_ms);
            }
            Phase::Closed => {}
        }
    }

    /// File actions can open the host's own picker or confirmation. They
    /// release the Dashboard immediately so it cannot intercept that layer.
    pub fn leave_for_action(&mut self) {
        self.phase = Phase::Closed;
        self.focus = None;
        self.hover = None;
        self.return_to_trigger = false;
    }

    pub fn motion(&self, now_ms: u64, reduced: bool) -> Option<DashboardMotion> {
        let opacity = match self.phase {
            Phase::Closed => return None,
            Phase::Open(_) if reduced => 1.0,
            Phase::Open(started) => css_segment(now_ms.saturating_sub(started.unwrap_or(now_ms))),
            Phase::Closing { started, from } => {
                let elapsed = now_ms.saturating_sub(started.unwrap_or(now_ms));
                if reduced || elapsed >= Self::MOTION_MS {
                    return None;
                }
                from * (1.0 - css_segment(elapsed))
            }
        };
        Some(DashboardMotion {
            opacity,
            scale: 0.95 + 0.05 * opacity,
        })
    }

    pub fn next_frame(&self, now_ms: u64, reduced: bool) -> Option<u64> {
        let started = match self.phase {
            Phase::Closed => return None,
            Phase::Open(started) | Phase::Closing { started, .. } => started,
        };
        let end = started.unwrap_or(now_ms).saturating_add(Self::MOTION_MS);
        (!reduced && now_ms < end).then(|| now_ms.saturating_add(16).min(end))
    }
}

fn css_segment(elapsed: u64) -> f32 {
    let t = elapsed.min(DashboardState::MOTION_MS) as f32 / DashboardState::MOTION_MS as f32;
    if t == 0.0 || t == 1.0 {
        return t;
    }
    // Use the actual CSS ease segment, not Jian's named polynomial Ease.
    ease(Easing::CubicBezier(0.25, 0.1, 0.25, 1.0), t)
}
