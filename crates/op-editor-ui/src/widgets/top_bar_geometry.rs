//! One geometry source for workspace capsules, action targets and popup anchors.

use super::{top_bar_commands, top_bar_title::TopBarTitleLayout};
use crate::widgets::top_bar::*;
use crate::Rect;
use op_editor_core::{EmbedHost, TopBarButton as B};

const IDENTITY_WIDTH: f32 = 133.0;
const IDENTITY_PAD: f32 = 10.0;
const IDENTITY_LABEL_WIDTH: f32 = 88.0;
const STRIP_PAD: f32 = 6.0;
const HOME_BUTTON_WIDTH: f32 = 65.0;
const COMMANDS_WIDTH: f32 = 222.0;
const COMMAND_GROUP_GAP: f32 = 6.0;
const MIN_COMMAND_WIDTH: f32 = 20.0;
const FILE_SPACE_BEFORE_DETAIL: f32 = 840.0;

pub(super) const COMMAND_BUTTONS: [B; 11] = [
    B::BrowserSidebar,
    B::TogglePreview,
    B::ReplayMotion,
    B::OpenAssetCenter,
    B::OpenExportMenu,
    B::ToggleFullscreen,
    B::ToggleLocale,
    B::ToggleTheme,
    B::OpenAccount,
    B::OpenCollaboration,
    B::OpenAgentSettings,
];

#[derive(Debug, Clone, Copy)]
pub(super) struct WorkspaceBars {
    pub identity: Rect,
    pub files: Rect,
    pub commands: Rect,
}

fn end(rect: Rect) -> f32 {
    rect.origin.x + rect.size.x
}

fn empty(top: Rect) -> Rect {
    Rect::xywh(top.origin.x, top.origin.y, 0.0, 0.0)
}

fn primary(button: B) -> bool {
    matches!(
        button,
        B::BrowserSidebar | B::TogglePreview | B::ReplayMotion | B::OpenAssetCenter
    )
}

fn within(rect: Rect, container: Rect) -> Rect {
    let x = rect.origin.x.max(container.origin.x);
    Rect::xywh(
        x,
        rect.origin.y,
        (end(rect).min(end(container)) - x).max(0.0),
        rect.size.y,
    )
}

impl TopBar {
    pub(super) fn workspace_bars(&self, top: Rect) -> WorkspaceBars {
        let margin = BAR_INSET.min(top.size.x * 0.5);
        let gap = margin;
        let inner = (top.size.x - 2.0 * margin).max(0.0);
        let embeds_file = self.file_controls_visible();
        let available = (inner - gap * if embeds_file { 2.0 } else { 1.0 }).max(0.0);
        let identity_width = if embeds_file { IDENTITY_WIDTH } else { 48.0 };
        let identity_w = (identity_width + self.left_inset()).min(available * 0.46);
        let needed = 2.0 * STRIP_PAD
            + COMMAND_GROUP_GAP
            + self
                .command_buttons()
                .map(|button| {
                    if primary(button) {
                        ICON_BUTTON
                    } else {
                        MIN_COMMAND_WIDTH
                    }
                })
                .sum::<f32>();
        let compact = if self.desktop_commands {
            self.desktop_command_width(STRIP_PAD, COMMAND_GROUP_GAP)
        } else {
            COMMANDS_WIDTH.max(needed)
        };
        // Preserve room for an active tab and overflow at the desktop minimum
        // width. Only the product wordmark contracts, not either left action.
        #[cfg(not(target_arch = "wasm32"))]
        let identity_w = if self.document_tabs.is_some() {
            let min = (82.0 + self.left_inset()).min(identity_w);
            identity_w.min((available - compact - 220.0).max(min))
        } else {
            identity_w
        };
        // When there is plenty of unused file-strip room, let real status
        // chips grow from icons back to their full labels and avatars.
        let free = if self.desktop_commands {
            0.0
        } else {
            (available - identity_w - compact - FILE_SPACE_BEFORE_DETAIL).max(0.0)
        };
        let right_w = (compact + free.min(260.0)).min(available * 0.52);
        let y = top.origin.y + BAR_TOP;
        let x = top.origin.x + margin;
        let free_left = x + identity_w + gap;
        let free_width = if embeds_file {
            (available - identity_w - right_w).max(0.0)
        } else {
            0.0
        };
        let files_width = if self.desktop_commands && embeds_file {
            self.preferred_file_strip_width().min(free_width)
        } else {
            free_width
        };
        let files_x = (top.origin.x + (top.size.x - files_width) * 0.5)
            .clamp(free_left, free_left + (free_width - files_width));

        WorkspaceBars {
            identity: Rect::xywh(x, y, identity_w, BAR_HEIGHT),
            files: Rect::xywh(files_x, y, files_width, BAR_HEIGHT),
            commands: Rect::xywh(x + inner - right_w, y, right_w, BAR_HEIGHT),
        }
    }

    fn preferred_file_strip_width(&self) -> f32 {
        let file = self.single_title_preferred_width();
        #[cfg(not(target_arch = "wasm32"))]
        let file = self.document_tabs_preferred_width().unwrap_or(file);
        let new_file = if self.new_file_visible() {
            ICON_BUTTON + 4.0
        } else {
            0.0
        };
        let git_label = self.git_branch.as_deref().map_or(0.0, |name| {
            (6.0 + estimated_text_width(name, 11.0)).min(96.0)
        });
        // Home, separator and title, file actions, and the import menu share this strip.
        2.0 * STRIP_PAD
            + HOME_BUTTON_WIDTH
            + 2.0
            + DIVIDER_W
            + 8.0
            + file
            + new_file
            + ICON_BUTTON
            + git_label
            + 4.0
            + 8.0
            + ICON_BUTTON
    }

    /// AppKit uses this top-left, logical-point slot to position the real
    /// buttons inside the same capsule painted by `workspace_bars`.
    #[cfg(target_os = "macos")]
    pub fn macos_window_control_slot() -> Rect {
        let left = BAR_INSET + 12.0;
        let right = BAR_INSET + IDENTITY_PAD + TRAFFIC_CLUSTER_W - 3.0;
        Rect::xywh(left, BAR_TOP, right - left, BAR_HEIGHT)
    }

    /// Native file-menu anchor, including the window-control reservation.
    pub fn file_menu_rect(top: Rect, fullscreen: bool) -> Rect {
        let mut bar = Self::new("");
        bar.fullscreen = fullscreen;
        bar.file_menu_rect_for(top)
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
        let left = self.workspace_bars(top).identity;
        let x = left.origin.x + IDENTITY_PAD + self.left_inset() + ICON_BUTTON + 2.0;
        within(Self::centered_button(left, x, IDENTITY_LABEL_WIDTH), left)
    }

    pub fn home_button_rect(&self, top: Rect) -> Rect {
        let files = self.workspace_bars(top).files;
        let mut inner = files;
        inner.origin.x += STRIP_PAD;
        inner.size.x = (inner.size.x - 2.0 * STRIP_PAD).max(0.0);
        // Keep the file extension, dirty state and New reachable in narrow
        // windows. Home stays a real icon target when its label must yield.
        let label_threshold = 250.0;
        #[cfg(not(target_arch = "wasm32"))]
        let label_threshold = if self.document_tabs.is_some() {
            360.0
        } else {
            label_threshold
        };
        let room_for_home = self.desktop_commands && inner.size.x >= 250.0;
        let width = if room_for_home || inner.size.x >= label_threshold {
            HOME_BUTTON_WIDTH
        } else {
            ICON_BUTTON
        };
        within(Self::centered_button(files, inner.origin.x, width), inner)
    }

    pub fn import_button_rect(&self, top: Rect) -> Rect {
        let files = self.workspace_bars(top).files;
        let mut inner = files;
        inner.origin.x += STRIP_PAD;
        inner.size.x = (inner.size.x - 2.0 * STRIP_PAD).max(0.0);
        // Home owns the leading control if the strip is exceptionally narrow.
        let home_width = self.home_button_rect(top).size.x;
        inner.origin.x += home_width;
        inner.size.x = (inner.size.x - home_width).max(0.0);
        within(
            Self::centered_button(files, end(inner) - ICON_BUTTON, ICON_BUTTON),
            inner,
        )
    }

    pub(super) fn sidebar_button_rect(&self, top: Rect) -> Rect {
        let left = self.workspace_bars(top).identity;
        let x = left.origin.x + IDENTITY_PAD + self.left_inset();
        within(Self::centered_button(left, x, ICON_BUTTON), left)
    }

    pub fn preview_button_visible(&self) -> bool {
        PREVIEW_BUTTON_AVAILABLE
    }

    pub(super) fn file_controls_visible(&self) -> bool {
        self.embed == EmbedHost::None
    }

    pub(super) fn new_file_visible(&self) -> bool {
        self.file_controls_visible() && self.new_file_available && !self.preview_active
    }

    pub(super) fn command_order(&self) -> &'static [B] {
        if self.desktop_commands {
            &top_bar_commands::DESKTOP_BUTTONS
        } else {
            &COMMAND_BUTTONS
        }
    }

    pub(super) fn command_buttons(&self) -> impl DoubleEndedIterator<Item = B> + '_ {
        self.command_order().iter().copied().filter(|button| match button {
            B::BrowserSidebar => self.browser_available && !self.preview_active,
            B::TogglePreview => self.preview_button_visible(),
            B::ReplayMotion => self.preview_button_visible() && self.preview_active,
            B::OpenAccount => self.account_button_visible,
            B::OpenCollaboration => self.collab.visible,
            B::ToggleFullscreen => {
                self.embed == EmbedHost::None
                    // A windowed macOS editor already has the real green
                    // window control. Keep an exit target in full screen
                    // and keep the action on hosts without native controls.
                    && !(cfg!(target_os = "macos") && self.show_traffic_controls && !self.fullscreen)
            }
            _ => true,
        })
    }

    pub(super) fn collaboration_avatar_span(&self) -> f32 {
        let count = self.collab.avatars.len();
        if count == 0 {
            return 0.0;
        }
        COLLAB_AVATAR_CHIP
            + (count.saturating_sub(1) as f32) * (COLLAB_AVATAR_CHIP - COLLAB_AVATAR_OVERLAP)
    }

    pub(super) fn collaboration_detail_width(&self) -> f32 {
        let leading = self.collaboration_avatar_span().max(ICON_SIZE);
        let overflow_w = if self.collab.participant_overflow > 0 {
            7.0 * format!("+{}", self.collab.participant_overflow)
                .chars()
                .count() as f32
                + 4.0
        } else {
            0.0
        };
        let label = estimated_text_width(&self.collab.label, 11.0);
        35.0 + leading + overflow_w + label
    }

    pub(super) fn agent_detail_width(&self, agent_text_w: f32) -> f32 {
        let status_dot = if self.chip_status_text().is_some() {
            12.0
        } else {
            0.0
        };
        20.0 + self.agent_icons_span() + status_dot + agent_text_w
    }

    fn command_button_rect(&self, top: Rect, target: B, agent_text_w: f32) -> Option<Rect> {
        let panel = self.workspace_bars(top).commands;
        let pad = STRIP_PAD.min(panel.size.x / 8.0);
        let gap = COMMAND_GROUP_GAP.min(panel.size.x / 8.0);
        if self.desktop_commands {
            return self.desktop_command_rect(panel, target, pad, gap);
        }
        let n = self.command_buttons().count() as f32;
        let n_primary = self
            .command_buttons()
            .filter(|&button| primary(button))
            .count() as f32;
        let space = (panel.size.x - 2.0 * pad - gap).max(0.0);
        let primary_w = if space >= n_primary * ICON_BUTTON + (n - n_primary) * MIN_COMMAND_WIDTH {
            ICON_BUTTON
        } else {
            (space / n).min(ICON_BUTTON)
        };
        let icon_w = ((space - n_primary * primary_w) / (n - n_primary)).clamp(0.0, ICON_BUTTON);
        let mut spare = (space - n_primary * primary_w - icon_w * (n - n_primary)).max(0.0);
        let mut x = end(panel) - pad;
        for button in self.command_buttons() {
            let desired = match button {
                B::OpenCollaboration => self.collaboration_detail_width(),
                B::OpenAgentSettings => self.agent_detail_width(agent_text_w),
                _ if primary(button) => primary_w,
                _ => icon_w,
            };
            let icon_w = if primary(button) { primary_w } else { icon_w };
            let extra = (desired - icon_w).max(0.0);
            let width = if spare >= extra {
                icon_w + extra
            } else {
                icon_w
            };
            spare -= width - icon_w;
            x -= width;
            if button == target {
                return (width > 0.0).then(|| Self::centered_button(panel, x, width));
            }
            if button == B::OpenAssetCenter {
                x -= gap;
            }
        }
        None
    }

    fn fixed_command(&self, top: Rect, button: B) -> Rect {
        // Desktop commands use the same backend-free anchors for the row.
        self.command_button_rect(top, button, 0.0)
            .filter(|r| r.size.x >= ICON_SIZE + 2.0)
            .unwrap_or_else(|| empty(top))
    }

    pub fn asset_center_button_rect(&self, top: Rect) -> Rect {
        self.fixed_command(top, B::OpenAssetCenter)
    }

    pub fn export_button_rect(&self, top: Rect) -> Rect {
        self.fixed_command(top, B::OpenExportMenu)
    }

    pub fn globe_rect(&self, top: Rect) -> Rect {
        self.fixed_command(top, B::ToggleLocale)
    }

    pub fn account_button_rect(&self, top: Rect) -> Rect {
        self.fixed_command(top, B::OpenAccount)
    }

    pub fn collaboration_chip_rect_estimated(&self, top: Rect) -> Rect {
        self.fixed_command(top, B::OpenCollaboration)
    }

    #[cfg(test)]
    pub(super) fn fullscreen_button_rect(&self, top: Rect) -> Rect {
        self.fixed_command(top, B::ToggleFullscreen)
    }

    #[cfg(test)]
    pub(super) fn preview_button_rect(&self, top: Rect) -> Rect {
        self.fixed_command(top, B::TogglePreview)
    }

    #[cfg(test)]
    pub(super) fn theme_button_rect(&self, top: Rect) -> Rect {
        self.fixed_command(top, B::ToggleTheme)
    }

    #[cfg(test)]
    pub(super) fn git_button_rect(&self, top: Rect) -> Rect {
        self.title_layout_estimated(top)
            .git_rect
            .unwrap_or_else(|| empty(top))
    }

    pub(super) fn git_icon_left(git_button: Rect) -> f32 {
        let pad = ((git_button.size.x - ICON_SIZE) / 2.0).clamp(0.0, GIT_BUTTON_PAD_X);
        git_button.origin.x + pad
    }

    /// Center of the painted Git button, used for the popup caret.
    pub fn git_button_center_x(&self, top: Rect) -> Option<f32> {
        self.git_button_center_x_with_measure(top, estimated_text_width)
    }

    pub fn git_button_center_x_with_measure(
        &self,
        top: Rect,
        measure: impl FnMut(&str, f32) -> f32,
    ) -> Option<f32> {
        let r = self.button_rect_with_measure(top, B::ToggleGitPanel, measure)?;
        Some(r.origin.x + r.size.x / 2.0)
    }

    pub(super) fn title_layout_estimated(&self, top: Rect) -> TopBarTitleLayout {
        self.title_layout(top, estimated_text_width)
    }

    /// Anchor shared by paint, pointer dispatch, accessibility and tooltips.
    pub fn button_rect_with_measure(
        &self,
        top: Rect,
        button: B,
        mut measure: impl FnMut(&str, f32) -> f32,
    ) -> Option<Rect> {
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(
            button,
            B::ActivateDocumentTab(_)
                | B::CloseDocumentTab(_)
                | B::FileTitle
                | B::NewFile
                | B::ToggleGitPanel
        ) {
            if let Some(tabs) = self.document_tabs_layout(top) {
                return tabs.button_rect(button);
            }
        }
        let rect = match button {
            B::ToggleSidebar => self.sidebar_button_rect(top),
            B::ToggleFileMenu if self.file_controls_visible() => self.file_menu_rect_for(top),
            B::OpenImportMenu if self.file_controls_visible() => self.import_button_rect(top),
            B::Home if self.file_controls_visible() => self.home_button_rect(top),
            B::ToggleFileMenu | B::OpenImportMenu | B::Home => return None,
            B::FileTitle | B::NewFile => {
                let title = self.title_layout_estimated(top);
                if button == B::FileTitle {
                    title.file_rect?
                } else {
                    title.new_file_rect?
                }
            }
            B::ToggleGitPanel => self.title_layout(top, &mut measure).git_rect?,
            #[cfg(not(target_arch = "wasm32"))]
            B::ActivateDocumentTab(_) | B::CloseDocumentTab(_) => return None,
            B::OpenAgentSettings if !self.desktop_commands => {
                let text_w = self
                    .chip_text_w
                    .unwrap_or_else(|| measure(&self.chip_text(), 11.0));
                self.command_button_rect(top, button, text_w)?
            }
            _ => self.fixed_command(top, button),
        };
        // A button too narrow to show its icon is not an invisible hit area.
        (rect.size.x >= ICON_SIZE + 2.0 && rect.size.y > 0.0).then_some(rect)
    }

    pub fn button_rect(&self, top: Rect, button: B) -> Option<Rect> {
        self.button_rect_with_measure(top, button, estimated_text_width)
    }
}

/// Backend-free width estimate shared with the left rail's tab row. Used for
/// stable geometry when both paint and pointer dispatch cannot measure text.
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
