//! Layout provenance for a fixed-geometry Browser import. A badge describes
//! the source layout without enabling a solver on already measured boxes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportLayout {
    Stack,
    Row,
    Column,
    Grid,
}

impl ImportLayout {
    pub fn from_css(display: &str, direction: &str) -> Self {
        match display {
            "flex" | "inline-flex" if direction.starts_with("column") => Self::Column,
            "flex" | "inline-flex" => Self::Row,
            "grid" | "inline-grid" => Self::Grid,
            _ => Self::Stack,
        }
    }

    pub fn role(self) -> &'static str {
        match self {
            Self::Stack => "openpencil:browser-import:stack",
            Self::Row => "openpencil:browser-import:row",
            Self::Column => "openpencil:browser-import:column",
            Self::Grid => "openpencil:browser-import:grid",
        }
    }

    pub fn from_role(role: &str) -> Option<Self> {
        Some(match role.strip_prefix("openpencil:browser-import:")? {
            "stack" => Self::Stack,
            "row" => Self::Row,
            "column" => Self::Column,
            "grid" => Self::Grid,
            _ => return None,
        })
    }
}
