//! Desktop command layout and the source of truth for its Share affordance.

use super::top_bar::{TopBar, ICON_BUTTON};
use crate::Rect;
use op_editor_core::{
    CollabAvailability, CollabConnectionPhase, CollabUiRole, EditorState, EditorUiState, EmbedHost,
    TopBarButton as B,
};

pub(super) const ACCOUNT_AVATAR: f32 = 20.0;
pub(super) const ACCOUNT_STEP: f32 = 15.0;
pub(super) const ACCOUNT_CHEVRON: f32 = 9.0;
pub(super) const ACCOUNT_GAP: f32 = 4.0;
pub(super) const COMMAND_LABEL_SIZE: f32 = 11.0;
const ACCOUNT_MIN: f32 = ACCOUNT_AVATAR + ACCOUNT_GAP + ACCOUNT_CHEVRON + 6.0;

// Right to left. Only primary tools, collaboration, and the account stack.
pub(super) const DESKTOP_BUTTONS: [B; 5] = [
    B::BrowserSidebar,
    B::TogglePreview,
    B::OpenAssetCenter,
    B::OpenCollaboration,
    B::OpenAccount,
];

pub(super) fn desktop_style(ui: &EditorUiState) -> bool {
    !cfg!(target_arch = "wasm32") && ui.embed == EmbedHost::None && ui.professional_canvas_visible()
}

pub(super) fn collaboration_visible(state: &EditorState) -> bool {
    let collab = &state.editor_ui.collab;
    // An already-bound session always needs its status, leave and fork UI.
    collab.phase != CollabConnectionPhase::Idle
        || (!state.is_bundled_library() && collab.availability != CollabAvailability::Unavailable)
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

fn overflow_width(count: usize) -> f32 {
    if count == 0 {
        0.0
    } else {
        // 10 pt text including the plus, and breathing room on either side.
        6.5 * (count.ilog10() + 2) as f32 + 4.0
    }
}

impl TopBar {
    pub(crate) fn native_command_order(&self) -> Option<impl Iterator<Item = B> + '_> {
        self.desktop_commands.then(|| {
            self.command_buttons()
                .rev()
                .filter(move |b| *b != B::BrowserSidebar || self.browser_enabled)
        })
    }

    pub(super) fn desktop_command_width(&self, pad: f32, gap: f32) -> f32 {
        self.command_buttons()
            .map(|button| self.desktop_command_preferred(button))
            .sum::<f32>()
            + 2.0 * pad
            + gap
    }

    fn desktop_command_min(button: B) -> f32 {
        if button == B::OpenAccount {
            ACCOUNT_MIN
        } else {
            ICON_BUTTON
        }
    }

    fn desktop_command_preferred(&self, button: B) -> f32 {
        match button {
            B::OpenAccount => {
                ACCOUNT_MIN
                    + self.collab.avatars.len().saturating_sub(1) as f32 * ACCOUNT_STEP
                    + overflow_width(self.collab.participant_overflow)
            }
            B::OpenCollaboration if self.desktop_share_label.is_some() => 48.0,
            _ => Self::desktop_command_min(button),
        }
    }

    /// Visible peer avatars and real remaining count at this width. In a
    /// cramped layout, the first actual peer takes priority over a badge.
    pub(super) fn desktop_account_stack(&self, width: f32) -> (usize, f32) {
        let total = self.collab.avatars.len() + self.collab.participant_overflow;
        for count in (1..=self.collab.avatars.len()).rev() {
            let badge = overflow_width(total - count);
            if ACCOUNT_MIN + (count - 1) as f32 * ACCOUNT_STEP + badge <= width + 0.01 {
                return (count, badge);
            }
        }
        (usize::from(!self.collab.avatars.is_empty()), 0.0)
    }

    pub(super) fn desktop_command_rect(
        &self,
        panel: Rect,
        target: B,
        pad: f32,
        gap: f32,
    ) -> Option<Rect> {
        let space = (panel.size.x - 2.0 * pad - gap).max(0.0);
        let min = self
            .command_buttons()
            .map(Self::desktop_command_min)
            .sum::<f32>();
        let preferred = self.desktop_command_width(pad, gap) - 2.0 * pad - gap;
        let shrink = (space / min).min(1.0);
        let expand = ((space - min).max(0.0) / (preferred - min).max(1.0)).min(1.0);
        let mut x = panel.origin.x + panel.size.x - pad;
        for button in self.command_buttons() {
            let min = Self::desktop_command_min(button);
            let width = min * shrink + (self.desktop_command_preferred(button) - min) * expand;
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
