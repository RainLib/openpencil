use super::*;
use op_editor_core::{EditorCommand, PenNodeExt};

const FRAME: &str = r##"{"layers":[{"key":"board","parent":null,"node":{"type":"frame","name":"Board","x":96,"y":80,"width":480,"height":300,"fill":"#15243a","layout":"none"}}]}"##;
const FIRST_CHILDREN: &str = r##"{"layers":[{"key":"title","parent":"board","node":{"type":"text","name":"Title","content":"Pulse","x":36,"y":30,"fill":"#ffffff","fontSize":28}},{"key":"back","parent":"board","node":{"type":"rectangle","name":"Back","x":36,"y":96,"width":180,"height":120,"fill":"#347981"}}]}"##;
const FRONT: &str = r##"{"layers":[{"key":"front","parent":"board","node":{"type":"ellipse","name":"Front","x":150,"y":140,"width":92,"height":92,"fill":"#f2ae64"}}]}"##;

#[derive(Default)]
struct EditorSink {
    state: EditorState,
    after_first_write: Option<AbortFlag>,
    applied: Vec<usize>,
}

impl DocSink for EditorSink {
    fn state(&self) -> &EditorState {
        &self.state
    }

    fn apply(&mut self, command: EditorCommand) -> bool {
        let did_write = self.state.apply_canvas_authoring_command(command);
        if did_write {
            self.applied.push(node_count(self.state.active_children()));
            if let Some(abort) = self.after_first_write.take() {
                abort.set();
            }
        }
        did_write
    }

    fn begin_undo_batch(&mut self) {}
    fn end_undo_batch(&mut self) {}
}

fn node_count(nodes: &[jian_ops_schema::node::PenNode]) -> usize {
    nodes
        .iter()
        .map(|node| 1 + node.children().map_or(0, |kids| node_count(kids)))
        .sum()
}

fn end() -> ChatDelta {
    ChatDelta::Done {
        stop_reason: StopReason::EndTurn,
    }
}

#[test]
fn explicit_additive_intent_uses_native_layers_only() {
    for prompt in [
        "Create a top-level freeform frame on the canvas. Then add editable text and an ellipse. Do not create a full page, add an image, or move the camera.",
        "Create editable design layers on the canvas. Start by creating one dark blue frame. Leave all previously created layers on the canvas, but do not select, focus, or move the camera.",
        "Draw a circle here",
        "请在画布创建一个矩形和一个椭圆，不要移动镜头。",
        "Run one canvas validation test. In one batch insert a frame then add a rectangle inside a missing parent.",
    ] {
        assert!(requests_native_layers(prompt), "{prompt}");
    }
    for prompt in [
        "How do I create a rectangle on the canvas?",
        "Can you explain how to add a frame to the canvas?",
        "Create a text summary of the last release",
        "Create a mobile app; inside the app add a frame",
        "Move the selected frame, then add a circle to it on the canvas",
        "Add a frame with a gradient and background image to the canvas",
        "Don't add a rectangle to the canvas.",
        "请问如何在画布上添加一个矩形？",
        "在画布设计一套移动应用界面并添加椭圆。",
    ] {
        assert!(!requests_native_layers(prompt), "{prompt}");
    }
}

#[test]
fn commits_split_lines_in_order_and_undoes_by_actual_write() {
    let (tx, _rx) = mpsc::channel();
    let mut sink = EditorSink::default();
    let camera = sink.state.viewport;
    let text = format!("{FRAME}\n{FIRST_CHILDREN}\n{FRONT}");
    let input = [
        ChatDelta::TextDelta(text[..20].to_owned()),
        ChatDelta::TextDelta(text[20..FRAME.len() + 13].to_owned()),
        ChatDelta::TextDelta(text[FRAME.len() + 13..].to_owned()),
        end(),
    ];
    let result = write_layers(input, &mut sink, &AbortFlag::new(), &tx).unwrap();
    assert_eq!(result.total_nodes, 4);
    assert_eq!(sink.applied, [1, 3, 4]);
    assert_eq!(sink.state.viewport, camera);
    let children = sink.state.active_children()[0].children().unwrap();
    let names = children
        .iter()
        .map(|node| node.base().name.as_deref().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["Front", "Back", "Title"],
        "canonical front-to-back order"
    );
    for left in [3, 1, 0] {
        assert!(sink.state.undo());
        assert_eq!(node_count(sink.state.active_children()), left);
    }
}

#[test]
fn invalid_parent_does_not_apply_any_layer_in_its_step() {
    let (tx, _rx) = mpsc::channel();
    let mut sink = EditorSink::default();
    let invalid_step = FIRST_CHILDREN.replace(
        "\"back\",\"parent\":\"board\"",
        "\"back\",\"parent\":\"missing-id\"",
    );
    let input = [
        ChatDelta::TextDelta(format!("{FRAME}\n{invalid_step}\n{FRONT}")),
        end(),
    ];
    let result = write_layers(input, &mut sink, &AbortFlag::new(), &tx);
    assert!(result.unwrap_err().to_string().contains("missing-id"));
    assert_eq!(sink.applied, [1]);
    assert_eq!(node_count(sink.state.active_children()), 1);
    assert!(sink.state.undo());
    assert!(!sink.state.undo());
}

#[test]
fn cancellation_rejects_even_a_complete_already_buffered_next_step() {
    let (tx, _rx) = mpsc::channel();
    let abort = AbortFlag::new();
    let mut sink = EditorSink {
        after_first_write: Some(abort.clone()),
        ..Default::default()
    };
    let input = [
        ChatDelta::TextDelta(format!("{FRAME}\n{FIRST_CHILDREN}\n{FRONT}\n")),
        end(),
    ];
    assert!(matches!(
        write_layers(input, &mut sink, &abort, &tx),
        Err(OrchestratorError::Aborted)
    ));
    assert_eq!(sink.applied, [1]);
    assert_eq!(node_count(sink.state.active_children()), 1);
}

#[test]
fn truncation_does_not_apply_unconfirmed_last_line() {
    let (tx, _rx) = mpsc::channel();
    let mut sink = EditorSink::default();
    let input = [
        ChatDelta::TextDelta(format!("{FRAME}\n{FIRST_CHILDREN}")),
        ChatDelta::Done {
            stop_reason: StopReason::MaxTokens,
        },
    ];
    assert!(write_layers(input, &mut sink, &AbortFlag::new(), &tx).is_err());
    assert_eq!(sink.applied, [1]);
}

#[test]
fn page_intent_and_editable_layout_keep_existing_routes_available() {
    assert!(requests_canvas_page(
        "Create a single editable desktop landing page on this canvas."
    ));
    assert!(requests_canvas_page("请在画布创建一张可编辑的桌面页面。"));
    for prompt in [
        "How do I design an editable landing page?",
        "Create a mobile app",
        "Redesign the existing landing page on the canvas",
        "Create a responsive landing page on the canvas with photos",
        "Create multiple desktop screens on the canvas",
    ] {
        assert!(!requests_canvas_page(prompt), "{prompt}");
    }
    let gradient = r##"{"layers":[{"key":"card","parent":"board","node":{"type":"frame","name":"Card","x":20,"y":30,"width":200,"height":100,"layout":"vertical","gap":8,"padding":[10,12],"alignItems":"start","clipContent":true,"fill":{"type":"linear_gradient","angle":90,"stops":[{"offset":0,"color":"#234567"},{"offset":1,"color":"#abcdef"}]}}},{"key":"label","parent":"card","node":{"type":"text","name":"Label","x":0,"y":0,"content":"Forest","fontSize":20,"textAlign":"left","letterSpacing":0.5}}]}"##;
    let (tx, _) = mpsc::channel();
    let mut sink = EditorSink::default();
    let input = [ChatDelta::TextDelta(format!("{FRAME}\n{gradient}")), end()];
    assert_eq!(
        write_layers(input, &mut sink, &AbortFlag::new(), &tx)
            .unwrap()
            .total_nodes,
        3
    );
    let card = &sink.state.active_children()[0].children().unwrap()[0];
    let json = serde_json::to_value(card).unwrap();
    assert_eq!(json["fill"][0]["stops"][1]["color"], "#abcdef");
    assert_eq!(json["layout"], "vertical");
    assert_eq!(json["children"][0]["content"], "Forest");
    assert!(sink.state.undo());
    assert_eq!(node_count(sink.state.active_children()), 1);
    assert!(super::paint::drawing_fill(serde_json::json!({"type":"radial_gradient","stops":[{"offset":1,"color":"#123"},{"offset":0,"color":"#456"}]})).is_none());
}
