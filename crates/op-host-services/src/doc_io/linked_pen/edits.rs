//! Reconcile only the explicitly supported editor command deltas. Prove
//! equality of the entire shadow after replaying those fields so an unrelated
//! document mutation cannot be lost on Save.

use jian_ops_schema::node::{PenNode, TextContent};
use jian_ops_schema::PenDocument;
use op_editor_core::PenNodeExt;
use op_pen_loader::payload::linked_pen::LinkedPenEdit;

use super::LinkedPenSessionError as Error;

pub(super) fn authored_diff<'a>(
    baseline: &PenDocument,
    live: &'a PenDocument,
) -> Result<Vec<LinkedPenEdit<'a>>, Error> {
    let mut expected = baseline.clone();
    let mut edits = Vec::new();
    reconcile_layers(&mut expected.children, &live.children, &mut edits)?;
    if let (Some(expected), Some(live)) = (&mut expected.pages, &live.pages) {
        if expected.len() != live.len() {
            return Err(Error::UnsupportedEdit);
        }
        for (expected, live) in expected.iter_mut().zip(live) {
            reconcile_layers(&mut expected.children, &live.children, &mut edits)?;
        }
    }
    if &expected != live {
        return Err(Error::UnsupportedEdit);
    }
    Ok(edits)
}

fn reconcile_layers<'a>(
    expected: &mut [PenNode],
    live: &'a [PenNode],
    edits: &mut Vec<LinkedPenEdit<'a>>,
) -> Result<(), Error> {
    if expected.len() != live.len() {
        return Err(Error::UnsupportedEdit);
    }
    for (expected, live) in expected.iter_mut().zip(live) {
        if expected.id_str() != live.id_str() {
            return Err(Error::UnsupportedEdit);
        }
        match (&mut *expected, live) {
            (PenNode::Ref(was), PenNode::Ref(now))
                if was.target == now.target && was.target.contains(':') =>
            {
                let position = if (was.base.x, was.base.y) != (now.base.x, now.base.y) {
                    Some(now.base.x.zip(now.base.y).ok_or(Error::UnsupportedEdit)?)
                } else {
                    None
                };
                let name = if was.base.name != now.base.name {
                    Some(now.base.name.as_deref().ok_or(Error::UnsupportedEdit)?)
                } else {
                    None
                };
                if position.is_some() || name.is_some() {
                    was.base.x = now.base.x;
                    was.base.y = now.base.y;
                    was.base.name.clone_from(&now.base.name);
                    edits.push(LinkedPenEdit::UpdateReference {
                        instance_id: &now.base.id,
                        expected_target: &now.target,
                        position,
                        name,
                    });
                }
            }
            (PenNode::Text(was), PenNode::Text(now)) if was.content != now.content => {
                let (TextContent::Plain(_), TextContent::Plain(content)) =
                    (&was.content, &now.content)
                else {
                    return Err(Error::UnsupportedEdit);
                };
                was.content.clone_from(&now.content);
                edits.push(LinkedPenEdit::SetLocalText {
                    node_id: &now.base.id,
                    content,
                });
            }
            _ => {}
        }
        // Inline children of refs are override content, not local text or
        // nested instance edit targets.
        if !matches!(live, PenNode::Ref(_)) && expected.children().is_some() {
            if let (Some(expected), Some(live)) = (expected.children_mut(), live.children()) {
                reconcile_layers(expected, live, edits)?;
            }
        }
    }
    Ok(())
}
