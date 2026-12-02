//! A read checkpoint carries the same agent identity in chat and on the canvas.

use super::*;

pub(super) fn inspect(
    host: &mut WidgetHostNative,
    running_tab: Option<usize>,
    target: &str,
) -> bool {
    let now = host.now_ms();
    let state = host.editor_state_mut();
    let Some(message) = state
        .chat
        .run_tab_mut(running_tab)
        .messages
        .iter_mut()
        .rev()
        .find(|message| message.streaming && message.role == ChatRole::Assistant)
    else {
        return false;
    };
    let (name, color) = match (message.agent_name.as_ref(), message.agent_color.as_ref()) {
        (Some(name), Some(color)) => (name.clone(), color.clone()),
        _ => {
            let Some(identity) = op_orchestrator::agent_identity::assign_agent_identities_seeded(
                1,
                crate::design_loop_indicator::identity_seed(),
            )
            .pop() else {
                return false;
            };
            message.agent_name = Some(identity.name.clone());
            message.agent_color = Some(identity.color.clone());
            (identity.name, identity.color)
        }
    };
    state.inspect_canvas_frame(target, name, color, now)
}
