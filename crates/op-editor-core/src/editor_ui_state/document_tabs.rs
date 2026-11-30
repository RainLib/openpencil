//! Desktop-owned document sessions projected into the editor chrome.
//! None of these records are part of a document's serialized contents.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocumentTabId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentTab {
    pub id: DocumentTabId,
    pub title: String,
    pub edited: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentTabStrip {
    pub active: DocumentTabId,
    pub tabs: Vec<DocumentTab>,
}

/// Paint-only movement. The desktop tab ledger changes order on release.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DocumentTabDragPreview {
    pub id: DocumentTabId,
    pub target_index: usize,
    pub delta_x: f32,
}
