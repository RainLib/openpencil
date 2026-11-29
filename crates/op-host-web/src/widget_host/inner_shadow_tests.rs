use accesskit::{Role, Toggled};
use op_editor_core::{inner_shadow as model, EditorState, NodeId, Tool};
use op_editor_ui::Point2D;

use super::WidgetHost;

const W: f32 = 820.0;
const H: f32 = 760.0;

fn host() -> WidgetHost {
    let mut host = WidgetHost::new();
    let raw = r#"{"version":"1.0.0","children":[{"type":"rectangle","id":"r","width":120,"height":80},{"type":"rectangle","id":"different","width":90,"height":30}]}"#;
    host.editor_state = EditorState::from_document(jian_ops_schema::load_str(raw).unwrap().value);
    let state = &mut host.editor_state;
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.locale = op_i18n::Locale::EnUs;
    state.set_single_selection(NodeId::new("r"));
    host.editor_state_dirty = true;
    host
}

fn target(host: &mut WidgetHost, role: Role, label: &str) -> Option<(u64, accesskit::Node)> {
    host.accessibility_tree_update(W, H)
        .nodes
        .into_iter()
        .find_map(|(id, node)| {
            (node.role() == role && node.label() == Some(label)).then_some((id.0, node))
        })
}

fn click(host: &mut WidgetHost, point: Point2D) {
    assert!(host.apply_press(point.x, point.y, W, H));
    host.apply_release_with_viewport(W, H);
}

#[test]
fn inner_shadow_web_accessibility_and_compact_pointer_use_one_model() {
    let mut host = host();
    let plus = [0.0, 120.0, 240.0, 480.0]
        .into_iter()
        .find_map(|offset| {
            host.editor_state.editor_ui.property_panel_scroll.offset = offset;
            target(&mut host, Role::Button, "Effects +")
        })
        .unwrap()
        .0;
    assert!(host.apply_a11y_action(plus, false));
    let item = target(&mut host, Role::Button, "Inner Shadow").unwrap().0;
    assert!(host.apply_a11y_action(item, false));
    let (_, detail) = target(&mut host, Role::Dialog, "Inner Shadow").unwrap();
    let r = detail.bounds().unwrap();
    assert_eq!((r.x1 - r.x0, r.y1 - r.y0), (262.0, 157.0));
    assert!(r.x0 >= 8.0 && r.y1 <= f64::from(H - 8.0));

    let old = target(&mut host, Role::TextInput, "Offset Y").unwrap().0;
    let (opacity, node) = target(&mut host, Role::TextInput, "Opacity").unwrap();
    assert_eq!(node.value(), Some("25"));
    assert!(host.apply_a11y_action(opacity, true));
    assert_eq!(host.accessibility_tree_update(W, H).focus.0, opacity);
    for c in "60".chars() {
        assert!(host.apply_text(c));
    }
    let history = host.editor_state.history.past.len();
    assert!(host.apply_enter(false));
    assert_eq!(
        model::shadow(&host.editor_state).unwrap().color,
        "#00000099"
    );
    assert_eq!(host.editor_state.history.past.len(), history + 1);
    assert!(
        !host.apply_a11y_action(old, true),
        "stale AX field IDs cannot focus another revision"
    );

    let (_, blur) = target(&mut host, Role::TextInput, "Blur").unwrap();
    let b = blur.bounds().unwrap();
    click(
        &mut host,
        Point2D::new(((b.x0 + b.x1) * 0.5) as f32, ((b.y0 + b.y1) * 0.5) as f32),
    );
    assert!(host.apply_text('8'));
    host.editor_state.tool = Tool::Rect;
    click(&mut host, Point2D::new(360.0, 170.0));
    assert!(model::index(&host.editor_state).is_none());
    assert_eq!(host.editor_state.selection.anchor, NodeId::new("r"));
    assert_eq!(
        host.editor_state.active_children().len(),
        2,
        "outside dismiss must not draw a shape"
    );
    assert!(model::open(&mut host.editor_state, 0));
    assert_eq!(model::shadow(&host.editor_state).unwrap().blur, 8.0);
    let eyes = host.accessibility_tree_update(W, H);
    let id = eyes
        .nodes
        .iter()
        .find(|(_, node)| {
            node.toggled() == Some(Toggled::True) && node.label() == Some("Inner Shadow")
        })
        .unwrap()
        .0;
    assert!(host.apply_a11y_action(id.0, false));
    assert_eq!(
        model::shadow(&host.editor_state).unwrap().visible,
        Some(false)
    );
    let remove = target(&mut host, Role::Button, "Remove Inner Shadow")
        .unwrap()
        .0;
    assert!(host.apply_a11y_action(remove, false));
    assert!(model::index(&host.editor_state).is_none());
    assert!(
        op_editor_core::fills::node_effects(host.editor_state.selected_node().unwrap()).is_empty()
    );
}
