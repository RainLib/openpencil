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
