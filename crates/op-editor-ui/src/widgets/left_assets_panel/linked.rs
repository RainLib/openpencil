//! Native linked-library rows. These come from the active file session, not
//! the kit browser or the renderer's expanded document.

use op_editor_core::editor_ui_state::left_assets::LinkedAssetLibrary;

use super::*;

pub(super) fn row_id(library: bool, key: &str) -> u64 {
    // Preserve the existing local and kit identities while reserving another
    // namespace for external rows.
    (super::row_id(library, key) & !(1 << 47)) | (1 << 46)
}

fn libraries(state: &EditorState) -> &[LinkedAssetLibrary] {
    state
        .editor_ui
        .left_assets
        .linked_libraries(state.document_generation())
}

fn label(library: &LinkedAssetLibrary) -> String {
    format!("{} ({})", library.relative_uri, library.alias)
}

impl Panel {
    pub(super) fn linked_components(&mut self, state: &EditorState, terms: &str) {
        for library in libraries(state).iter().filter(|library| library.available) {
            let label = label(library);
            let source = label.to_lowercase();
            let mut matching: Vec<_> = library
                .components
                .iter()
                .filter_map(|component| {
                    let name = component.name.to_lowercase();
                    terms
                        .split_whitespace()
                        .all(|term| name.contains(term) || source.contains(term))
                        .then_some((component, name))
                })
                .collect();
            if matching.is_empty() {
                continue;
            }
            matching.sort_unstable_by(|(a, name), (b, other)| {
                name.cmp(other).then_with(|| a.target.cmp(&b.target))
            });
            self.push(Item::Heading, label, None);
            for (component, _) in matching {
                self.push(
                    Item::Origin(ComponentOrigin::Linked(component.target.clone())),
                    &component.name,
                    None,
                );
            }
        }
    }

    pub(super) fn linked_libraries(&mut self, state: &EditorState) {
        let libraries = libraries(state);
        if libraries.is_empty() {
            return;
        }
        self.push(Item::Heading, t(state, "leftAssets.linkedLibraries"), None);
        for library in libraries {
            let detail = if library.available {
                library.components.len().to_string()
            } else {
                t(state, "leftAssets.unavailableLibrary").to_owned()
            };
            self.push(
                Item::LinkedLibrary(library.alias.clone()),
                label(library),
                Some(detail),
            );
        }
    }
}
