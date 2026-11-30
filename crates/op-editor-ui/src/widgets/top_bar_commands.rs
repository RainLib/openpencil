//! Desktop command presentation and the source of truth for its Share affordance.

use super::top_bar::{TopBar, ICON_BUTTON};
use super::top_bar_geometry::estimated_text_width;
use crate::Rect;
use op_editor_core::{
    CollabAvailability, CollabConnectionPhase, CollabUiRole, EditorState, EditorUiState, EmbedHost,
    TopBarButton as B,
};

const DETAIL_WIDTH: f32 = 700.0;
const COMPACT_CAPSULE: f32 = 208.0;
const SMALL_TARGET: f32 = 16.0;
pub(super) const COMMAND_LABEL_SIZE: f32 = 11.0;

// Right to left. Keep the three reference tools against the trailing edge.
pub(super) const DESKTOP_BUTTONS: [B; 10] = [
    B::BrowserSidebar,
    B::TogglePreview,
    B::OpenAssetCenter,
    B::OpenCollaboration,
    B::OpenAccount,
    B::OpenAgentSettings,
    B::ToggleTheme,
    B::ToggleLocale,
    B::OpenExportMenu,
    B::ToggleFullscreen,
];

pub(super) fn desktop_style(ui: &EditorUiState) -> bool {
    !cfg!(target_arch = "wasm32") && ui.embed == EmbedHost::None && ui.professional_canvas_visible()
}

pub(super) fn collaboration_visible(state: &EditorState) -> bool {
    // A trusted review catalogue cannot start or join a desktop session.
    // An already-bound session still needs its status, leave and fork UI.
    !state.is_bundled_library() || state.editor_ui.collab.phase != CollabConnectionPhase::Idle
}

pub(super) fn can_share_live(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    let collab = &ui.collab;
    if !desktop_style(ui)
        || state.read_only_canvas()
        || !ui.account_ui_available
        || !ui.account.is_signed_in()
        || collab.availability != CollabAvailability::Ready
    {
        return false;
    }
    match collab.phase {
        CollabConnectionPhase::Idle => collab.pending_action.is_none(),
        CollabConnectionPhase::Active => collab.authenticated_session().is_some_and(|session| {
            session.role == CollabUiRole::Owner
                && (session.share_endpoint.is_some()
                    || collab
                        .public_session()
                        .is_some_and(|session| session.invite().is_some()))
        }),
        _ => false,
    }
}

pub(super) fn primary(button: B) -> bool {
    matches!(
        button,
        B::BrowserSidebar | B::TogglePreview | B::OpenAssetCenter
    )
}

impl TopBar {
    pub(crate) fn native_command_order(&self) -> Option<impl Iterator<Item = B> + '_> {
        self.desktop_commands.then(|| {
            self.command_buttons()
                .rev()
                .filter(move |b| *b != B::BrowserSidebar || self.browser_enabled)
        })
    }

    pub(super) fn desktop_command_floor(&self, width: f32, pad: f32, gap: f32) -> f32 {
        let min = self
            .command_buttons()
            .map(|b| self.desktop_min(b))
            .sum::<f32>();
        let floor = if width < DETAIL_WIDTH {
            COMPACT_CAPSULE
        } else {
            222.0
        };
        floor.max(min + 2.0 * pad + gap)
    }

    fn desktop_min(&self, button: B) -> f32 {
        if primary(button) {
            ICON_BUTTON
        } else if button == B::OpenCollaboration && self.desktop_share_label.is_some() {
            22.0
        } else if button == B::OpenAccount {
            20.0
        } else {
            SMALL_TARGET
        }
    }

    pub(super) fn desktop_command_rect(
        &self,
        top: Rect,
        panel: Rect,
        target: B,
        pad: f32,
        gap: f32,
    ) -> Option<Rect> {
        let buttons = || self.command_buttons();
        let space = (panel.size.x - 2.0 * pad - gap).max(0.0);
        let min = buttons().map(|b| self.desktop_min(b)).sum::<f32>();
        let scale = (space / min).min(1.0);
        let mut spare = (space - min).max(0.0);
        let detail = top.size.x >= DETAIL_WIDTH;
        let mut widths = [0.0; DESKTOP_BUTTONS.len()];
        for (slot, button) in buttons().enumerate() {
            widths[slot] = self.desktop_min(button) * scale;
        }

        // Give the account and Share captions room before growing secondary
        // icons. Below the detail breakpoint keep the same commands as icons.
        let preferred = |b| match b {
            B::OpenCollaboration if self.desktop_share_label.is_some() => {
                if detail {
                    36.0
                } else {
                    24.0
                }
            }
            B::OpenAccount if detail && !self.account.is_signed_in() => {
                (estimated_text_width(self.desktop_sign_in_label, COMMAND_LABEL_SIZE) + 12.0)
                    .clamp(43.0, 80.0)
            }
            B::OpenAccount => {
                if detail {
                    32.0
                } else {
                    26.0
                }
            }
            _ => self.desktop_min(b),
        };
        for (slot, button) in buttons().enumerate() {
            let extra = (preferred(button) - widths[slot]).clamp(0.0, spare);
            widths[slot] += extra;
            spare -= extra;
        }

        // Pay for comfortable targets next. Farther out, restore the real
        // collaboration status and agent summary where there is room.
        let n = buttons().filter(|b| !primary(*b)).count().max(1);
        let extra_per_button = spare / n as f32;
        for (slot, button) in buttons().enumerate().filter(|(_, b)| !primary(*b)) {
            let extra = (ICON_BUTTON - widths[slot]).clamp(0.0, extra_per_button);
            widths[slot] += extra;
            spare -= extra;
            let desired = match button {
                B::OpenCollaboration if self.desktop_share_label.is_none() => {
                    self.collaboration_detail_width()
                }
                // Use one width even for overlay anchors without a backend.
                B::OpenAgentSettings => self.agent_detail_width(
                    self.chip_text_w
                        .unwrap_or_else(|| estimated_text_width(&self.chip_text(), 11.0)),
                ),
                _ => continue,
            };
            let extra = (desired - widths[slot]).max(0.0);
            if widths[slot] >= ICON_BUTTON && spare >= extra {
                widths[slot] += extra;
                spare -= extra;
            }
        }

        let mut x = panel.origin.x + panel.size.x - pad;
        for (slot, button) in buttons().enumerate() {
            let width = widths[slot];
            x -= width;
            if button == target {
                return Some(Self::centered_button(panel, x, width));
            }
            if button == B::OpenAssetCenter {
                x -= gap;
            }
        }
        None
    }
}
