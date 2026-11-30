//! File chooser and FileReader for the browser chat draft.

use op_editor_core::chat::{ChatAttachment, ChatRole, ChatState, MAX_ATTACHMENT_BYTES};

use super::{
    console_error, console_warn, file_actions, js_bytes, open_file_picker, read_file, InnerRc,
    ReadMode,
};
use crate::repaint_ctx::RepaintContext;

fn sent_turns(chat: &ChatState) -> usize {
    chat.messages
        .iter()
        .filter(|message| message.role == ChatRole::User)
        .count()
}

pub(crate) fn drain_pending_attachment_pick<C: RepaintContext + 'static>(inner: &InnerRc<C>) {
    let (owner, sent, any_file) = {
        let mut b = inner.borrow_mut();
        let chat = &mut b.host_mut().editor_state_mut().chat;
        let any_file = std::mem::take(&mut chat.pending_any_attachment_pick);
        if !std::mem::take(&mut chat.pending_attachment_pick) {
            return;
        }
        (chat.instance_id(), sent_turns(chat), any_file)
    };
    let inner = inner.clone();
    let accept = if any_file {
        ""
    } else {
        ".png,.jpg,.jpeg,.gif,.webp,.svg"
    };
    open_file_picker(
        accept,
        Box::new(move |file| {
            let raw_name = file.name();
            if file.size() > MAX_ATTACHMENT_BYTES as f64 {
                console_warn(&format!(
                    "[chat-attachment] {raw_name}: file exceeds 5 MiB limit"
                ));
                return;
            }
            let name = file_actions::attachment_file_name(&raw_name);
            let media_type = file_actions::attachment_media_type_for_name(&name);
            read_file(
                file,
                ReadMode::Bytes,
                Box::new(move |value| {
                    let Some(data) = js_bytes(&value) else {
                        console_error("[chat-attachment] file read produced no bytes");
                        return;
                    };
                    let mut b = inner.borrow_mut();
                    let Some(chat) = b
                        .host_mut()
                        .editor_state_mut()
                        .chat
                        .tabs_mut()
                        .iter_mut()
                        .find(|chat| chat.instance_id() == owner && sent_turns(chat) == sent)
                    else {
                        return;
                    };
                    if chat.add_attachment(ChatAttachment {
                        name,
                        media_type,
                        data,
                    }) {
                        b.host_mut().mark_editor_state_dirty();
                        let _ = b.repaint();
                    } else {
                        console_warn("[chat-attachment] attachment rejected by chat state");
                    }
                }),
            );
        }),
    );
}
