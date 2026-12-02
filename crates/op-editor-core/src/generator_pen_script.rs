//! Inert metadata for an imported Pen Script node. Deliberately not a
//! GeneratorSpec: opening the document must never resolve or run this URI.

use serde::{Deserialize, Serialize};

const PREFIX: &str = "op:pen-script-import ";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PenScriptFallback {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_uri: Option<String>,
}

impl PenScriptFallback {
    pub fn to_explain(&self) -> String {
        format!(
            "{PREFIX}{}",
            serde_json::to_string(self).expect("script metadata serializes")
        )
    }

    pub fn from_explain(explain: &str) -> Option<Self> {
        serde_json::from_str(explain.strip_prefix(PREFIX)?).ok()
    }
}
