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
    if state.editor_ui.slides_panel.tab != LeftPanelTab::Libraries
        || !available(state, now)
        || !owns_point(state, point, w, h)
    {
        return false;
    }
    let Some(scope) = state
        .editor_ui
        .left_assets
        .link_picker(state.document_generation())
    else {
        return false;
    };
    scope.document_epoch == epoch
        && Panel::resolve(state, w, h).and_then(|panel| panel.hit(point)) == Some(picker_id(scope))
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
