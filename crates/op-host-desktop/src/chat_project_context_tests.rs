use super::*;
use op_editor_core::chat::ChatState;
use std::fs;

fn index(context: &mut ProjectContext, binding: &Binding) -> Arc<Vec<ChatProjectFile>> {
    let scope = ProjectScope::grant(&binding.path, None, &RootLimits::default()).unwrap();
    let listing = scope
        .scan(&binding.path, MAX_ATTACHMENT_BYTES as u64, || false)
        .unwrap();
    context.set_binding(Some(binding.clone()));
    let (send, receive) = mpsc::channel();
    assert!(send.send(Ok((scope, listing))).is_ok());
    context.job = Some(Job {
        cancelled: Arc::new(AtomicBool::new(false)),
        receive,
    });
    let ChatProjectFiles::Ready { files, .. } = context.sync(Some(binding.clone()), true, None)
    else {
        panic!("the current synthetic snapshot should be published");
    };
    files
}

#[test]
fn resolves_only_current_snapshot_and_stages_exact_bytes_in_a_pending_turn() {
    let scratch = tempfile::Builder::new().prefix("r280-").tempdir().unwrap();
    let binding = Binding {
        epoch: 1,
        path: scratch.path().join("design.op"),
    };
    let other = Binding {
        epoch: 1,
        path: scratch.path().join("save-as.op"),
    };
    fs::write(&binding.path, b"synthetic design").unwrap();
    fs::write(&other.path, b"new path in the same tab").unwrap();
    let bytes = b"# Synthetic selected content\n";
    fs::write(scratch.path().join("brief.md"), bytes).unwrap();
    let mut context = ProjectContext::default();
    let mut chat = ChatState::default();
    let files = index(&mut context, &binding);
    assert!(chat.pending_send.is_none() && chat.pending_attachments.is_empty());
    let id = files.iter().find(|f| f.name == "brief.md").unwrap().id;
    let wrong_tab = Binding {
        epoch: 2,
        path: binding.path.clone(),
    };
    for stale in [&other, &wrong_tab] {
        assert!(context
            .read_selected::<()>(stale, id, |_, _| panic!("no stale read"))
            .is_none());
    }
    let content = context
        .read_selected(&binding, id, |name, file| {
            use crate::chat_attachment::{attachment_for_path, read_attachment};
            Some(attachment_for_path(Path::new(name), read_attachment(file)?))
        })
        .unwrap();
    assert!(chat.add_attachment(content));
    assert!(chat.pending_send.is_none());
    assert!(chat.begin_send());
    assert!(chat.take_pending_turn().is_some());
    // The existing Desktop launcher drains these raw bytes with the turn.
    let attachments = std::mem::take(&mut chat.pending_attachments);
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].name, "brief.md");
    assert_eq!(attachments[0].data.as_slice(), bytes);
    let next = index(&mut context, &other);
    assert!(next.iter().all(|entry| entry.id != id));
    assert!(context
        .read_selected::<()>(&other, id, |_, _| panic!("old snapshot reused"))
        .is_none());
}
