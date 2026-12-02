//! Transport-free identity of a Shader catalogue control.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderCatalogAction {
    Example,
    AddFill,
    Effect,
    CopyFill,
}

impl ShaderCatalogAction {
    pub const ALL: [Self; 4] = [Self::Example, Self::AddFill, Self::Effect, Self::CopyFill];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShaderCatalogControl {
    /// Zero-based tile ordinal in the versioned catalogue, including the hero.
    pub entry: usize,
    /// None identifies the tile body, not one of its four revealed buttons.
    pub button: Option<ShaderCatalogAction>,
}

impl ShaderCatalogControl {
    pub fn resolve(self, has_selection: bool) -> ShaderCatalogAction {
        self.button.unwrap_or(if has_selection {
            ShaderCatalogAction::AddFill
        } else {
            ShaderCatalogAction::Example
        })
    }
}
