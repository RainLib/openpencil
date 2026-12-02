//! Clocked workbench and modal transitions shared between hosts.

use super::top_bar_tip_motion::TopBarTipMotion;
use super::EditorUiState;
use crate::LeftPanelTab;
use crate::{StatusBarButton, ToolbarAction, ToolbarHover, TopBarButton};

const HOVER_MS: u64 = 150;
const FRAME_MS: u64 = 16;

#[derive(Clone, Copy)]
pub enum ChromeHover {
    Sidebar,
    Assets,
    Play,
    Zoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeControl {
    Play,
    TopBar(TopBarButton),
    Sidebar,
    Inspector,
    ChatHistory,
    WorkspaceTab(LeftPanelTab),
}

#[derive(Clone, Copy, Debug, Default)]
struct Ramp {
    from: f32,
    target: bool,
    start: u64,
    curve: Curve,
}

#[derive(Clone, Copy, Debug, Default)]
enum Curve {
    #[default]
    Feedback,
    Dock,
    Tab,
    Modal,
}

impl Curve {
    fn duration_ms(self) -> u64 {
        match self {
            Self::Modal => 200,
            _ => HOVER_MS,
        }
    }

    fn sample(self, x: f32) -> f32 {
        match self {
            Self::Feedback => bezier(x, 0.4, 0.0, 0.2, 1.0),
            Self::Dock => bezier(x, 0.0, 0.0, 0.2, 1.0),
            Self::Tab | Self::Modal => bezier(x, 0.25, 0.1, 0.25, 1.0),
        }
    }
}

impl Ramp {
    fn at(self, now: u64) -> f32 {
        let fraction = now.saturating_sub(self.start) as f32 / self.curve.duration_ms() as f32;
        self.from + (f32::from(self.target) - self.from) * self.curve.sample(fraction)
    }

    fn settled(target: bool, now: u64, curve: Curve) -> Self {
        Self {
            target,
            from: f32::from(target),
            start: now,
            curve,
        }
    }

    fn set(&mut self, target: bool, now: u64, reduced: bool) {
        if reduced {
            *self = Self::settled(target, now, self.curve);
        } else if self.target != target {
            *self = Self {
                target,
                from: self.at(now),
                start: now,
                curve: self.curve,
            };
        }
    }

    fn deadline(self, now: u64) -> Option<u64> {
        let end = self.start.saturating_add(self.curve.duration_ms());
        (self.from != f32::from(self.target) && end > now)
            .then(|| end.min(now.saturating_add(FRAME_MS)))
    }
}

/// CSS cubic-bezier(0.4, 0, 0.2, 1). Its x-axis is time, so invert it
/// instead of treating the parametric y value as a time sample.
pub(super) fn bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..14 {
        let t = (lo + hi) * 0.5;
        let q = 1.0 - t;
        if 3.0 * q * q * t * x1 + 3.0 * q * t * t * x2 + t * t * t < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) * 0.5;
    let q = 1.0 - t;
    3.0 * q * q * t * y1 + 3.0 * q * t * t * y2 + t * t * t
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EditorChromeMotion {
    hover: [Ramp; 4],
    sidebar: Option<Ramp>,
    settings: Option<Ramp>,
    tabs: Option<[Ramp; LeftPanelTab::ORDER.len()]>,
    now: u64,
    pub keyboard_focus: Option<ChromeControl>,
    pub top_bar_tip: TopBarTipMotion,
    /// The browser fills this from its platform once when mounting the shell.
    pub web_mac_shortcuts: bool,
}

impl EditorChromeMotion {
    pub fn sampled_at(self) -> u64 {
        self.now
    }

    pub fn hover(self, kind: ChromeHover) -> f32 {
        self.hover[kind as usize].at(self.now)
    }

    pub fn deadline(self, now: u64) -> Option<u64> {
        self.hover
            .into_iter()
            .chain(self.sidebar)
            .chain(self.settings)
            .chain(self.tabs.into_iter().flatten())
            .filter_map(|r| r.deadline(now))
            .min()
    }

    pub fn sidebar(self, target: bool) -> f32 {
        self.sidebar
            .map_or(f32::from(target), |ramp| ramp.at(self.now))
    }

    pub fn settings(self, open: bool) -> f32 {
        self.settings
            .map_or(f32::from(open), |ramp| ramp.at(self.now))
    }

    pub fn tabs(self) -> Option<[f32; LeftPanelTab::ORDER.len()]> {
        self.tabs.map(|ramps| ramps.map(|ramp| ramp.at(self.now)))
    }
}

impl EditorUiState {
    pub fn sample_editor_chrome(&mut self, now: u64) {
        if self.preview.mode || self.home.visible || self.workspace.visible || self.touch_chrome() {
            self.dismiss_top_bar_tip();
            self.topbar_button_hover = None;
        }
        let targets = [
            self.toolbar_hover == Some(ToolbarHover::Action(ToolbarAction::ToggleSidebar)),
            self.topbar_button_hover == Some(TopBarButton::OpenAssetCenter),
            self.topbar_button_hover == Some(TopBarButton::TogglePreview),
            self.statusbar_hover == Some(StatusBarButton::ZoomMenu),
        ];
        self.editor_chrome_motion.now = now;
        self.editor_chrome_motion
            .top_bar_tip
            .finish_painted(now, self.reduced_motion);
        for (ramp, target) in self.editor_chrome_motion.hover.iter_mut().zip(targets) {
            ramp.set(target, now, self.reduced_motion);
        }
        self.editor_chrome_motion
            .settings
            .get_or_insert_with(|| Ramp::settled(false, now, Curve::Modal))
            .set(self.agent_settings_open, now, self.reduced_motion);
        let active = !self.touch_chrome()
            && !self.home.visible
            && !self.preview.mode
            && !self.workspace.visible
            && !self.works_reader_visible();
        if active {
            let chrome = &mut self.editor_chrome_motion;
            chrome
                .sidebar
                .get_or_insert_with(|| Ramp::settled(self.sidebar_open, now, Curve::Dock))
                .set(self.sidebar_open, now, self.reduced_motion);
            // Selection is a settled fill. Only the temporary pointer
            // feedback belongs to this clock, so changing tabs cannot
            // leave a second tab looking selected while its ramp retires.
            let targets =
                LeftPanelTab::ORDER.map(|tab| self.slides_panel.hover == Some(tab.target()));
            let tabs = chrome.tabs.get_or_insert_with(|| {
                targets.map(|target| Ramp::settled(target, now, Curve::Tab))
            });
            for (ramp, target) in tabs.iter_mut().zip(targets) {
                ramp.set(target, now, self.reduced_motion);
            }
        } else {
            self.editor_chrome_motion.sidebar = None;
            self.editor_chrome_motion.tabs = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SlidesPanelTarget;

    #[test]
    fn sampled_hover_eases_in_reverses_and_retires_the_frame_clock() {
        let mut ui = EditorUiState::default();
        ui.topbar_button_hover = Some(TopBarButton::OpenAssetCenter);
        ui.sample_editor_chrome(100);
        assert_eq!(ui.editor_chrome_motion.hover(ChromeHover::Assets), 0.0);
        assert_eq!(ui.editor_chrome_motion.deadline(100), Some(116));
        ui.sample_editor_chrome(175);
        let mid = ui.editor_chrome_motion.hover(ChromeHover::Assets);
        assert!((mid - 0.7756).abs() < 0.001);
        ui.topbar_button_hover = None;
        ui.sample_editor_chrome(175);
        assert_eq!(ui.editor_chrome_motion.hover(ChromeHover::Assets), mid);
        ui.sample_editor_chrome(325);
        assert_eq!(ui.editor_chrome_motion.hover(ChromeHover::Assets), 0.0);
        assert_eq!(ui.editor_chrome_motion.deadline(325), None);
    }

    #[test]
    fn settings_reverses_from_current_opacity_and_respects_reduced_motion() {
        let mut ui = EditorUiState::default();
        ui.agent_settings_open = true;
        ui.sample_editor_chrome(100);
        assert_eq!(ui.editor_chrome_motion.settings(true), 0.0);
        ui.sample_editor_chrome(200);
        let midway = ui.editor_chrome_motion.settings(true);
        assert!((midway - 0.8024).abs() < 0.002);
        ui.agent_settings_open = false;
        ui.sample_editor_chrome(200);
        assert_eq!(ui.editor_chrome_motion.settings(false), midway);
        ui.sample_editor_chrome(400);
        assert_eq!(ui.editor_chrome_motion.settings(false), 0.0);
        assert_eq!(ui.editor_chrome_motion.deadline(400), None);
        ui.agent_settings_open = true;
        ui.reduced_motion = true;
        ui.sample_editor_chrome(401);
        assert_eq!(ui.editor_chrome_motion.settings(true), 1.0);
        assert_eq!(ui.editor_chrome_motion.deadline(401), None);
    }

    #[test]
    fn reduced_motion_settles_without_a_scheduled_frame() {
        let mut ui = EditorUiState::default();
        ui.reduced_motion = true;
        ui.statusbar_hover = Some(StatusBarButton::ZoomMenu);
        ui.sample_editor_chrome(100);
        assert_eq!(ui.editor_chrome_motion.hover(ChromeHover::Zoom), 1.0);
        assert_eq!(ui.editor_chrome_motion.deadline(100), None);
    }

    #[test]
    fn workspace_tab_motion_tracks_hover_without_encoding_selection() {
        let mut ui = EditorUiState::default();
        ui.slides_panel.tab = LeftPanelTab::Layers;
        ui.sample_editor_chrome(200);
        assert_eq!(ui.editor_chrome_motion.tabs(), Some([0.0; 5]));

        ui.slides_panel.hover = Some(SlidesPanelTarget::SlidesTab);
        ui.sample_editor_chrome(201);
        ui.sample_editor_chrome(351);
        assert_eq!(
            ui.editor_chrome_motion.tabs(),
            Some([0.0, 0.0, 1.0, 0.0, 0.0])
        );
        assert_eq!(ui.slides_panel.tab, LeftPanelTab::Layers);

        ui.slides_panel.tab = LeftPanelTab::Slides;
        ui.slides_panel.hover = None;
        ui.sample_editor_chrome(352);
        ui.sample_editor_chrome(502);
        assert_eq!(ui.editor_chrome_motion.tabs(), Some([0.0; 5]));
        assert_eq!(ui.slides_panel.tab, LeftPanelTab::Slides);
    }
}
