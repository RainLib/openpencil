//! A screen-reader-visible DOM mirror of the opaque CanvasKit canvas.
//! A clipped (not hidden) node carries the shared AccessKit role, label,
//! and keyboard order for its corresponding editor control.
//!
//! ## Why this module is platform-only (no `WidgetHost`)
//!
//! It depends solely on `accesskit` + `web-sys`, so it compile-checks
//! under BOTH the production `canvaskit` feature and the wasm32-clean
//! `web` stub feature. The host-side enumeration that *produces* the
//! `TreeUpdate` (and routes DOM events back into editor state) lives in
//! `widget_host/a11y_bridge.rs`, which is `canvaskit`-only because it
//! pulls `op-editor-core`.
//!
//! ## Update strategy
//!
//! Reconcile by NodeId when the tree changes. A moving dock changes its
//! bounds every frame without replacing its focused DOM control.
//!
//! Under the `web` stub feature the mirror compiles for CI coverage but
//! has no caller (the host enumeration is `canvaskit`-only), so its public
//! surface reads as dead code there — silenced below.
#![cfg_attr(not(feature = "canvaskit"), allow(dead_code))]

use std::collections::HashMap;

use accesskit::{NodeId, Role, TreeUpdate};
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement};

use crate::ime_input::{SEARCH_COMPOSITION_ATTR, SEARCH_VALUE_ATTR};
use op_editor_ui::accessibility_regions::{
    composer_context_a11y as context, composer_model_a11y as model, is_ascii_motion_focus,
    is_ascii_motion_text_focus, is_file_menu_id, is_gradient_picker_control,
    is_pinned_chat_header_control, is_rail_menu_root, is_team_roster_control, is_zoom_menu_id,
    left_assets_a11y_ids as assets, pinned_composer_footer_focus, scale_a11y_ids as scale,
    slides_a11y_ids as slides, DASHBOARD_DIALOG_ID, DASHBOARD_TRIGGER_ID, EDITOR_NAV_INPUT_ID,
    EDITOR_NAV_PANEL_ID, FILE_MENU_ID, FILE_MENU_TRIGGER_ID, GOODIES_DIALOG_ID, GOODIES_TRIGGER_ID,
    MOVE_TOOLS_TRIGGER_ID, RUN_SETTINGS_DIALOG_ID, RUN_SETTINGS_SEARCH_ID, ZOOM_MENU_ID,
    ZOOM_TRIGGER_ID,
};

/// `data-*` attribute holding the stable `accesskit::NodeId` of a mirror
/// element. The event-routing layer reads it back to map a DOM event to a
/// host action.
pub(crate) const NODE_ID_ATTR: &str = "data-op-a11y-id";

/// The id of the mirror container element appended next to the canvas.
const CONTAINER_ID: &str = "op-a11y-mirror";

/// Standard screen-reader-only style: zero-area, clipped, off-screen, but
/// NOT `display:none` (which would drop it from the accessibility tree).
/// Applied to the container; children inherit visibility via the same
/// clip on the container box.
const SR_ONLY_STYLE: &str = "position:absolute;width:1px;height:1px;\
padding:0;margin:-1px;overflow:hidden;clip:rect(0 0 0 0);\
clip-path:inset(50%);white-space:nowrap;border:0;left:0;top:0;";

/// The hidden ARIA DOM mirror. Owns the container element and the live
/// `NodeId → element` map, shared with event routing.
pub(crate) struct A11yDomMirror {
    document: Document,
    container: HtmlElement,
    /// NodeId → stable focusable mirror element, retained
    /// so event routing can resolve a DOM target back to its NodeId.
    elements: HashMap<NodeId, HtmlElement>,
    /// Hash of the last tree we rendered. The CanvasKit mount calls `update`
    /// after every repaint (caret blink, hover); skip unchanged trees.
    /// `None` until the first build.
    signature: Option<u64>,
}

impl A11yDomMirror {
    /// Create the mirror container and append it as a sibling of `canvas`
    /// (or, failing that, to `<body>`). Returns `None` only if the DOM is
    /// unreachable (non-browser host).
    pub(crate) fn create(canvas: &web_sys::HtmlCanvasElement) -> Option<Self> {
        let document = canvas
            .owner_document()
            .or_else(|| web_sys::window().and_then(|w| w.document()))?;

        // Reuse an existing container across re-mounts so we don't leak a
        // second hidden tree onto the page.
        let container: HtmlElement = match document.get_element_by_id(CONTAINER_ID) {
            Some(el) => {
                let el = el.dyn_into::<HtmlElement>().ok()?;
                el.set_inner_html("");
                el
            }
            None => {
                let el = document.create_element("div").ok()?;
                el.set_id(CONTAINER_ID);
                let el: HtmlElement = el.dyn_into::<HtmlElement>().ok()?;
                let _ = el.set_attribute("style", SR_ONLY_STYLE);
                // `role=application` tells the screen reader this subtree is
                // an interactive app surface, not a document to be read
                // linearly — so arrow keys reach the canvas shortcuts.
                let _ = el.set_attribute("role", "application");
                let _ = el.set_attribute("aria-label", "OpenPencil editor");
                let _ = el.set_attribute("tabindex", "-1");
                // Insert as a sibling right after the canvas when possible
                // (keeps it adjacent in source order); else append to body.
                if let Some(parent) = canvas.parent_node() {
                    let _ = parent.append_child(&el);
                } else if let Some(body) = document.body() {
                    let _ = body.append_child(&el);
                }
                el
            }
        };

        Some(Self {
            document,
            container,
            elements: HashMap::new(),
            signature: None,
        })
    }

    /// Reconcile the mirror from a freshly assembled `TreeUpdate`.
    ///
    /// Reuses one focusable element per node
    /// (skipping the synthetic root `Window`, which the container already
    /// represents as `role=application`). The map is reconciled so the
    /// event-routing layer can resolve targets.
    pub(crate) fn update(&mut self, tree: &TreeUpdate) {
        let signature = tree_signature(tree);
        if self.signature == Some(signature) {
            return;
        }
        self.signature = Some(signature);

        let was_goodies = self.elements.contains_key(&NodeId(GOODIES_DIALOG_ID));
        let is_goodies = tree.nodes.iter().any(|(id, _)| id.0 == GOODIES_DIALOG_ID);
        let was_dashboard = self.elements.contains_key(&NodeId(DASHBOARD_DIALOG_ID));
        let is_dashboard = tree.nodes.iter().any(|(id, _)| id.0 == DASHBOARD_DIALOG_ID);
        let was_file = self.elements.contains_key(&NodeId(FILE_MENU_ID));
        let was_zoom = self.elements.contains_key(&NodeId(ZOOM_MENU_ID));
        let focus_file = matches!(tree.focus.0, FILE_MENU_ID | FILE_MENU_TRIGGER_ID);
        let focus_zoom = tree.focus.0 == ZOOM_MENU_ID;
        let focus_stroke_edge =
            op_editor_ui::accessibility_regions::is_mixed_stroke_edge_focus(tree.focus.0);
        let run_settings = tree
            .nodes
            .iter()
            .any(|(id, _)| id.0 == RUN_SETTINGS_DIALOG_ID);
        let search_id = NodeId(EDITOR_NAV_INPUT_ID);
        let is_search = tree.nodes.iter().any(|(id, _)| *id == search_id);
        let was_search = self.elements.contains_key(&search_id);
        for id in [search_id, NodeId(model::SEARCH)] {
            if self.elements.contains_key(&id) && !tree.nodes.iter().any(|(next, _)| *next == id) {
                self.release_editor_search_input(id);
            }
        }
        let menu = |id: NodeId| is_rail_menu_root(id.0);
        let was_rail_menu = self.elements.keys().copied().any(menu);
        let is_rail_menu = tree.nodes.iter().any(|(id, _)| menu(*id));
        let focused_id = self.document.active_element().and_then(|element| {
            self.container
                .contains(element.dyn_ref::<web_sys::Node>())
                .then(|| Self::node_id_for_target(&element))
                .flatten()
        });
        let inspector_focus = |id| {
            op_editor_ui::accessibility_regions::is_inspector_alignment_focus(id)
                || op_editor_ui::accessibility_regions::is_path_context_focus(id)
                || op_editor_ui::accessibility_regions::is_path_appearance_focus(id)
                || is_ascii_motion_focus(id)
                || scale::owns_focus(id)
        };

        // Remove obsolete nodes from their actual parent, including modal children.
        let root_id = tree.tree.as_ref().map(|t| t.root);
        self.elements.retain(|id, el| {
            let keep = tree.nodes.iter().any(|(next, node)| {
                next == id
                    && Some(*next) != root_id
                    && el.get_attribute("role").as_deref() == Some(aria_role_for(node.role()))
            });
            if !keep {
                if let Some(parent) = el.parent_node() {
                    let _ = parent.remove_child(el);
                }
            }
            keep
        });
        for (id, node) in &tree.nodes {
            if Some(*id) == root_id {
                continue;
            }
            if let Some(el) = self.elements.get(id) {
                Self::update_node_element(el, node);
            } else if let Some(el) = self.build_node_element(*id, node) {
                self.elements.insert(*id, el);
            }
        }
        for (id, node) in &tree.nodes {
            if Some(*id) == root_id {
                self.reconcile_children(&self.container, node.children().iter().copied());
            } else if let Some(parent) = self.elements.get(id) {
                self.reconcile_children(parent, node.children().iter().copied());
            }
        }
        if !tree.nodes.iter().any(|(id, _)| Some(*id) == root_id) {
            self.reconcile_children(&self.container, tree.nodes.iter().map(|(id, _)| *id));
        }

        // Only the current, visible slide participates in sequential Tab.
        // Other rows remain actionable by arrows or assistive technology.
        if let Some((_, list)) = tree.nodes.iter().find(|(id, _)| id.0 == slides::TREE) {
            if let Some(el) = self.elements.get(&NodeId(slides::TREE)) {
                let _ = el.set_attribute("tabindex", "-1");
            }
            for row in list.children() {
                if let Some(el) = self.elements.get(row) {
                    let _ = el.set_attribute(
                        "tabindex",
                        if Some(*row) == list.active_descendant() {
                            "0"
                        } else {
                            "-1"
                        },
                    );
                }
            }
        }

        // Active dialogs own focus. The ordinary dock preserves browser
        // focus while it animates. Goodies pointer dismissals go to the editor.
        if was_goodies
            && !is_goodies
            && !is_dashboard
            && !run_settings
            && !is_search
            && !is_rail_menu
            && !focus_file
            && !focus_zoom
            && tree.focus.0 != GOODIES_TRIGGER_ID
        {
            let _ = self.container.focus();
            return;
        }
        if (run_settings && tree.focus.0 == RUN_SETTINGS_SEARCH_ID
            || tree.focus.0 == assets::SEARCH_ID
            || op_editor_ui::accessibility_regions::is_path_context_text_focus(tree.focus.0)
            || op_editor_ui::accessibility_regions::is_path_appearance_text_focus(tree.focus.0)
            || is_ascii_motion_text_focus(tree.focus.0)
            || scale::text_focus(tree.focus.0))
            && self
                .document
                .active_element()
                .is_some_and(|element| element.id() == "op-ime-input")
        {
            return;
        }
        let focus = if was_goodies
            || is_goodies
            || was_dashboard
            || is_dashboard
            || run_settings
            || is_search
            || model::owns_id(tree.focus.0)
            || context::owns_id(tree.focus.0)
            || pinned_composer_footer_focus(tree)
            || is_rail_menu
            || focus_file
            || focus_zoom
            || focus_stroke_edge
            || is_gradient_picker_control(tree.focus.0)
            || inspector_focus(tree.focus.0)
            || focused_id.is_some_and(|id| inspector_focus(id.0))
            || slides::is_control(tree.focus.0)
            || focused_id.is_some_and(|id| slides::is_control(id.0))
            || assets::owns_focus(tree.focus.0)
            || is_team_roster_control(tree.focus.0)
            || focused_id.is_some_and(|id| is_team_roster_control(id.0))
            || is_pinned_chat_header_control(tree.focus.0)
            || focused_id.is_some_and(|id| is_pinned_chat_header_control(id.0))
        {
            self.elements.get(&tree.focus)
        } else if was_search || was_zoom || was_file {
            // Leaving search returns to the editor keyboard domain. Do not
            // restore a rail button or focus the outgoing visual shell.
            None
        } else if was_rail_menu {
            self.elements.get(&tree.focus)
        } else {
            focused_id.and_then(|id| {
                self.elements
                    .get(&id)
                    .or_else(|| self.elements.get(&tree.focus))
            })
        };
        if let Some(el) = focus {
            if !self
                .document
                .active_element()
                .is_some_and(|active| active.is_same_node(Some(el)))
            {
                let _ = el.focus();
            }
        }
    }

    fn release_editor_search_input(&mut self, id: NodeId) {
        let Some(input) = self.elements.remove(&id) else {
            return;
        };
        // A pending commit may be delivered as the browser blurs the input.
        // Mark its old owner without blocking ordinary typing on the next open.
        if input.has_attribute(SEARCH_COMPOSITION_ATTR) {
            let _ = input.set_attribute(SEARCH_COMPOSITION_ATTR, "");
        }
        let _ = input.blur();
        if input.id() != crate::ime_input::INPUT_ID {
            if let Some(parent) = input.parent_node() {
                let _ = parent.remove_child(&input);
            }
            return;
        }
        for attr in [
            NODE_ID_ATTR,
            "role",
            "aria-label",
            "aria-expanded",
            "aria-controls",
            "aria-activedescendant",
            "aria-autocomplete",
            "data-op-bounds",
            SEARCH_VALUE_ATTR,
        ] {
            let _ = input.remove_attribute(attr);
        }
        let _ = input.set_attribute("aria-hidden", "true");
        let _ = input.set_attribute("tabindex", "-1");
        if let Some(input) = input.dyn_ref::<web_sys::HtmlInputElement>() {
            input.set_value("");
        }
        if let Some(parent) = self.container.parent_node() {
            let _ = parent.append_child(&input);
        }
    }

    fn reconcile_children(&self, parent: &HtmlElement, children: impl Iterator<Item = NodeId>) {
        let mut next = parent.first_child();
        for el in children.filter_map(|id| self.elements.get(&id)) {
            // Keep already ordered controls attached through bounds-only
            // repaints, but preserve the semantic modal hierarchy.
            if next
                .as_ref()
                .is_some_and(|node| node.is_same_node(Some(el)))
            {
                next = el.next_sibling();
            } else {
                let _ = parent.insert_before(el, next.as_ref());
            }
        }
    }

    /// Build one focusable mirror element for an accessibility node.
    fn build_node_element(&self, id: NodeId, node: &accesskit::Node) -> Option<HtmlElement> {
        let tag = if node.role() == Role::Button {
            "button"
        } else {
            "div"
        };
        let el: HtmlElement = if is_search_input_id(id) {
            // Reparent the actual input into its semantic dialog/search
            // region. Existing composition listeners stay on the same node.
            self.document
                .get_element_by_id(crate::ime_input::INPUT_ID)?
                .dyn_into()
                .ok()?
        } else {
            self.document.create_element(tag).ok()?.dyn_into().ok()?
        };

        let _ = el.set_attribute("role", aria_role_for(node.role()));
        if tag == "button" {
            let _ = el.set_attribute("type", "button");
        }
        let _ = el.set_attribute("tabindex", "0");
        let _ = el.set_attribute(NODE_ID_ATTR, &id.0.to_string());
        if is_search_input_id(id) {
            let _ = el.remove_attribute("aria-hidden");
            let _ = el.set_attribute("aria-autocomplete", "list");
        } else {
            el.set_id(&mirror_dom_id(id));
        }
        Self::update_node_element(&el, node);
        Some(el)
    }

    fn update_node_element(el: &HtmlElement, node: &accesskit::Node) {
        let is_menu_checkable = matches!(node.role(), Role::MenuItemRadio | Role::MenuItemCheckBox);
        let toggled = node
            .toggled()
            .map(|value| value == accesskit::Toggled::True);
        for (name, value) in [
            ("aria-selected", node.is_selected()),
            ("aria-expanded", node.is_expanded()),
            (
                "aria-multiline",
                (node.role() == Role::MultilineTextInput).then_some(true),
            ),
            ("aria-readonly", node.is_read_only().then_some(true)),
            ("aria-modal", node.is_modal().then_some(true)),
            ("aria-disabled", node.is_disabled().then_some(true)),
            ("aria-pressed", toggled.filter(|_| !is_menu_checkable)),
            ("aria-checked", toggled.filter(|_| is_menu_checkable)),
        ] {
            if let Some(value) = value {
                let _ = el.set_attribute(name, if value { "true" } else { "false" });
            } else {
                let _ = el.remove_attribute(name);
            }
        }
        if let Some(level) = node.level() {
            let _ = el.set_attribute("aria-level", &level.to_string());
        } else {
            let _ = el.remove_attribute("aria-level");
        }
        if Self::node_id_for_target(el.as_ref()).is_some_and(|id| slides::is_row(id.0)) {
            for (attr, value) in [
                ("aria-posinset", node.position_in_set()),
                ("aria-setsize", node.size_of_set()),
            ] {
                if let Some(value) = value {
                    let _ = el.set_attribute(attr, &value.to_string());
                }
            }
        }
        let asset_id = Self::node_id_for_target(el.as_ref()).map(|id| id.0);
        let asset_search = asset_id == Some(assets::SEARCH_ID);
        let property_input = node.role() == Role::MultilineTextInput
            || Self::node_id_for_target(el.as_ref()).is_some_and(|id| {
                op_editor_ui::accessibility_regions::is_path_appearance_text_focus(id.0)
                    || is_ascii_motion_text_focus(id.0)
                    || scale::text_focus(id.0)
            });
        let can_focus = !node.is_disabled()
            && asset_id != Some(assets::LIST_ID)
            && !(node.role() == Role::Label || property_input && node.is_read_only());
        let _ = el.set_attribute("tabindex", if can_focus { "0" } else { "-1" });
        if matches!(
            node.role(),
            Role::MenuItem | Role::MenuItemRadio | Role::MenuItemCheckBox
        ) || Self::node_id_for_target(el.as_ref()).is_some_and(|id| {
            (model::owns_id(id.0) && !model::sequential_focus(id.0))
                || (context::owns_id(id.0) && node.role() == Role::Menu)
        }) {
            let _ = el.set_attribute("tabindex", "-1");
        }
        if node.has_popup() == Some(accesskit::HasPopup::Menu)
            || Self::node_id_for_target(el.as_ref()).is_some_and(|id| {
                matches!(
                    id.0,
                    FILE_MENU_TRIGGER_ID | ZOOM_TRIGGER_ID | slides::EXPORT | MOVE_TOOLS_TRIGGER_ID
                )
            })
        {
            let _ = el.set_attribute("aria-haspopup", "menu");
        }
        if node.has_popup() == Some(accesskit::HasPopup::Dialog) {
            let _ = el.set_attribute("aria-haspopup", "dialog");
        }
        if node.controls().is_empty() {
            let _ = el.remove_attribute("aria-controls");
        } else {
            let ids = node
                .controls()
                .iter()
                .copied()
                .map(mirror_dom_id)
                .collect::<Vec<_>>()
                .join(" ");
            let _ = el.set_attribute("aria-controls", &ids);
        }
        if let Some(shortcut) = node.keyboard_shortcut() {
            let _ = el.set_attribute("aria-keyshortcuts", shortcut);
        } else {
            let _ = el.remove_attribute("aria-keyshortcuts");
        }
        // Label precedence: explicit value (e.g. property panel kind) wins
        // over the static region label, mirroring how a sighted user reads
        // the selected node's kind in the property panel header.
        let editor_search =
            node.role() == Role::EditableComboBox && el.id() == crate::ime_input::INPUT_ID;
        if editor_search {
            let query = node.value().unwrap_or("");
            let _ = el.set_attribute(SEARCH_VALUE_ATTR, query);
            if el.get_attribute(SEARCH_COMPOSITION_ATTR).as_deref() != node.label() {
                if let Some(input) = el.dyn_ref::<web_sys::HtmlInputElement>() {
                    if input.value() != query {
                        input.set_value(query);
                    }
                }
            }
        }
        if let Some(id) = Self::node_id_for_target(el.as_ref())
            .filter(|id| is_editor_navigation_node(id.0) || id.0 == model::SEARCH)
        {
            if let Some(active) = node.active_descendant() {
                let _ = el.set_attribute("aria-activedescendant", &mirror_dom_id(active));
            } else {
                let _ = el.remove_attribute("aria-activedescendant");
            }
            if id.0 != EDITOR_NAV_INPUT_ID && node.is_disabled() {
                let _ = el.set_attribute("aria-disabled", "true");
                let _ = el.set_attribute("aria-description", node.description().unwrap_or(""));
            } else {
                let _ = el.remove_attribute("aria-disabled");
                let _ = el.remove_attribute("aria-description");
            }
        }
        let stroke_edge = node.role() == Role::ComboBox
            && Self::node_id_for_target(el.as_ref()).is_some_and(|id| {
                op_editor_ui::accessibility_regions::is_mixed_stroke_edge_focus(id.0)
            });
        if stroke_edge || property_input || asset_search {
            let _ = el.set_attribute("aria-description", node.value().unwrap_or(""));
        }
        if Self::node_id_for_target(el.as_ref()).is_some_and(|id| {
            is_team_roster_control(id.0) || model::owns_id(id.0) || context::owns_id(id.0)
        }) {
            if let Some(description) = node.description() {
                let _ = el.set_attribute("aria-description", description);
            } else {
                let _ = el.remove_attribute("aria-description");
            }
        }
        let label = if editor_search || stroke_edge || property_input || asset_search {
            node.label()
        } else {
            node.value().or_else(|| node.label())
        }
        .unwrap_or("");
        if !label.is_empty() {
            let _ = el.set_attribute("aria-label", label);
        } else {
            let _ = el.remove_attribute("aria-label");
        }
        if let Some(rect) = node.bounds() {
            let _ = el.set_attribute(
                "data-op-bounds",
                &format!("{},{},{},{}", rect.x0, rect.y0, rect.x1, rect.y1),
            );
        } else {
            let _ = el.remove_attribute("data-op-bounds");
        }
    }

    /// The mirror container element — event-routing attaches delegated
    /// `focus` / `click` listeners here.
    pub(crate) fn container(&self) -> &HtmlElement {
        &self.container
    }

    /// Resolve a DOM `EventTarget` (the focused / clicked element) back to
    /// its `accesskit::NodeId` by reading the `data-*` id attribute.
    /// Returns `None` for targets outside the mirror.
    pub(crate) fn node_id_for_target(target: &Element) -> Option<NodeId> {
        let raw = target.get_attribute(NODE_ID_ATTR)?;
        raw.parse::<u64>().ok().map(NodeId)
    }
}

pub(crate) fn is_dashboard_id(id: u64) -> bool {
    (DASHBOARD_TRIGGER_ID..DASHBOARD_TRIGGER_ID + 100).contains(&id)
}

fn is_editor_navigation_node(id: u64) -> bool {
    (EDITOR_NAV_PANEL_ID..EDITOR_NAV_PANEL_ID + 300).contains(&id)
        || is_file_menu_id(id)
        || is_zoom_menu_id(id)
}

fn is_search_input_id(id: NodeId) -> bool {
    matches!(id.0, EDITOR_NAV_INPUT_ID | model::SEARCH)
}

fn mirror_dom_id(id: NodeId) -> String {
    if is_search_input_id(id) {
        crate::ime_input::INPUT_ID.to_owned()
    } else if is_editor_navigation_node(id.0) {
        format!("op-editor-nav-{}", id.0)
    } else {
        format!("op-accesskit-{}", id.0)
    }
}

/// Map an `accesskit::Role` to the closest standard ARIA role token.
///
/// Only the roles the editor's always-present regions actually emit are
/// mapped to specific ARIA roles; everything else falls back to `group`
/// (a neutral, valid landmark-less container) so an unmapped role never
/// produces an invalid `role=` attribute.
///
/// | accesskit Role     | region            | ARIA role     |
/// | ------------------ | ----------------- | ------------- |
/// | `Window`           | host root frame   | `application` |
/// | `Header`           | TopBar            | `banner`      |
/// | `Tree`             | LayerPanel        | `tree`        |
/// | `Canvas`           | CanvasViewport    | `img`         |
/// | `Toolbar`          | Toolbar           | `toolbar`     |
/// | `Group`            | PropertyPanel /   | `group`       |
/// |                    | AIChat / StatusBar|               |
/// | `GenericContainer` | misc container    | `group`       |
/// | `Dialog`           | modal overlay     | `dialog`      |
/// | `ListBox`          | dropdown list     | `listbox`     |
/// | `Menu`             | context menu      | `menu`        |
fn aria_role_for(role: Role) -> &'static str {
    match role {
        // The host root frame; the container already carries this, but map
        // it for completeness if a caller mirrors the root directly.
        Role::Window => "application",
        // The TopBar is the editor's banner region.
        Role::Header => "banner",
        Role::Tree => "tree",
        // A canvas has no DOM-native semantic; `img` with a label is the
        // conventional way to expose an opaque graphic to a screen reader.
        Role::Canvas => "img",
        Role::Toolbar => "toolbar",
        Role::Dialog => "dialog",
        Role::TabList => "tablist",
        Role::Tab => "tab",
        Role::TabPanel => "tabpanel",
        Role::Button => "button",
        Role::ListBox => "listbox",
        Role::ListBoxOption => "option",
        Role::ComboBox | Role::EditableComboBox => "combobox",
        Role::TextInput | Role::MultilineTextInput => "textbox",
        Role::Search => "search",
        Role::Status => "status",
        Role::Label => "note",
        Role::Menu => "menu",
        Role::MenuItem => "menuitem",
        Role::MenuItemCheckBox => "menuitemcheckbox",
        Role::MenuItemRadio => "menuitemradio",
        Role::TreeItem => "treeitem",
        // PropertyPanel / AIChat / StatusBar all advertise `Group`; a plain
        // labelled `group` is the right neutral container.
        Role::Group | Role::GenericContainer => "group",
        // Any role not surfaced by the v1 region set: a valid neutral
        // container so the attribute is never malformed.
        _ => "group",
    }
}

/// Hash of the parts of a tree the mirror renders. Used to skip a DOM update when the tree is
/// unchanged between repaints, which keeps screen-reader focus stable.
///
/// Per-node sub-hashes are combined with XOR so the signature depends only on
/// the SET of nodes + their content + focus, NOT on the `nodes` vec iteration
/// order. Child order within a node still determines keyboard navigation.
fn tree_signature(tree: &TreeUpdate) -> u64 {
    use std::hash::{Hash, Hasher};

    fn node_hash(id: NodeId, node: &accesskit::Node) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        id.0.hash(&mut h);
        // `Role` has no `Hash` impl; its `Debug` form is stable + cheap for
        // the ~8-node region tree.
        format!("{:?}", node.role()).hash(&mut h);
        node.label().unwrap_or("").hash(&mut h);
        node.value().unwrap_or("").hash(&mut h);
        node.is_selected().hash(&mut h);
        node.is_read_only().hash(&mut h);
        if id.0 == slides::TREE {
            node.active_descendant().hash(&mut h);
        }
        if slides::is_row(id.0) {
            node.position_in_set().hash(&mut h);
            node.size_of_set().hash(&mut h);
        }
        if is_editor_navigation_node(id.0) || is_team_roster_control(id.0) || model::owns_id(id.0) {
            node.description().unwrap_or("").hash(&mut h);
            node.active_descendant().hash(&mut h);
        }
        node.is_expanded().hash(&mut h);
        node.level().hash(&mut h);
        node.is_disabled().hash(&mut h);
        node.is_modal().hash(&mut h);
        node.controls().hash(&mut h);
        for child in node.children() {
            child.0.hash(&mut h);
        }
        node.toggled().map(|value| value as u8).hash(&mut h);
        node.bounds()
            .map(|rect| [rect.x0, rect.y0, rect.x1, rect.y1].map(f64::to_bits))
            .hash(&mut h);
        h.finish()
    }

    let mut acc: u64 = 0;
    for (id, node) in &tree.nodes {
        acc ^= node_hash(*id, node);
    }
    let mut fh = std::collections::hash_map::DefaultHasher::new();
    tree.tree.as_ref().map(|t| t.root.0).hash(&mut fh);
    tree.focus.0.hash(&mut fh);
    acc ^ fh.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_is_stable_and_label_sensitive() {
        fn node(role: Role, label: &str) -> accesskit::Node {
            let mut n = accesskit::Node::new(role);
            n.set_label(label);
            n
        }
        let mk = |label: &str| TreeUpdate {
            nodes: vec![(NodeId(1), node(Role::Toolbar, label))],
            tree: Some(accesskit::Tree::new(NodeId(0))),
            tree_id: accesskit::TreeId::ROOT,
            focus: NodeId(1),
        };
        // Same tree → same signature (no rebuild); changed label → different.
        assert_eq!(tree_signature(&mk("A")), tree_signature(&mk("A")));
        assert_ne!(tree_signature(&mk("A")), tree_signature(&mk("B")));
    }

    #[test]
    fn signature_is_independent_of_node_order() {
        fn node(role: Role, label: &str) -> accesskit::Node {
            let mut n = accesskit::Node::new(role);
            n.set_label(label);
            n
        }
        let a = (NodeId(1), node(Role::Toolbar, "Toolbar"));
        let b = (NodeId(2), node(Role::Tree, "Layers"));
        let forward = TreeUpdate {
            nodes: vec![a.clone(), b.clone()],
            tree: Some(accesskit::Tree::new(NodeId(0))),
            tree_id: accesskit::TreeId::ROOT,
            focus: NodeId(1),
        };
        let reversed = TreeUpdate {
            nodes: vec![b, a],
            tree: Some(accesskit::Tree::new(NodeId(0))),
            tree_id: accesskit::TreeId::ROOT,
            focus: NodeId(1),
        };
        // Same node set + focus, different vec order → identical signature.
        assert_eq!(tree_signature(&forward), tree_signature(&reversed));
    }

    #[test]
    fn signature_tracks_modal_and_child_order() {
        let mk = |children, modal| {
            let mut dialog = accesskit::Node::new(Role::Dialog);
            dialog.set_children(children);
            if modal {
                dialog.set_modal();
            }
            TreeUpdate {
                nodes: vec![(NodeId(1), dialog)],
                tree: Some(accesskit::Tree::new(NodeId(0))),
                tree_id: accesskit::TreeId::ROOT,
                focus: NodeId(1),
            }
        };
        let signature = tree_signature(&mk(vec![NodeId(2), NodeId(3)], true));
        assert_ne!(
            signature,
            tree_signature(&mk(vec![NodeId(3), NodeId(2)], true))
        );
        assert_ne!(
            signature,
            tree_signature(&mk(vec![NodeId(2), NodeId(3)], false))
        );
    }

    #[test]
    fn known_roles_map_to_expected_aria_tokens() {
        assert_eq!(aria_role_for(Role::Window), "application");
        assert_eq!(aria_role_for(Role::Header), "banner");
        assert_eq!(aria_role_for(Role::Tree), "tree");
        assert_eq!(aria_role_for(Role::Canvas), "img");
        assert_eq!(aria_role_for(Role::Toolbar), "toolbar");
        assert_eq!(aria_role_for(Role::Group), "group");
        assert_eq!(aria_role_for(Role::GenericContainer), "group");
        assert_eq!(aria_role_for(Role::Dialog), "dialog");
        assert_eq!(aria_role_for(Role::Button), "button");
        assert_eq!(aria_role_for(Role::Tab), "tab");
        assert_eq!(aria_role_for(Role::ListBox), "listbox");
        assert_eq!(aria_role_for(Role::Menu), "menu");
    }

    #[test]
    fn unmapped_role_falls_back_to_group() {
        // A role outside the v1 region set must still yield a valid token.
        assert_eq!(aria_role_for(Role::Slider), "group");
    }
}
