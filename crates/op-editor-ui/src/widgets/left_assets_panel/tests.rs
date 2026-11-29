use super::*;
use op_editor_core::NodeId;

const FIXTURE: &str = include_str!("../../../../../docs/testing/fixtures/editor-left-assets.op");

fn state() -> EditorState {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = true;
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.editor_ui.slides_panel.tab = LeftPanelTab::Components;
    state
}

fn point(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

#[test]
fn create_hint_appears_only_with_empty_selection_and_offsets_visible_cards() {
    let mut state = state();
    let rail = Rect::xywh(8.0, 52.0, 378.0, 760.0);
    let y = |state: &EditorState| {
        let panel = Panel::new(state, rail).unwrap();
        let first = panel
            .visible_rows()
            .find(|(row, _)| row.card.is_some())
            .unwrap()
            .1
            .origin
            .y;
        first
    };
    let empty = y(&state);
    let panel = Panel::new(&state, rail).unwrap();
    let (row, rect) = panel
        .visible_rows()
        .find(|(row, _)| matches!(row.item, Item::CreateHint))
        .unwrap();
    assert_eq!(row.title, "Select an element to create a component.");
    assert_eq!(Row::hint_rect(rect).size.y, 19.5);
    assert!(
        panel.hit(point(rect)).is_none(),
        "the hint is not a focus or placement target"
    );
    state.set_single_selection(NodeId::new("board"));
    assert_eq!(empty - y(&state), 27.5);
}

#[test]
fn an_authored_variant_set_has_one_default_preview_and_one_grid_target() {
    let mut state = state();
    assert!(state.set_active_page(1));
    state.set_single_selection(NodeId::new("primary-cta"));
    let wrapper = state.create_component_variant_set().unwrap();
    let rail = Rect::xywh(8.0, 52.0, 378.0, 760.0);
    let panel = Panel::new(&state, rail).unwrap();
    let visible: Vec<_> = panel
        .visible_rows()
        .filter(|(row, _)| row.card.is_some())
        .collect();
    assert_eq!(
        visible.len(),
        2,
        "two variants replace one ordinary origin, not three cards"
    );
    let (group, rect) = visible[1];
    let (other, other_rect) = visible[0];
    assert_eq!(group.title, "Variants");
    assert_eq!(group.card.as_ref().unwrap().0, "primary-cta");
    assert_eq!(group.item.id(), Some(row_id(false, wrapper.as_str())));
    assert_eq!(panel.hit(point(rect)), group.item.id());
    assert_eq!(panel.hit(point(other_rect)), other.item.id());
    assert_eq!(
        rect.origin.x - other_rect.origin.x - other_rect.size.x,
        CARD_GAP
    );
    assert_eq!(rect.origin.y, other_rect.origin.y);
    assert_eq!(
        panel.hit(Point2D::new(
            rect.origin.x - CARD_GAP * 0.5,
            rect.origin.y + 4.0
        )),
        None
    );
}

#[test]
fn asset_header_targets_remain_distinct_when_narrow_and_slide_is_absent() {
    let mut state = state();
    for width in [378.0, 240.0, 128.0, 78.0] {
        let rail = Rect::xywh(8.0, 52.0, width, 290.0);
        let tabs = slides_panel_flow::tab_row(&state, rail).unwrap();
        let mut right = rail.origin.x;
        for tab in LeftPanelTab::ORDER {
            let rect = tabs.rect_of(tab);
            assert!(rect.size.x > 0.0 && rect.origin.x >= right);
            right = rect.origin.x + rect.size.x;
            assert!(right <= rail.origin.x + rail.size.x);
            assert_eq!(tabs.hit(point(rect)), Some(tab.target()));
        }
    }
    state.active_children_mut().clear();
    let rail = Rect::xywh(8.0, 52.0, 240.0, 290.0);
    let tabs = slides_panel_flow::tab_row(&state, rail).unwrap();
    assert_eq!(tabs.slides, Rect::ZERO);
    assert_eq!(
        tabs.hit(point(tabs.components)),
        Some(LeftPanelTab::Components.target())
    );
    assert_eq!(
        tabs.hit(point(tabs.libraries)),
        Some(LeftPanelTab::Libraries.target())
    );
}

#[test]
fn search_uses_live_source_names_and_stable_row_ids() {
    let mut state = state();
    let rail = Rect::xywh(8.0, 52.0, 240.0, 420.0);
    let primary = row_id(false, "primary-cta");
    let panel = Panel::new(&state, rail).unwrap();
    let (row, rect) = panel
        .visible_rows()
        .find(|(r, _)| r.item.id() == Some(primary))
        .unwrap();
    assert_eq!(row.title, "Button / Primary");
    assert_eq!(panel.hit(point(rect)), Some(primary));
    assert_eq!(panel.hit(point(panel.search.unwrap())), Some(SEARCH_ID));
    let label = NodeId::new("primary-cta");
    assert!(state.set_active_page(1));
    assert!(state.rename_node(&label, "Badge / 首选"));
    assert!(state.set_active_page(0));
    state.editor_ui.left_assets.scope = Some(state.document_generation());
    state.editor_ui.left_assets.search.set_text("Badge 首选");
    let panel = Panel::new(&state, rail).unwrap();
    let origins: Vec<_> = panel
        .rows
        .iter()
        .filter_map(|row| {
            matches!(row.item, Item::Origin(_)).then(|| (row.item.id(), row.title.as_str()))
        })
        .collect();
    assert_eq!(origins, [(Some(primary), "Badge / 首选")]);
    assert!(state.selection.is_empty());
    state.editor_ui.preview.mode = true;
    assert!(!tab_active(&state));
    assert!(Panel::new(&state, rail).is_none());
}

#[test]
fn libraries_browse_real_built_in_and_imported_kits_without_origin_rows() {
    let mut state = state();
    let mut local = op_editor_core::uikit::builtin_starter_kit();
    local.built_in = false;
    local.id = "local".into();
    local.name = "Synthetic local kit".into();
    state.import_kit(local);
    state.editor_ui.slides_panel.tab = LeftPanelTab::Libraries;
    let panel = Panel::new(&state, Rect::xywh(8.0, 52.0, 220.0, 650.0)).unwrap();
    assert!(panel.search.is_none());
    assert!(panel
        .rows
        .iter()
        .any(|row| row.item.id() == Some(IMPORT_ID)));
    assert!(panel
        .rows
        .iter()
        .any(|row| row.item.id() == Some(row_id(true, "openpencil-starter"))));
    assert!(panel
        .rows
        .iter()
        .any(|row| row.item.id() == Some(row_id(true, "local"))));
    assert!(!panel
        .rows
        .iter()
        .any(|row| matches!(row.item, Item::Origin(_))));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn linked_library_picker_uses_the_heading_trailing_target_at_both_widths() {
    use accesskit::{Action, NodeId, Role, TreeId, TreeUpdate};

    let mut state = state();
    state.editor_ui.slides_panel.tab = LeftPanelTab::Libraries;
    let generation = state.document_generation();
    let scope = LinkedLibraryPickScope {
        document_epoch: 1,
        generation,
        ticket: 9,
    };
    state.editor_ui.left_assets.activate_scope(generation);
    state.editor_ui.left_assets.set_link_picker(Some(scope));
    let id = linked::picker_id(scope);
    for (w, h) in [(1280.0, 1130.0), (820.0, 760.0)] {
        let rail = host_canvas_geometry::layer_panel_rect_at(&state, w, h);
        let panel = Panel::new(&state, rail).unwrap();
        let (row, heading) = panel.visible_rows().next().unwrap();
        assert_eq!(row.title, "Linked Pen libraries");
        assert_eq!(heading.size.y, HEADING_HEIGHT);
        let hit = row.target_rect(heading).unwrap();
        assert_eq!(hit.size, Point2D::new(24.0, 24.0));
        assert_eq!(
            hit.origin.x + hit.size.x,
            panel.list.origin.x + panel.list.size.x
        );
        assert_eq!(panel.hit(point(hit)), Some(id));
        assert_eq!(
            panel.hit(Point2D::new(heading.origin.x + 5.0, point(heading).y)),
            None
        );
        assert_eq!(
            panel.hit(Point2D::new(hit.origin.x - 1.0, point(hit).y)),
            None
        );

        let mut tree = TreeUpdate {
            nodes: Vec::new(),
            tree: None,
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        };
        state.editor_ui.left_assets.focus = Some(id);
        state.editor_ui.left_assets.keyboard_focus = true;
        state.editor_ui.left_assets.hover = Some(id);
        let mut paint_ops = super::super::test_capture_backend::CaptureBackend::default();
        let theme = Theme::dark();
        assert!(paint(
            &mut paint_ops,
            &state,
            &LayoutScene::default(),
            &mut op_pen_loader::SceneBuildCache::new(),
            rail,
            &theme,
            0
        ));
        assert!(paint_ops
            .round_fills
            .iter()
            .any(|(rect, _, _)| *rect == hit));
        assert!(Icon::Plus.paths().iter().all(|path| {
            paint_ops.svg_strokes.iter().any(|(d, origin, size, _, _)| {
                d.as_str() == *path && *origin + Point2D::new(*size, *size) * 0.5 == point(hit)
            })
        }));
        extend(&mut tree, &state, rail, 0);
        let control = &tree.nodes.iter().find(|(node, _)| node.0 == id).unwrap().1;
        assert_eq!(control.role(), Role::Button);
        assert_eq!(control.label(), Some("Add linked Pen library"));
        assert_eq!(tree.focus, NodeId(id));
        assert!(control.supports_action(Action::Click));
        assert!(control.supports_action(Action::Focus));
        let bounds = control.bounds().unwrap();
        assert_eq!(
            [bounds.x0, bounds.y0, bounds.x1, bounds.y1],
            [
                f64::from(hit.origin.x),
                f64::from(hit.origin.y),
                f64::from(hit.origin.x + hit.size.x),
                f64::from(hit.origin.y + hit.size.y),
            ]
        );
        assert!(tree.nodes.iter().any(|(node, _)| node.0 == IMPORT_ID));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn linked_library_picker_is_absent_without_a_current_native_grant() {
    let mut state = state();
    state.editor_ui.slides_panel.tab = LeftPanelTab::Libraries;
    let generation = state.document_generation();
    let rail = Rect::xywh(8.0, 52.0, 240.0, 450.0);
    let any_picker = |state: &EditorState| {
        Panel::new(state, rail)
            .unwrap()
            .rows
            .iter()
            .any(|row| row.item.is_link_picker())
    };
    assert!(!any_picker(&state));
    state
        .editor_ui
        .left_assets
        .set_link_picker(Some(LinkedLibraryPickScope {
            document_epoch: 1,
            generation: generation + 1,
            ticket: 1,
        }));
    assert!(!any_picker(&state));
    state
        .editor_ui
        .left_assets
        .set_link_picker(Some(LinkedLibraryPickScope {
            document_epoch: 1,
            generation,
            ticket: 2,
        }));
    assert!(any_picker(&state));
    state.editor_ui.collab.phase = op_editor_core::CollabConnectionPhase::Joining;
    assert!(!any_picker(&state));
}
