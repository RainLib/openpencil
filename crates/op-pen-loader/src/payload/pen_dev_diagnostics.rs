//! Diagnostics for pen.dev semantics outside the canonical `.op` schema.

use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PenDevImportDiagnostic {
    /// JSON Pointer into the source file, before lifting pages or reordering layers.
    pub path: String,
    pub node_id: Option<String>,
    pub issue: PenDevImportIssue,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PenDevImportIssue {
    ScriptFrame,
    BrowserProjection { unsupported: Vec<&'static str> },
    VariantsFrame,
    VariantMemberAxesIgnored,
    VariantSelectionIgnored { target: String },
    UnsupportedNodeFrame { node_type: String },
    ExternalComponentNotLoaded { target: String, library_uri: String },
}

impl fmt::Display for PenDevImportDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("pen.dev layer")?;
        if let Some(id) = &self.node_id {
            write!(f, " {id:?}")?;
        }
        write!(f, " at {}: ", self.path)?;
        match &self.issue {
            PenDevImportIssue::ScriptFrame => f.write_str(
                "script imported as a static frame; the pen.dev pencil.input and returned-layer interface is not supported. The script URI stays as inert metadata. JavaScript is not loaded or executed, and input overrides are not imported",
            ),
            PenDevImportIssue::BrowserProjection { unsupported } => {
                f.write_str("browser imported as an authored OpenPencil Browser layer. No page was loaded during import and writing back the native Pen Browser type is not supported")?;
                if !unsupported.is_empty() {
                    write!(f, ". Preview/import limits: {}", unsupported.join(", "))?;
                }
                Ok(())
            }
            PenDevImportIssue::VariantsFrame => f.write_str(
                "could not import the variant rules; their source layers are kept in a static frame",
            ),
            PenDevImportIssue::VariantMemberAxesIgnored => {
                f.write_str("variant member imported without axis values")
            }
            PenDevImportIssue::VariantSelectionIgnored { target } => write!(
                f,
                "component link to {target:?} kept without variant selection"
            ),
            PenDevImportIssue::UnsupportedNodeFrame { node_type } => write!(
                f,
                "unsupported node type {node_type:?} imported as a static frame with its layers"
            ),
            PenDevImportIssue::ExternalComponentNotLoaded {
                target,
                library_uri,
            } => write!(
                f,
                "component link to {target:?} kept but external library {library_uri:?} was not loaded"
            ),
        }
    }
}
