//! Native linked-library rows. These come from the active file session, not
//! the kit browser or the renderer's expanded document.

use op_editor_core::editor_ui_state::left_assets::{
    linked_library_pick_allowed, LinkedAssetLibrary,
};

use super::*;

pub(super) fn row_id(library: bool, key: &str) -> u64 {
    // Preserve the existing local and kit identities while reserving another
    // namespace for external rows.
    (super::row_id(library, key) & !(1 << 47)) | (1 << 46)
}

pub(super) fn picker_id(scope: LinkedLibraryPickScope) -> u64 {
    let bit = LeftAssetsState::LINK_PICKER_ROW_BIT;
    HIT_PREFIX | bit | (scope.ticket & (bit - 1))
}

pub(super) fn missing_row_id(target: &MissingLinkedLibrary) -> u64 {
    let mut hash = DefaultHasher::new();
    target.hash(&mut hash);
    let bit = LeftAssetsState::LOCATE_LIBRARY_ROW_BIT;
    HIT_PREFIX | bit | (hash.finish() & (bit - 1))
}

pub fn file_name(relative_uri: &str) -> &str {
    relative_uri
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(relative_uri)
}

pub fn linked_picker_surface_available(state: &EditorState, now: u64) -> bool {
    available(state, now)
        && state.editor_ui.slides_panel.tab == LeftPanelTab::Libraries
        && linked_library_pick_allowed(state)
}

/// Skip blur-committing drafts for this target without changing the order
/// in which higher overlays receive the native press.
pub fn link_picker_at(
    state: &EditorState,
    epoch: u64,
    point: Point2D,
    w: f32,
    h: f32,
    now: u64,
) -> bool {
    if !available(state, now)
        || state.editor_ui.slides_panel.tab != LeftPanelTab::Libraries
        || !owns_point(state, point, w, h)
    {
        return false;
    }
    Panel::resolve(state, w, h).is_some_and(|panel| {
        if panel.missing_library_at(point) {
            return true;
        }
        panel.hit(point).is_some_and(|id| {
            panel.rows.iter().any(|row| {
                matches!(row.item, Item::LinkedHeading(scope) if scope.document_epoch == epoch)
                    && row.item.id() == Some(id)
            })
        })
    })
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
    pub(super) fn missing_library_at(&self, point: Point2D) -> bool {
        contains(self.list, point)
            && self.visible_rows().any(|(row, rect)| {
                matches!(row.item, Item::MissingLibrary { .. }) && contains(rect, point)
            })
    }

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
        let picker = state
            .editor_ui
            .left_assets
            .link_picker(state.document_generation())
            .filter(|_| linked_library_pick_allowed(state));
        if libraries.is_empty() && picker.is_none() {
            return;
        }
        self.push(
            picker.map_or(Item::Heading, Item::LinkedHeading),
            t(state, "leftAssets.linkedLibraries"),
            None,
        );
        for library in libraries {
            if library.available {
                self.push(
                    Item::LinkedLibrary(library.alias.clone()),
                    label(library),
                    Some(library.components.len().to_string()),
                );
            } else {
                self.push(
                    Item::MissingLibrary {
                        alias: library.alias.clone(),
                        relative_uri: library.relative_uri.clone(),
                        target: picker.map(|scope| MissingLinkedLibrary {
                            scope,
                            alias: library.alias.clone(),
                            relative_uri: library.relative_uri.clone(),
                        }),
                    },
                    file_name(&library.relative_uri),
                    None,
                );
            }
        }
    }
}
