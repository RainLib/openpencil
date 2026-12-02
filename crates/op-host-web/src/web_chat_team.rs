//! Browser-side member stop requests. The initiating SSE stream keeps running
//! so it can confirm the selected member's terminal state and sibling commits.

use std::{cell::RefCell, rc::Rc};

use op_editor_core::agent_team::{
    StopMemberRequest, StopRunRequest, StopRunScope, TeamMemberId, STOP_TEAM_MEMBER_ROUTE,
};
use op_editor_core::{agent_team::TeamOutcome, ChatState, EditorState};

use super::{running_tab, AiEvent, RepaintContext, ACTIVE_TURN};

#[derive(Default)]
pub(super) struct SequentialStop {
    requested: std::cell::Cell<bool>,
    token: RefCell<Option<String>>,
}

impl SequentialStop {
    /// The stream stays alive until the daemon receives Stop, including a
    /// stop the user requested before the initial control receipt arrived.
    pub(super) fn request(&self) -> bool {
        self.requested.set(true);
        self.token.borrow().as_deref().is_none_or(stop_whole)
    }

    pub(super) fn observe(&self, event: &AiEvent) -> bool {
        if let AiEvent::TeamControl(token) = event {
            *self.token.borrow_mut() = Some(token.clone());
            if self.requested.get() {
                stop_whole(token);
            }
        }
        !self.requested.get()
    }
}

fn stop_whole(token: &str) -> bool {
    let request = StopRunRequest {
        control_token: token.into(),
        scope: StopRunScope::Run,
    };
    let Ok(body) = serde_json::to_string(&request) else {
        return false;
    };
    let url = crate::daemon_base::daemon_url(STOP_TEAM_MEMBER_ROUTE);
    crate::live_sync::post_json_with_status(&url, &body, Rc::new(|_, _| {}))
}

pub(super) fn stop_tab(chat: &mut ChatState) {
    for message in &mut chat.messages {
        message.streaming = false;
    }
    chat.finish_active_team(TeamOutcome::Stopped, None);
    chat.team_stop_available = false;
}

pub(super) fn stop_replaced_tab<C: RepaintContext + 'static>(inner: &Rc<RefCell<C>>, tab: usize) {
    if let Ok(mut context) = inner.try_borrow_mut() {
        if let Some(chat) = context.host_mut().editor_state_mut().chat.tab_mut(tab) {
            stop_tab(chat);
        }
    }
}

pub(super) fn install_control(state: &mut EditorState, token: String) {
    ACTIVE_TURN.with(|slot| {
        if let Some(turn) = slot.borrow_mut().as_mut() {
            turn.control_token = Some(token);
            state.chat.run_tab_mut(running_tab()).team_stop_available = true;
        }
    });
}

pub(super) fn apply_event(chat: &mut ChatState, event: &AiEvent) -> bool {
    if let AiEvent::Team(event) = event {
        chat.record_team_event(event.as_ref().clone());
        return true;
    }
    if event.is_terminal() {
        chat.team_stop_available = false;
        chat.finish_active_team(
            TeamOutcome::Failed,
            Some("the stream ended without a terminal receipt"),
        );
    }
    false
}

pub(super) fn drain_stops<C: RepaintContext + 'static>(inner: &Rc<RefCell<C>>) {
    let requests = {
        let Ok(mut context) = inner.try_borrow_mut() else {
            return;
        };
        context
            .host_mut()
            .editor_state_mut()
            .chat
            .tabs_mut()
            .iter_mut()
            .enumerate()
            .flat_map(|(index, chat)| {
                std::mem::take(&mut chat.pending_team_stops)
                    .into_iter()
                    .map(move |member| (index, chat.instance_id(), member))
            })
            .collect::<Vec<_>>()
    };
    let token = ACTIVE_TURN.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|turn| turn.control_token.clone())
    });
    for (index, tab_instance, member) in requests {
        let refused = refusal(inner, tab_instance, member.clone());
        let Some(control_token) = token.as_ref().filter(|_| running_tab() == Some(index)) else {
            refused();
            continue;
        };
        let request = StopMemberRequest {
            control_token: control_token.clone(),
            member,
        };
        let Ok(body) = serde_json::to_string(&request) else {
            refused();
            continue;
        };
        let refused_async = refused.clone();
        let url = format!(
            "{}{STOP_TEAM_MEMBER_ROUTE}",
            crate::daemon_base::daemon_base()
        );
        if !crate::live_sync::post_json_with_status(
            &url,
            &body,
            Rc::new(move |status, _| {
                if status != 202 {
                    refused_async();
                }
            }),
        ) {
            refused();
        }
    }
}

fn refusal<C: RepaintContext + 'static>(
    inner: &Rc<RefCell<C>>,
    tab_instance: u64,
    member: TeamMemberId,
) -> Rc<dyn Fn()> {
    let weak = Rc::downgrade(inner);
    Rc::new(move || {
        let Some(inner) = weak.upgrade() else {
            return;
        };
        let Ok(mut context) = inner.try_borrow_mut() else {
            return;
        };
        let tabs = context.host_mut().editor_state_mut().chat.tabs_mut();
        let Some(chat) = tabs
            .iter_mut()
            .find(|chat| chat.instance_id() == tab_instance)
        else {
            return;
        };
        chat.member_stop_not_accepted(&member);
        context.host_mut().mark_editor_state_dirty();
        let _ = context.repaint();
    })
}
