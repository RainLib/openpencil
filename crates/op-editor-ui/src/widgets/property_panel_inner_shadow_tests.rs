use super::*;

const FIXTURE: &str =
    r#"{"version":"1.0.0","children":[{"type":"rectangle","id":"r","width":100,"height":80}]}"#;

#[test]
fn reference_popup_has_exact_bounds_and_field_offsets() {
    let rail = Rect::xywh(1069.0, 52.0, 221.0, 840.0);
    let row = Rect::xywh(1084.0, 685.0, 140.0, 28.0);
    let layout = Layout::new(rail, row, (1298.0, 900.0), None, Kind::InnerShadow, false).unwrap();
    assert_eq!(layout.bounds, Rect::xywh(802.0, 620.5, 262.0, 157.0));
    assert_eq!(layout.trigger(), Rect::xywh(814.0, 632.5, 210.0, 24.0));
    assert_eq!(layout.swatch(), Rect::xywh(874.0, 681.5, 22.0, 24.0));
    assert_eq!(layout.field(OPACITY), Rect::xywh(996.0, 681.5, 56.0, 24.0));
    assert_eq!(layout.field(X), Rect::xywh(874.0, 711.5, 86.0, 24.0));
    assert_eq!(layout.field(Y), Rect::xywh(966.0, 711.5, 86.0, 24.0));
    assert_eq!(layout.field(BLUR), Rect::xywh(874.0, 741.5, 178.0, 24.0));
    let compact = Layout::new(
        Rect::xywh(560.0, 56.0, 252.0, 696.0),
        Rect::xywh(576.0, 722.0, 120.0, 28.0),
        (820.0, 760.0),
        None,
        Kind::InnerShadow,
        false,
    )
    .unwrap();
    assert_eq!(compact.bounds, Rect::xywh(293.0, 595.0, 262.0, 157.0));
}

#[test]
fn narrow_card_keeps_blur_above_the_pinned_composer() {
    let composer = Rect::xywh(90.0, 704.0, 640.0, 44.0);
    let layout = Layout::new(
        Rect::xywh(591.0, 52.0, 221.0, 700.0),
        Rect::xywh(606.0, 686.0, 140.0, 36.0),
        (820.0, 760.0),
        Some(composer),
        Kind::InnerShadow,
        false,
    )
    .unwrap();
    assert_eq!(layout.bounds, Rect::xywh(324.0, 542.0, 262.0, 157.0));
    assert!(layout.bounds.origin.y + layout.bounds.size.y + GAP <= composer.origin.y);
    assert!(!composer.contains(center(layout.field(BLUR))));
}

fn selected(size: (f32, f32)) -> EditorState {
    let doc = jian_ops_schema::load_str(FIXTURE).unwrap().value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.locale = op_i18n::Locale::EnUs;
    state.set_single_selection(op_editor_core::NodeId::new("r"));
    assert!(state.add_inner_shadow_to_selected());
    assert!(model::open(&mut state, 0));
    state.sync_inspector_viewport(size.0);
    reveal(&mut state, size);
    state
}

#[test]
fn shared_card_title_default_fields_and_accessibility_use_the_same_layout() {
    use crate::widgets::test_capture_backend::CaptureBackend;
    use accesskit::{NodeId, Role, TreeId, TreeUpdate};

    for size in [(1298.0, 900.0), (820.0, 760.0)] {
        let state = selected(size);
        let panel = PropertyPanel::for_selection(&state).unwrap();
        let rail = property_panel_rect(&state, size.0, size.1);
        let layout = Layout::for_panel(&state, &panel, rail, size).unwrap();
        let mut backend = CaptureBackend::default();
        paint(
            &mut PaintCx {
                backend: &mut backend,
            },
            &state,
            &panel,
            rail,
            size,
        );
        assert!(backend
            .round_fills
            .iter()
            .any(|(r, _, _)| *r == layout.bounds));
        for expected in [
            "Inner Shadow",
            "Offset",
            "Blur",
            "000000",
            "25",
            "X",
            "Y",
            "4",
        ] {
            assert!(
                backend.texts.iter().any(|(text, _)| text == expected),
                "missing {expected}"
            );
        }
        assert!(!backend
            .texts
            .iter()
            .any(|(text, _)| text == "Spread" || text == "normal"));
        let mut tree = TreeUpdate {
            nodes: Vec::new(),
            tree: None,
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        };
        accessibility::extend(&mut tree, &state, &panel, rail, size);
        let (_, group) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Dialog)
            .unwrap();
        assert_eq!(group.label(), Some("Inner Shadow"));
        for (field, expected) in FIELDS.into_iter().zip(["000000", "25", "0", "4", "4"]) {
            let r = layout.field(field);
            let bounds = accesskit::Rect::new(
                r.origin.x.into(),
                r.origin.y.into(),
                (r.origin.x + r.size.x).into(),
                (r.origin.y + r.size.y).into(),
            );
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.role() == Role::TextInput && node.bounds() == Some(bounds))
                .unwrap();
            assert_eq!(node.value(), Some(expected));
        }
    }
}

#[path = "property_panel_inner_shadow_picker_tests.rs"]
mod picker;
