//! Byte-identical compact Pen JSON for browser sync, snapshots, and node lists.
//!
//! The serializer's writer is part of its Rust type. Using `Vec<u8>` for
//! uncapped snapshots and a different writer for the live-sync limit linked
//! two versions of the recursive Pen node serializers into Web Wasm. Limits
//! here are values on one writer, so both paths can share the same code.

use std::io::{self, Write};

use jian_ops_schema::{node::PenNode, PenDocument};
use serde::Serialize;

#[derive(Debug, PartialEq, Eq)]
pub enum CompactPenJsonError {
    LimitExceeded,
    SerializationFailed,
}

/// Serialize a typed document using ordinary compact Serde field order.
/// `None` keeps explicit host snapshots uncapped. A live-sync caller can
/// stop serialization at its own byte limit before an oversized allocation.
#[inline(never)]
pub fn document(
    doc: &PenDocument,
    max_bytes: Option<usize>,
) -> Result<String, CompactPenJsonError> {
    encode(doc, max_bytes)
}

/// Preserve the same compact bytes used by generator output fingerprints and
/// codegen's referenced components without linking a second Web node encoder.
pub fn nodes(nodes: &[PenNode]) -> Result<String, CompactPenJsonError> {
    #[cfg(target_arch = "wasm32")]
    {
        encode_nodes(NodeList::Owned(nodes))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        serde_json::to_string(nodes).map_err(|_| CompactPenJsonError::SerializationFailed)
    }
}

/// Serialize selected roots in their existing order without cloning nodes.
pub fn node_refs(nodes: &[&PenNode]) -> Result<String, CompactPenJsonError> {
    #[cfg(target_arch = "wasm32")]
    {
        encode_nodes(NodeList::Borrowed(nodes))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        serde_json::to_string(nodes).map_err(|_| CompactPenJsonError::SerializationFailed)
    }
}

#[cfg(any(target_arch = "wasm32", test))]
enum NodeList<'a> {
    Owned(&'a [PenNode]),
    Borrowed(&'a [&'a PenNode]),
}

#[cfg(any(target_arch = "wasm32", test))]
impl Serialize for NodeList<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;

        let count = match self {
            Self::Owned(nodes) => nodes.len(),
            Self::Borrowed(nodes) => nodes.len(),
        };
        let mut seq = serializer.serialize_seq(Some(count))?;
        match self {
            Self::Owned(nodes) => {
                for node in *nodes {
                    seq.serialize_element(node)?;
                }
            }
            Self::Borrowed(nodes) => {
                for &node in *nodes {
                    seq.serialize_element(node)?;
                }
            }
        }
        seq.end()
    }
}

#[cfg(any(target_arch = "wasm32", test))]
#[inline(never)]
fn encode_nodes(nodes: NodeList<'_>) -> Result<String, CompactPenJsonError> {
    encode(&nodes, None)
}

fn encode<T: Serialize + ?Sized>(
    value: &T,
    max_bytes: Option<usize>,
) -> Result<String, CompactPenJsonError> {
    let mut writer = JsonWriter::new(max_bytes);
    serde_json::to_writer(&mut writer, value).map_err(|_| {
        if writer.exceeded {
            CompactPenJsonError::LimitExceeded
        } else {
            CompactPenJsonError::SerializationFailed
        }
    })?;
    String::from_utf8(writer.bytes).map_err(|_| CompactPenJsonError::SerializationFailed)
}

struct JsonWriter {
    bytes: Vec<u8>,
    max_bytes: usize,
    exceeded: bool,
}

impl JsonWriter {
    fn new(max_bytes: Option<usize>) -> Self {
        Self {
            // Match the live-sync writer and Serde's uncapped to_string.
            bytes: Vec::with_capacity(if max_bytes.is_some() { 0 } else { 128 }),
            max_bytes: max_bytes.unwrap_or(usize::MAX),
            exceeded: false,
        }
    }
}

impl Write for JsonWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.write_all(bytes)?;
        Ok(bytes.len())
    }

    // Keep the size check and Vec growth out of the per-field serializers.
    #[inline(never)]
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.bytes.len().saturating_add(bytes.len()) > self.max_bytes {
            self.exceeded = true;
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "sync document exceeds limit",
            ));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multi_page_document() -> PenDocument {
        serde_json::from_str(
            r#"{"version":"1.0.0","name":"café \"画板\"","pages":[
                {"id":"p","name":"Page","children":[
                    {"id":"a","type":"frame","width":100,"height":100,"children":[
                        {"id":"t","type":"text","content":"hi\n🖼"}]},
                    {"id":"b","type":"rectangle","width":10,"height":10}
                ]}] }"#,
        )
        .expect("multi-page fixture")
    }

    #[test]
    fn document_retains_standard_bytes_and_an_exact_cap() {
        let doc = multi_page_document();
        let expected = serde_json::to_string(&doc).unwrap();
        assert_eq!(document(&doc, None).unwrap(), expected);
        assert_eq!(document(&doc, Some(expected.len())).unwrap(), expected);
        assert_eq!(
            document(&doc, Some(expected.len() - 1)),
            Err(CompactPenJsonError::LimitExceeded)
        );
    }

    #[test]
    fn web_node_serializer_retains_bytes_for_owned_and_selected_roots() {
        let doc = multi_page_document();
        let children = &doc.pages.as_ref().unwrap()[0].children;
        let selected = [&children[1], &children[0]];
        assert_eq!(
            encode_nodes(NodeList::Owned(children)).unwrap(),
            serde_json::to_string(children).unwrap()
        );
        assert_eq!(
            encode_nodes(NodeList::Borrowed(&selected)).unwrap(),
            serde_json::to_string(&selected).unwrap()
        );
        assert_eq!(encode_nodes(NodeList::Borrowed(&[])).unwrap(), "[]");
    }

    #[test]
    fn limit_rejects_a_chunk_without_appending_it() {
        let mut writer = JsonWriter::new(Some(4));
        writer.write_all(b"1234").unwrap();
        assert_eq!(
            writer.write_all(b"5").unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
        assert!(writer.exceeded);
        assert_eq!(writer.bytes, b"1234");
    }
}
