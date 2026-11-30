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
    assert_eq!(aria_role_for(Role::Link), "link");
    assert_eq!(aria_role_for(Role::GenericContainer), "group");
    assert_eq!(aria_role_for(Role::Dialog), "dialog");
    assert_eq!(aria_role_for(Role::Button), "button");
    assert_eq!(aria_role_for(Role::Slider), "slider");
    assert_eq!(aria_role_for(Role::Switch), "switch");
    assert_eq!(aria_role_for(Role::Tab), "tab");
    assert_eq!(aria_role_for(Role::ListBox), "listbox");
    assert_eq!(aria_role_for(Role::Menu), "menu");
}

#[test]
fn unmapped_role_falls_back_to_group() {
    // A role outside the v1 region set must still yield a valid token.
    assert_eq!(aria_role_for(Role::Paragraph), "group");
}
