use super::editor_workspace::EditorWorkspaceLayout;
use super::layer_panel_metrics::{add_page_target, collapse_target, layer_row_chip};
use super::scroll_flow::scroll_layer_panel;
use super::sidebar_navigation_chrome::SidebarColors;
use super::slides_panel_flow::{self as flow, SidebarPointerSurface, SlidesRelease};
use super::test_capture_backend::CaptureBackend;
use super::{LayerPanel, LayerPanelHit, PaintCx, Widget};
use crate::{layout_scene::LayoutScene, Point2D, Rect};
use op_editor_core::{EditorState, LeftPanelTab, NodeId, SlidesPanelTarget};

const ART: &str = include_str!("../../../../docs/testing/fixtures/editor-layer-tree.op");
const VIEWS: [(f32, f32); 2] = [(1298.0, 1029.0), (820.0, 900.0)];

fn editor() -> EditorState {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(ART).unwrap().value);
    state.editor_ui.home.hide();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.editor_ui.slides_panel.tab = LeftPanelTab::Layers;
    state
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size / 2.0
}

#[test]
fn workbench_navigation_keeps_tab_hit_regions_fixed_when_the_body_switches() {
    for (w, h) in VIEWS {
        let mut state = editor();
        state.set_single_selection(NodeId::new("leaf-b"));
        state.viewport.pan(80.0, 120.0);
        let pose = state.viewport;
        let selection = state.selection.clone();
        let rail = EditorWorkspaceLayout::new(&state, w, h).sidebar;
        let layers = flow::tab_row(&state, rail).unwrap();
        assert_eq!(layers.row, Rect::xywh(8.0, 56.0, 378.0, 43.0));
        assert_eq!(layers.layers, Rect::xywh(255.0, 68.0, 29.0, 29.0));
        assert_eq!(layers.slides, Rect::xywh(285.0, 68.0, 29.0, 29.0));
        let row = || SidebarPointerSurface::Tabs(&layers);
        let slides = center(layers.slides);
        assert_eq!(row().hover(&mut state, slides), (true, true));
        assert_eq!(state.editor_ui.slides_panel.tab, LeftPanelTab::Layers);
        assert!(row().press(&mut state, slides));
        assert_eq!(state.editor_ui.slides_panel.tab, LeftPanelTab::Layers);
        let gap = Point2D::new(284.0, 78.0);
        assert!(layers.hit(gap).is_none());
        let blank = Point2D::new(314.0, 78.5);
        assert!(layers.hit(blank).is_none());
        assert_eq!(
            layers.hit(center(layers.components)),
            Some(SlidesPanelTarget::ComponentsTab)
        );
        assert_eq!(
            layers.hit(center(layers.libraries)),
            Some(SlidesPanelTarget::LibrariesTab)
        );
        assert_eq!(row().hover(&mut state, gap), (true, true));
        assert_eq!(flow::tab_release(&mut state), SlidesRelease::Cancelled);
        for point in [gap, blank] {
            assert!(row().press(&mut state, point));
            assert!(state.editor_ui.slides_panel.pressed.is_none());
        }
        assert!(!row().press(&mut state, Point2D::new(430.0, 78.5)));
        assert!(row().press(&mut state, slides));
        assert_eq!(
            flow::tab_release(&mut state),
            SlidesRelease::SelectTab(LeftPanelTab::Slides)
        );
        assert!(flow::select_tab_at(&mut state, LeftPanelTab::Slides, 10));
        let chips = flow::slides(&state);
        let layout = flow::layout(&state, &chips, &LayoutScene::default(), rail, h).unwrap();
        assert_eq!(layout.tabs.layers, layers.layers);
        assert_eq!(layout.tabs.slides, layers.slides);
        assert_eq!(layout.title, Rect::xywh(8.0, 99.0, 378.0, 48.0));
        assert_eq!(layout.row_rect(0), Rect::xywh(20.0, 159.0, 354.0, 160.0));
        assert_eq!(
            layout.hit(center(layout.actions.present)),
            Some(SlidesPanelTarget::Present)
        );
        assert_eq!(state.selection.set, selection.set);
        assert_eq!(state.selection.anchor, selection.anchor);
        assert_eq!(state.viewport, pose);
        assert!(state.right_rail_visible());
    }
}

#[test]
fn workbench_navigation_layer_chips_and_hit_bands_keep_separate_insets() {
    for (w, h) in VIEWS {
        let mut state = editor();
        let nested = NodeId::new("leaf-a");
        state.set_single_selection(nested.clone());
        state.editor_ui.hovered_layer_id = Some(NodeId::new("stack-a"));
        let rail = EditorWorkspaceLayout::new(&state, w, h).sidebar;
        let content = flow::layers_content_rect(&state, rail);
        let panel = LayerPanel::from_editor(&state);
        let regions = panel.regions(content);
        let root = panel.inner_layer_row(content, regions.layers_rows_top);
        let child = panel.inner_layer_row(
            content,
            regions.layers_rows_top + panel.metrics.layer_row_height,
        );
        assert_eq!(root, Rect::xywh(9.0, 153.0, 376.0, 28.0));
        let root_chip = Rect::xywh(15.0, 153.0, 364.0, 28.0);
        let child_chip = Rect::xywh(15.0, 181.0, 364.0, 28.0);
        assert_eq!(layer_row_chip(root, panel.metrics), root_chip);
        assert_eq!(layer_row_chip(child, panel.metrics), child_chip);
        let collapse = collapse_target(root, panel.metrics.row_pad_x, 0.0, panel.metrics);
        assert_eq!(collapse, Rect::xywh(19.0, 153.0, 16.0, 28.0));
        assert_eq!(
            panel.hit_test(content, center(collapse)),
            Some(LayerPanelHit::ToggleCollapsed(NodeId::new("stack-a")))
        );
        assert_eq!(
            panel.hit_test(content, Point2D::new(12.0, 195.0)),
            Some(LayerPanelHit::Layer(nested))
        );
        assert_eq!(panel.hit_test(content, Point2D::new(150.0, 146.5)), None);
        let palette = SidebarColors::new(&panel.theme);
        let mut backend = CaptureBackend::default();
        panel.paint(
            &mut PaintCx {
                backend: &mut backend,
            },
            content,
        );
        assert!(backend
            .rect_fills
            .contains(&(Rect::xywh(8.0, 146.0, 378.0, 1.0), palette.divider)));
        assert!(backend
            .round_fills
            .contains(&(root_chip, 4.0, palette.row_hover)));
        assert!(backend
            .round_fills
            .contains(&(child_chip, 4.0, palette.row_selected)));
    }
}

#[test]
fn workbench_navigation_preserves_page_add_switch_and_independent_scroll() {
    let mut state = editor();
    let rect = Rect::xywh(8.0, 95.0, 378.0, 390.0);
    let panel = LayerPanel::from_editor(&state);
    let regions = panel.regions(rect);
    let plus = add_page_target(rect, regions.pages_header_y, panel.metrics);
    assert!(regions.pages_header_y > regions.layers_rows_top + regions.layers_view_h);
    let hit = panel.hit_test(rect, center(plus)).unwrap();
    assert_eq!(hit, LayerPanelHit::AddPage);
    super::press_flow::apply_layer_panel_click(&mut state, &panel, hit, 100, false);
    assert_eq!(state.ui.active_page_index, 2);
    assert_eq!(
        state.active_children().len(),
        1,
        "the real page starter is preserved"
    );
    for _ in 0..8 {
        assert!(state.add_page().is_some());
    }
    let panel = LayerPanel::from_editor(&state);
    let regions = panel.regions(rect);
    let pages_point = Point2D::new(100.0, regions.pages_rows_top + 16.0);
    assert_eq!(
        panel.hit_test(rect, pages_point),
        Some(LayerPanelHit::Page(0))
    );
    assert!(regions.pages.max_offset > 32.0);
    assert_eq!(
        scroll_layer_panel(&mut state, &panel, rect, pages_point, 0.0, -32.0),
        Some(true)
    );
    let panel = LayerPanel::from_editor(&state);
    assert_eq!(
        panel.hit_test(rect, pages_point),
        Some(LayerPanelHit::Page(1))
    );
    assert_eq!(state.editor_ui.layer_layers_scroll.offset, 0.0);
    let hit = panel.hit_test(rect, pages_point).unwrap();
    super::press_flow::apply_layer_panel_click(&mut state, &panel, hit, 200, false);
    assert_eq!(state.ui.active_page_index, 1);
}

#[test]
fn workbench_navigation_reserves_no_hit_for_unavailable_tabs() {
    let mut state = editor();
    let rail = EditorWorkspaceLayout::new(&state, 820.0, 900.0).sidebar;
    let initial = flow::tab_row(&state, rail).unwrap();
    state.set_active_page(1);
    state.editor_ui.slides_panel.tab = LeftPanelTab::Slides;
    let empty = flow::tab_row(&state, rail).unwrap();
    assert_eq!(empty.active, LeftPanelTab::Layers);
    assert_eq!(empty.layers, initial.layers);
    assert!(empty.hit(center(initial.slides)).is_none());
}
