//! `TopBar` right-cluster + file-menu/git-button geometry helpers — split
//! out of `top_bar.rs` to keep that file under the repo's 800-line cap.
//! Paint (`top_bar_paint.rs`) and hit-test (`top_bar.rs::hit_test`) both
//! route through these so button rects can never drift between the two.

use super::top_bar_title::TopBarTitleLayout;
use crate::widgets::top_bar::*;
use crate::{Point2D, Rect};

impl TopBar {
    /// Native file-menu anchor, including the window-control reservation.
    pub fn file_menu_rect(top_bar_rect: Rect, fullscreen: bool) -> Rect {
        let mut top_bar = Self::new("");
        top_bar.fullscreen = fullscreen;
        top_bar.file_menu_rect_for(top_bar_rect)
    }

    pub(super) fn centered_button(top: Rect, x: f32, width: f32) -> Rect {
        Rect::xywh(
            x,
            top.origin.y + (top.size.y - ICON_BUTTON) * 0.5,
            width,
            ICON_BUTTON,
        )
    }

    pub fn file_menu_rect_for(&self, top: Rect) -> Rect {
        Self::centered_button(
            top,
            top.origin.x + FILE_GROUP_LEADING + self.left_inset(),
            FILE_MENU_BUTTON_WIDTH,
        )
    }

    pub fn home_button_rect(&self, top: Rect) -> Rect {
        let import = self.import_button_rect(top);
        Self::centered_button(
            top,
            import.origin.x + import.size.x + FILE_GROUP_GAP,
            ICON_BUTTON,
        )
    }

    pub fn import_button_rect(&self, top: Rect) -> Rect {
        let file = self.file_menu_rect_for(top);
        Self::centered_button(
            top,
            file.origin.x + file.size.x + FILE_GROUP_GAP,
            FILE_MENU_BUTTON_WIDTH,
        )
    }

    pub(super) fn sidebar_in_header(&self) -> bool {
        self.embed == op_editor_core::EmbedHost::VsCode
    }

    pub(super) fn sidebar_button_rect(&self, top: Rect) -> Rect {
        Self::centered_button(top, top.origin.x + PAD + self.left_inset(), ICON_BUTTON)
    }

    /// Whether the Preview (Play) button paints / hit-tests. Gated only by
    /// the host capability (`PREVIEW_BUTTON_AVAILABLE`, native and web) —
    /// preview interaction graduated out of the experimental-features gate
    /// (widget-config and other experimental items stay gated separately;
    /// see `EditorUiState::agent_settings.experimental_features_enabled`).
    /// The right-cluster layout collapses when this is false, so paint,
    /// hit-test, and the globe-anchored locale picker all key off this one
    /// predicate.
    pub fn preview_button_visible(&self) -> bool {
        PREVIEW_BUTTON_AVAILABLE
    }

    pub(super) fn replay_motion_visible(&self) -> bool {
        self.preview_button_visible() && self.preview_active
    }

    pub(super) fn replay_motion_rect(&self, top_bar_rect: Rect) -> Rect {
        Self::action_rect(top_bar_rect, 1.0)
    }

    /// File-scoped chrome (open menu, Figma import, file name):
    /// hidden inside a VS Code embed — the workbench owns file identity.
    pub(super) fn file_controls_visible(&self) -> bool {
        self.embed != op_editor_core::EmbedHost::VsCode
    }

    /// The Maximize toggle is meaningless inside an embed iframe.
    pub(super) fn fullscreen_button_visible(&self) -> bool {
        self.embed != op_editor_core::EmbedHost::VsCode
    }

    // Application group, measured from the trailing edge. Keep document
    // utilities to the left of the three primary, evenly spaced actions.
    fn action_rect(top: Rect, slot: f32) -> Rect {
        Self::centered_button(
            top,
            top.origin.x + top.size.x
                - ACTION_TRAILING
                - ICON_BUTTON
                - slot * (ICON_BUTTON + ACTION_GAP),
            ICON_BUTTON,
        )
    }

    fn replay_slot(&self) -> f32 {
        f32::from(self.replay_motion_visible())
    }

    pub fn asset_center_button_rect(&self, top: Rect) -> Rect {
        Self::action_rect(top, 2.0 + self.replay_slot())
    }

    pub fn export_button_rect(&self, top: Rect) -> Rect {
        Self::action_rect(top, 3.0 + self.replay_slot())
    }

    pub(super) fn fullscreen_button_rect(&self, top: Rect) -> Rect {
        Self::action_rect(top, 4.0 + self.replay_slot())
    }

    pub fn globe_rect(&self, top_bar_rect: Rect) -> Rect {
        // Globe is the wider GLOBE_BUTTON_WIDTH; it hangs off the theme
        // button's left edge so the whole cluster shifts as one.
        let export = self.export_button_rect(top_bar_rect);
        let anchor = if self.fullscreen_button_visible() {
            self.fullscreen_button_rect(top_bar_rect)
        } else {
            export
        };
        Rect {
            origin: Point2D::new(
                anchor.origin.x - GLOBE_BUTTON_WIDTH - ACTION_GAP,
                anchor.origin.y,
            ),
            size: Point2D::new(GLOBE_BUTTON_WIDTH, ICON_BUTTON),
        }
    }

    /// User-avatar button — anchored directly left of the Globe button,
    /// between the locale/theme cluster and the agent-status chip's
    /// divider (TS parity spot: "between the agents chip and the
    /// globe/theme icons"). Derived from [`Self::globe_rect`] so the two
    /// can never drift apart.
    pub fn account_button_rect(&self, top_bar_rect: Rect) -> Rect {
        let globe = self.globe_rect(top_bar_rect);
        Rect {
            origin: Point2D::new(globe.origin.x - ICON_BUTTON, globe.origin.y),
            size: Point2D::new(ICON_BUTTON, ICON_BUTTON),
        }
    }

    fn account_or_globe_anchor_x(&self, top_bar_rect: Rect) -> f32 {
        if self.account_button_visible {
            self.account_button_rect(top_bar_rect).origin.x
        } else {
            self.globe_rect(top_bar_rect).origin.x
        }
    }

    pub(super) fn collaboration_avatar_span(&self) -> f32 {
        let count = self.collab.avatars.len();
        if count == 0 {
            return 0.0;
        }
        COLLAB_AVATAR_CHIP
            + (count.saturating_sub(1) as f32) * (COLLAB_AVATAR_CHIP - COLLAB_AVATAR_OVERLAP)
    }

    pub(super) fn collaboration_chip_rect(&self, top_bar_rect: Rect, text_w: f32) -> Rect {
        if !self.collab.visible {
            return Rect::xywh(
                self.account_or_globe_anchor_x(top_bar_rect),
                top_bar_rect.origin.y,
                0.0,
                0.0,
            );
        }
        let avatars = self.collaboration_avatar_span();
        let leading = if avatars > 0.0 { avatars } else { ICON_SIZE };
        let avatar_gap = 6.0;
        let overflow_w = if self.collab.participant_overflow > 0 {
            // Compact `+N` suffix; exact glyph width is deliberately bounded
            // because the participant list itself is capped in core state.
            7.0 * format!("+{}", self.collab.participant_overflow)
                .chars()
                .count() as f32
                + 4.0
        } else {
            0.0
        };
        // 10 px after the leading cluster accounts for its trailing gap
        // plus the six-pixel phase dot before the label.
        let chip_w = 9.0 + leading + overflow_w + avatar_gap + 10.0 + text_w + 10.0;
        let anchor = self.account_or_globe_anchor_x(top_bar_rect);
        Rect {
            origin: Point2D::new(
                anchor - chip_w - DIVIDER_GAP,
                top_bar_rect.origin.y + (top_bar_rect.size.y - 26.0) / 2.0,
            ),
            size: Point2D::new(chip_w, 26.0),
        }
    }

    /// Geometry used by hit-test and popup anchoring before a paint backend
    /// can measure the localized label.
    pub fn collaboration_chip_rect_estimated(&self, top_bar_rect: Rect) -> Rect {
        self.collaboration_chip_rect(top_bar_rect, estimated_text_width(&self.collab.label, 11.0))
    }

    /// Left edge the agent chip's divider hangs off. When collaboration is
    /// available, its chip sits between the agent launcher and account;
    /// otherwise the old account/globe anchor remains unchanged.
    pub(super) fn chip_right_anchor_x(&self, top_bar_rect: Rect) -> f32 {
        if self.collab.visible {
            self.collaboration_chip_rect_estimated(top_bar_rect)
                .origin
                .x
        } else {
            self.account_or_globe_anchor_x(top_bar_rect)
        }
    }

    /// Agent-chip bounds for an already measured status-label width.
    ///
    /// Paint, hit-test, and the center-title slot all share this geometry so
    /// a long file name cannot cross underneath the chip.
    pub(super) fn agent_chip_rect(&self, top_bar_rect: Rect, text_w: f32) -> Rect {
        let dot_w = if self.chip_status_text().is_some() {
            6.0 + 6.0
        } else {
            0.0
        };
        let chip_w = 8.0 + self.agent_icons_span() + dot_w + text_w + 12.0;
        Rect {
            origin: Point2D::new(
                self.chip_right_anchor_x(top_bar_rect) - chip_w - (DIVIDER_GAP * 2.0 + DIVIDER_W),
                top_bar_rect.origin.y + (top_bar_rect.size.y - 26.0) / 2.0,
            ),
            size: Point2D::new(chip_w, 26.0),
        }
    }

    pub(super) fn preview_button_rect(&self, top: Rect) -> Rect {
        Self::action_rect(top, 0.0)
    }

    pub(super) fn theme_button_rect(&self, top: Rect) -> Rect {
        Self::action_rect(top, 1.0 + self.replay_slot())
    }

    /// Git-panel toggle button — sits just right of the centred file
    /// name. Width holds the branch glyph plus an optional branch
    /// label. Shared by paint + hit-test so they can't drift.
    pub(super) fn git_button_rect(&self, top_bar_rect: Rect) -> Rect {
        self.title_layout_estimated(top_bar_rect)
            .git_rect
            .unwrap_or(Rect {
                origin: Point2D::new(top_bar_rect.origin.x, top_bar_rect.origin.y),
                size: Point2D::new(0.0, 0.0),
            })
    }

    /// Git-button geometry using caller-provided family-aware text metrics.
    ///
    /// Paint and native input both use the system font. Keeping this measured
    /// variant alongside the deterministic fallback prevents the centered
    /// title group's variable width from shifting the visible hover target away
    /// from the button.
    pub fn git_button_rect_with_measure(
        &self,
        top_bar_rect: Rect,
        measure: impl FnMut(&str, f32) -> f32,
    ) -> Rect {
        self.title_layout(top_bar_rect, measure)
            .git_rect
            .unwrap_or(Rect {
                origin: Point2D::new(top_bar_rect.origin.x, top_bar_rect.origin.y),
                size: Point2D::new(0.0, 0.0),
            })
    }

    pub(super) fn git_icon_left(git_button: Rect) -> f32 {
        git_button.origin.x + GIT_BUTTON_PAD_X
    }

    /// Center-x of the Git-panel toggle button when it is shown
    /// (desktop only — see `GIT_BUTTON_AVAILABLE`). The floating Git
    /// panel anchors its caret here so it reads as a popover hanging
    /// off the button (TS parity); `None` when the button is hidden.
    pub fn git_button_center_x(&self, top_bar_rect: Rect) -> Option<f32> {
        if !GIT_BUTTON_AVAILABLE || !self.file_controls_visible() {
            return None;
        }
        let r = self.git_button_rect(top_bar_rect);
        (r.size.x > 0.0).then_some(r.origin.x + r.size.x / 2.0)
    }

    /// Measured counterpart of [`Self::git_button_center_x`] for native
    /// popover placement.
    pub fn git_button_center_x_with_measure(
        &self,
        top_bar_rect: Rect,
        measure: impl FnMut(&str, f32) -> f32,
    ) -> Option<f32> {
        if !GIT_BUTTON_AVAILABLE || !self.file_controls_visible() {
            return None;
        }
        let r = self.git_button_rect_with_measure(top_bar_rect, measure);
        (r.size.x > 0.0).then_some(r.origin.x + r.size.x / 2.0)
    }

    /// Deterministic title geometry shared by paint, hit-test, and popup
    /// anchoring. The estimate is intentionally conservative; paint clips to
    /// the returned slot as a final guard against platform font differences.
    pub(super) fn title_layout_estimated(&self, top_bar_rect: Rect) -> TopBarTitleLayout {
        self.title_layout(top_bar_rect, estimated_text_width)
    }

    /// On-screen rect of one chrome button, or `None` when this build /
    /// embed doesn't paint it.
    ///
    /// The hover tooltip anchors off this. It routes through the same
    /// helpers `hit_test` and `paint_chrome` use, so a button whose rect
    /// moves takes its tooltip with it. `measure` supplies the text
    /// metrics the two variable-width targets need (the centred title
    /// group's Git button and the agent chip); pass the paint backend's
    /// measurement so the tooltip centres on what the user actually sees.
    pub fn button_rect_with_measure(
        &self,
        top_bar_rect: Rect,
        button: op_editor_core::TopBarButton,
        mut measure: impl FnMut(&str, f32) -> f32,
    ) -> Option<Rect> {
        use op_editor_core::TopBarButton as B;
        let rect = match button {
            B::ToggleSidebar if self.sidebar_in_header() => self.sidebar_button_rect(top_bar_rect),
            B::ToggleSidebar => return None,
            B::ToggleFileMenu => {
                if !self.file_controls_visible() {
                    return None;
                }
                self.file_menu_rect_for(top_bar_rect)
            }
            B::OpenImportMenu => {
                if !self.file_controls_visible() {
                    return None;
                }
                self.import_button_rect(top_bar_rect)
            }
            B::Home => {
                if !self.file_controls_visible() {
                    return None;
                }
                self.home_button_rect(top_bar_rect)
            }
            B::ToggleGitPanel => {
                if !GIT_BUTTON_AVAILABLE || !self.file_controls_visible() {
                    return None;
                }
                // The Git button collapses out of an exceptionally narrow
                // title group; a zero-width rect means it isn't painted.
                let git = self.git_button_rect_with_measure(top_bar_rect, &mut measure);
                if git.size.x <= 0.0 {
                    return None;
                }
                git
            }
            B::ToggleFullscreen => {
                if !self.fullscreen_button_visible() {
                    return None;
                }
                self.fullscreen_button_rect(top_bar_rect)
            }
            B::TogglePreview => {
                if !self.preview_button_visible() {
                    return None;
                }
                self.preview_button_rect(top_bar_rect)
            }
            B::ReplayMotion => {
                if !self.replay_motion_visible() {
                    return None;
                }
                self.replay_motion_rect(top_bar_rect)
            }
            B::OpenExportMenu => self.export_button_rect(top_bar_rect),
            B::OpenAssetCenter => self.asset_center_button_rect(top_bar_rect),
            B::ToggleTheme => self.theme_button_rect(top_bar_rect),
            B::ToggleLocale => self.globe_rect(top_bar_rect),
            B::OpenAccount => {
                if !self.account_button_visible {
                    return None;
                }
                self.account_button_rect(top_bar_rect)
            }
            B::OpenCollaboration => {
                if !self.collab.visible {
                    return None;
                }
                self.collaboration_chip_rect_estimated(top_bar_rect)
            }
            B::OpenAgentSettings => {
                let text_w = measure(&self.chip_text(), 11.0);
                self.agent_chip_rect(top_bar_rect, text_w)
            }
        };
        Some(rect)
    }

    /// [`Self::button_rect_with_measure`] against the backend-free width
    /// estimator — for callers (tests, hit-test-time probes) with no
    /// text backend to hand.
    pub fn button_rect(
        &self,
        top_bar_rect: Rect,
        button: op_editor_core::TopBarButton,
    ) -> Option<Rect> {
        self.button_rect_with_measure(top_bar_rect, button, estimated_text_width)
    }
}

/// Backend-free width estimate, deliberately conservative: ASCII is
/// charged 0.68 em and everything else a full em, so the answer runs a
/// little wide of what the shaper will produce.
///
/// Shared with the left rail's tab row, which needs the SAME number at
/// paint time and at hit-test time and has no backend at hit-test time
/// — over-estimating there drops the row to icons a few pixels early
/// rather than clipping a label.
pub(super) fn estimated_text_width(text: &str, font_size: f32) -> f32 {
    text.chars()
        .map(|c| {
            if c.is_ascii() {
                font_size * 0.68
            } else {
                font_size
            }
        })
        .sum()
}
