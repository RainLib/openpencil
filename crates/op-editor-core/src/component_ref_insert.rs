//! Insert an authored link to a canonical component origin, not a cloned kit.

use jian_ops_schema::node::{PenNode, PenNodeBase, RefNode};

use crate::editor_ui_state::left_assets::ComponentOrigin;
use crate::render_backend::Point2D;
use crate::{EditorState, IdAllocator, NodeId, PenNodeExt, SequentialIdAllocator};

impl EditorState {
    pub fn insert_component_origin_at(
        &mut self,
        origin: &ComponentOrigin,
        center: Point2D,
    ) -> Option<NodeId> {
        match origin {
            ComponentOrigin::Document(id) => self.insert_component_ref_at(id, center),
            ComponentOrigin::VariantSet(id) => {
                let member = ComponentOrigin::variant_target(self, id)?;
                self.insert_document_component_at(&member, center, false)
            }
            ComponentOrigin::Linked(target) => {
                let asset = self
                    .editor_ui
                    .left_assets
                    .linked_component(self.document_generation(), target)?;
                let x = f64::from(center.x) - asset.width * 0.5;
                let y = f64::from(center.y) - asset.height * 0.5;
                self.place_component_ref(target, asset.name.clone(), x, y, true)
            }
        }
    }

    /// Place a linked instance at a document-space centre on the active page.
    /// The root is free-positioned, above its selected root anchor when
    /// there is one. Otherwise it is in front, so an existing board never
    /// hides an unanchored placement. One insertion, one snapshot.
    pub fn insert_component_ref_at(
        &mut self,
        component_id: &NodeId,
        center: Point2D,
    ) -> Option<NodeId> {
        self.insert_document_component_at(component_id, center, true)
    }

    fn insert_document_component_at(
        &mut self,
        component_id: &NodeId,
        center: Point2D,
        select: bool,
    ) -> Option<NodeId> {
        if !component_id.is_real()
            || !center.x.is_finite()
            || !center.y.is_finite()
            || !self.components.is_document_backed(component_id)
        {
            return None;
        }
        let source = self.components.resolved_root(&self.doc, component_id)?;
        let name = source
            .base()
            .name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(source.id_str())
            .to_owned();
        let size = |extent: Option<f64>| extent.filter(|v| v.is_finite()).unwrap_or(0.0);
        let x = f64::from(center.x) - size(source.width_px()) * 0.5;
        let y = f64::from(center.y) - size(source.height_px()) * 0.5;
        self.place_component_ref(component_id.as_str(), name, x, y, select)
    }

    fn place_component_ref(
        &mut self,
        target: &str,
        name: String,
        x: f64,
        y: f64,
        select: bool,
    ) -> Option<NodeId> {
        if self.is_bundled_library() || !x.is_finite() || !y.is_finite() {
            return None;
        }
        let mut allocator = SequentialIdAllocator::for_document(&self.doc, 1).ok()?;
        let id = allocator.allocate(&mut self.collect_node_ids()).ok()?;
        let node = PenNode::Ref(RefNode {
            base: PenNodeBase {
                id: id.as_str().into(),
                name: Some(name),
                x: Some(x),
                y: Some(y),
                ..Default::default()
            },
            target: target.into(),
            descendants: None,
            children: None,
            state: None,
            bindings: None,
            events: None,
            lifecycle: None,
            semantics: None,
            gestures: None,
            route: None,
        });
        let before = self.snapshot_for_history();
        // With no root anchor, the page's first child paints last. This
        // differs from generic insertion's append-behind fallback.
        let index = self.selection_root_index().unwrap_or(0);
        self.active_children_mut().insert(index, node);
        if select {
            self.set_single_selection(id.clone());
        }
        self.history_push_past(before);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{components::Component, walkers};

    #[test]
    fn linked_insert_preserves_origin_round_trips_and_takes_one_undo() {
        let mut state = EditorState::from_document(
            jian_ops_schema::load_str(
                r#"{
          "version":"1.0","pages":[{"id":"art","name":"Art","children":[]},
            {"id":"origins","name":"Origins","children":[{"type":"frame","id":"master",
              "name":"Button / Primary","reusable":true,"x":12,"y":15,"width":90,"height":32,
              "children":[{"type":"rectangle","id":"badge","width":8,"height":8}]}]}],"children":[]
        }"#,
            )
            .unwrap()
            .value,
        );
        let master = NodeId::new("master");
        let before = state.doc.clone();
        let ref_id = state
            .insert_component_ref_at(&master, Point2D::new(200.0, 150.0))
            .expect("insert cross-page ref");
        let PenNode::Ref(reference) = &state.active_children()[0] else {
            panic!("must not clone the component")
        };
        assert_eq!(reference.target, "master");
        assert_eq!(reference.base.name.as_deref(), Some("Button / Primary"));
        assert_eq!(
            (reference.base.x, reference.base.y),
            (Some(155.0), Some(134.0))
        );
        assert_eq!(state.selection.anchor, ref_id);
        assert_eq!(
            state.doc.pages.as_ref().unwrap()[1],
            before.pages.as_ref().unwrap()[1]
        );
        let written = serde_json::to_string(&state.doc).unwrap();
        let reopened =
            EditorState::from_document(jian_ops_schema::load_str(&written).unwrap().value);
        assert_eq!(reopened.active_children(), state.active_children());
        let expanded = crate::ref_resolve::resolve_refs_for_canvas(&reopened.doc);
        let roots = &expanded.pages.as_ref().unwrap()[0].children;
        let rendered_child = NodeId::new(format!("{}__badge", ref_id.as_str()));
        assert!(walkers::find_node(roots, &rendered_child).is_some());
        assert!(state.undo());
        assert_eq!(state.doc, before);
        assert!(!state.undo());
        assert!(state.redo());
        assert_eq!(state.active_children(), reopened.active_children());
    }

    #[test]
    fn variant_card_places_a_cross_page_ref_without_moving_focus_or_the_origins() {
        let doc = jian_ops_schema::load_str(
            r#"{
            "version":"1.0","pages":[{"id":"art","name":"Art","children":[]},
              {"id":"origins","name":"Origins","children":[{"type":"frame","id":"master",
              "name":"Button","reusable":true,"width":90,"height":32}]}],"children":[]
        }"#,
        )
        .unwrap()
        .value;
        let mut state = EditorState::from_document(doc);
        assert!(state.set_active_page(1));
        state.set_single_selection(NodeId::new("master"));
        let group = state.create_component_variant_set().unwrap();
        let second = state.selection.anchor.clone();
        let catalog = ComponentOrigin::document_catalog(&state);
        assert_eq!(catalog.len(), 1);
        assert!(matches!(&catalog[0].0, ComponentOrigin::VariantSet(id) if *id == group));
        assert_eq!(catalog[0].2, "master");
        let origin = catalog[0].0.clone();
        assert!(state.set_active_page(0));
        let before = state.doc.clone();
        let placed = state
            .insert_component_origin_at(&origin, Point2D::new(210.0, 170.0))
            .unwrap();
        assert!(state.selection.is_empty());
        let PenNode::Ref(reference) = &state.active_children()[0] else {
            panic!("the placed card must be a link to the default member")
        };
        assert_eq!(
            (reference.target.as_str(), reference.base.name.as_deref()),
            ("master", Some("Button"))
        );
        assert_eq!(
            (reference.base.x, reference.base.y),
            (Some(165.0), Some(154.0))
        );
        assert_eq!(
            state.doc.pages.as_ref().unwrap()[1],
            before.pages.as_ref().unwrap()[1]
        );
        let origin_id = match &origin {
            ComponentOrigin::VariantSet(id) => id,
            _ => unreachable!(),
        };
        assert!(state.undo());
        assert_eq!(state.doc, before);
        assert!(state.redo());
        let written = serde_json::to_string(&state.doc).unwrap();
        let mut cold =
            EditorState::from_document(jian_ops_schema::load_str(&written).unwrap().value);
        cold.set_single_selection(placed);
        assert!(cold.set_instance_variant_axis(0, 1));
        assert!(
            matches!(cold.selected_node(), Some(PenNode::Ref(r)) if r.target == second.as_str())
        );
        assert!(ComponentOrigin::variant_target(&cold, origin_id).is_some());
        assert!(cold.set_active_page(1));
        cold.set_single_selection(origin_id.clone());
        assert!(cold.delete_selected());
        assert!(!origin.is_available(&cold));
        let revision = cold.document_revision();
        assert!(cold
            .insert_component_origin_at(&origin, Point2D::new(200.0, 200.0))
            .is_none());
        assert_eq!(cold.document_revision(), revision);
    }

    #[test]
    fn placed_instances_paint_in_front_of_an_existing_board_without_a_selection() {
        let seed = include_str!("../../../docs/testing/r228-workspace-fidelity/release-desk.op");
        for anchor in [None, Some("rd-board")] {
            let mut state =
                EditorState::from_document(jian_ops_schema::load_str(seed).unwrap().value);
            if let Some(anchor) = anchor {
                state.set_single_selection(NodeId::new(anchor));
            }
            let baseline = state.doc.clone();
            let initial_roots = state.active_children().to_vec();
            let component = NodeId::new("rd-button");
            let id = state
                .insert_component_ref_at(&component, Point2D::new(932.5, 2210.0))
                .unwrap();
            let expected = anchor.map_or(0, |anchor| {
                initial_roots
                    .iter()
                    .position(|root| root.id_str() == anchor)
                    .unwrap()
            });
            let PenNode::Ref(reference) = &state.active_children()[expected] else {
                panic!("the real placed instance must sit in front of the board");
            };
            assert_eq!(reference.base.id, id.as_str());
            assert_eq!(reference.target, component.as_str());
            assert!(reference.children.is_none() && reference.descendants.is_none());
            let mut remaining = state.active_children().to_vec();
            remaining.remove(expected);
            assert_eq!(remaining, initial_roots);
            assert_eq!(state.selection.anchor, id);
            assert!(state.undo());
            assert_eq!(state.doc, baseline);
            assert!(state.redo());
            assert_eq!(state.active_children()[expected].id_str(), id.as_str());
        }
    }

    #[test]
    fn refuses_unbacked_templates_without_history_or_selection_changes() {
        let mut state = EditorState::new();
        let id = NodeId::new("kit-only");
        let root = serde_json::from_str(r#"{"type":"frame","id":"kit-only"}"#).unwrap();
        state.components.insert(Component {
            id: id.clone(),
            name: "Kit".into(),
            root,
        });
        assert!(state.insert_component_ref_at(&id, Point2D::ZERO).is_none());
        assert!(state.active_children().is_empty());
        assert!(!state.undo());
    }

    #[test]
    fn inserted_refs_follow_cross_page_source_edits_except_their_own_overrides() {
        let fixture = include_str!("../../../docs/testing/fixtures/editor-left-assets.op");
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(fixture).unwrap().value);
        let master = NodeId::new("primary-cta");
        let plain = state
            .insert_component_ref_at(&master, Point2D::new(200.0, 100.0))
            .unwrap();
        let variant = state
            .insert_component_ref_at(&master, Point2D::new(200.0, 180.0))
            .unwrap();
        assert_eq!(
            crate::instance_override::apply_instance_override(&mut state, &variant, |s| {
                s.set_selected_color(true, "#f43f5e")
            }),
            Some(true)
        );
        assert!(state.set_active_page(1));
        state.set_single_selection(master.clone());
        assert!(state.set_selected_color(true, "#38bdf8"));

        let saved = serde_json::to_string(&state.doc).unwrap();
        let opened = jian_ops_schema::load_str(&saved).unwrap().value;
        let pages = opened.pages.as_ref().unwrap();
        for id in [&plain, &variant] {
            let Some(PenNode::Ref(reference)) = walkers::find_node(&pages[0].children, id) else {
                panic!("saved instance must still be a link");
            };
            assert_eq!(reference.target, master.as_str());
        }
        let rendered = crate::ref_resolve::resolve_refs_for_canvas(&opened);
        let art = &rendered.pages.as_ref().unwrap()[0].children;
        let color = |id| crate::fills::first_solid_fill_hex(walkers::find_node(art, id).unwrap());
        assert_eq!(color(&plain), Some("#38bdf8"));
        assert_eq!(color(&variant), Some("#f43f5e"));
    }
}
