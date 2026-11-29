//! Cold browser-local Figma conversion. No editor or CanvasKit types cross
//! this module boundary. Hosts install canonical JSON through their loader.

use jian_ops_schema::node::PenNode;
use serde::Serialize;
use wasm_bindgen::prelude::*;

mod temp_writer;
pub use temp_writer::FigmaTempWriter;

#[derive(Serialize)]
struct ClipboardDocument {
    version: &'static str,
    children: Vec<PenNode>,
}

fn clipboard_document(children: Vec<PenNode>) -> Result<String, temp_writer::FigmaTempError> {
    let document = temp_writer::externalized_document(ClipboardDocument {
        version: "1",
        children,
    })?;
    serde_json::to_string(&document)
        .map_err(|error| temp_writer::FigmaTempError::Serialize(error.to_string()))
}

/// A recognized Figma paste with no usable nodes has no output. Never
/// convert that payload as ordinary HTML.
#[wasm_bindgen(js_name = figmaClipboardSource)]
pub fn figma_clipboard_source(html: &str) -> Result<Option<String>, JsValue> {
    let Some(data) = op_figma::extract_figma_clipboard_data(html) else {
        return Ok(None);
    };
    let result = op_figma::figma_clipboard_to_nodes(&data.buffer, Some(html));
    if result.nodes.is_empty() {
        return Ok(None);
    }
    clipboard_document(result.nodes)
        .map(Some)
        .map_err(|error| JsValue::from_str(&error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_document_preserves_tree_order_precision_and_image_table() {
        let image = format!("data:image/png;base64,{}", "A".repeat(5_000));
        let nodes: Vec<PenNode> = serde_json::from_value(serde_json::json!([
            {"type":"rectangle","id":"shape","x":3.000000000000001,"width":25.2},
            {"type":"image","id":"a","src":image},
            {"type":"image","id":"b","src":image},
        ]))
        .unwrap();
        let source = clipboard_document(nodes.clone()).unwrap();
        assert_eq!(source.matches(&image).count(), 1);
        assert_eq!(
            op_pen_loader::load_canonical(&source)
                .unwrap()
                .value
                .children,
            nodes
        );
    }

    #[test]
    fn malformed_clipboard_has_no_nodes() {
        assert!(figma_clipboard_source("<b>figmeta with no data</b>")
            .unwrap()
            .is_none());
    }
}
