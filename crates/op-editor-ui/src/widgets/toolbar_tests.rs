use super::*;
use crate::accessibility_regions::{editor_tree_update, RegionPlacement};
use crate::layout_scene::LayoutScene;
use crate::widgets::editor_menus::{self, Effect};
use crate::widgets::host_canvas_geometry as geometry;
use crate::widgets::{test_capture_backend::CaptureBackend, LayerPanel};

fn center(rect: Rect) -> Point2D {
    Point2D::new(
        rect.origin.x + rect.size.x / 2.0,
        rect.origin.y + rect.size.y / 2.0,
    )
}

#[test]
fn primitive_body_arms_last_shape_and_only_chevron_opens_picker() {
    let mut state = EditorState::new();
    state.editor_ui.shape_tool = Tool::Ellipse;
    let toolbar = Toolbar::for_editor(&state);
    let rect = Rect::xywh(8.0, 200.0, TOOLBAR_WIDTH, HEIGHT);
    let disclosure = toolbar.shape_slot_rect(rect).unwrap();
    assert_eq!(
        toolbar.hit_test(rect, center(disclosure)),
        Some(ToolbarHit::ToggleShapePicker)
    );
    let shape = toolbar.slots(rect)[3];
    assert_eq!(
        toolbar.hit_test(rect, center(shape.rect)),
        Some(ToolbarHit::Tool(Tool::Ellipse))
    );
    assert_eq!(toolbar.slots(rect)[5].hit, ToolbarHit::Tool(Tool::Pen));
}

#[test]
fn side_actions_and_tools_have_distinct_targets_in_short_windows() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    let toolbar = Toolbar::for_editor(&state);
    let rect = Rect::xywh(8.0, 48.0, TOOLBAR_WIDTH, 233.0);
    let slots = toolbar.slots(rect);
    assert_eq!(
        slots[0].hit,
        ToolbarHit::Action(ToolbarAction::ToggleSidebar)
    );
    if toolbar.hides_sidebar_circle() {
        let old_circle_center = center(toolbar.band(rect, 0.0, 0.0, TOOLBAR_WIDTH, TOOLBAR_WIDTH));
        assert_eq!(slots[0].rect, Rect::ZERO);
        assert!(!toolbar.owns_surface(rect, old_circle_center));
        assert!(!toolbar.consumes_press(rect, old_circle_center));
        assert_eq!(toolbar.hit_test(rect, old_circle_center), None);
    }
    assert_eq!(
        slots.last().unwrap().hit,
        ToolbarHit::Action(ToolbarAction::CommandPalette)
    );
    for slot in slots.into_iter().filter(|slot| slot.rect.size.y > 0.0) {
        assert!(rect.contains(center(slot.rect)));
        assert_eq!(toolbar.hit_test(rect, center(slot.rect)), Some(slot.hit));
    }
    let trigger = toolbar.primitives_disclosure_rect(rect);
    assert_eq!(
        toolbar.hit_test(rect, Point2D::new(center(trigger).x, trigger.origin.y)),
        Some(ToolbarHit::ToggleShapePicker)
    );
}

#[test]
fn r80_shared_rail_slots_expose_only_real_controls_and_paint_their_states() {
    for (w, h) in [(1298.0, 1029.0), (820.0, 900.0), (1579.0, 1130.0)] {
        for (sidebar, rail_x) in [(true, 394.0), (false, 8.0)] {
            let mut state = EditorState::new();
            state.editor_ui.home.hide();
            state.editor_ui.sidebar_open = sidebar;
            state
                .editor_ui
                .set_host_locale_override(Some(op_i18n::Locale::EnUs));
            let rail = geometry::toolbar_rect_for(&state, w, h);
            let toolbar = Toolbar::for_editor(&state);
            let top_offset = if toolbar.hides_sidebar_circle() {
                44.0
            } else {
                0.0
            };
            let height = 468.0 - top_offset;
            let rail_y = (h - height) / 2.0;
            assert_eq!(rail, Rect::xywh(rail_x, rail_y, 36.0, height));
            let panel = LayerPanel::from_editor(&state);
            let scene = LayoutScene {
                pages: Vec::new(),
                active_page_index: 0,
            };
            let semantic = editor_tree_update(
                &state,
                &scene,
                &panel,
                0,
                RegionPlacement {
                    viewport_width: w,
                    viewport_height: h,
                    ai_chat_rect: None,
                    chat_owner: 0,
                    status_bar_rect: None,
                    slides_rail: None,
                    dashboard_trigger: Rect::ZERO,
                    file_menu_trigger: Rect::ZERO,
                },
            );
            let mut backend = CaptureBackend::default();
            toolbar.paint(
                &mut PaintCx {
                    backend: &mut backend,
                },
                rail,
            );
            let (first_y, first_h) = if toolbar.hides_sidebar_circle() {
                assert!(semantic.nodes.iter().all(|(id, _)| id.0 != 3010));
                (rail_y, COLUMN_HEIGHT)
            } else {
                (rail_y, TOOLBAR_WIDTH)
            };
            assert_eq!(
                backend.round_fills[0],
                (
                    Rect::xywh(rail_x, first_y, 36.0, first_h),
                    18.0,
                    Color::rgb_u8(39, 39, 42)
                )
            );

            let labels = [
                "Sidebar",
                "Move",
                "Move Tools",
                "Rectangle",
                "Primitives",
                "Pen",
                "Text",
                "Frame",
                "Note",
                "Browser",
                "Hand",
                "Comment mode",
                "Variables",
                "Find layers",
                "Command palette",
            ];
            for ((slot, label), y) in toolbar.slots(rail).into_iter().zip(labels).zip([
                4.0, 48.0, 76.0, 92.0, 120.0, 136.0, 168.0, 200.0, 232.0, 264.0, 296.0, 328.0,
                360.0, 392.0, 436.0,
            ]) {
                if label == "Sidebar" && toolbar.hides_sidebar_circle() {
                    assert_eq!(slot.rect, Rect::ZERO);
                    continue;
                }
                let height = if matches!(label, "Primitives" | "Move Tools") {
                    12.0
                } else {
                    28.0
                };
                let expect = Rect::xywh(rail_x + 4.0, rail_y + y - top_offset, 28.0, height);
                assert_eq!(slot.rect, expect);
                assert_eq!(toolbar.hit_test(rail, center(expect)), Some(slot.hit));
                let (_, node) = semantic
                    .nodes
                    .iter()
                    .find(|(_, n)| n.role() == accesskit::Role::Button && n.label() == Some(label))
                    .unwrap_or_else(|| panic!("missing semantic rail control {label}"));
                assert_eq!(
                    node.bounds(),
                    Some(accesskit::Rect::new(
                        expect.origin.x.into(),
                        expect.origin.y.into(),
                        (expect.origin.x + expect.size.x).into(),
                        (expect.origin.y + expect.size.y).into(),
                    ))
                );
                if label == "Move" {
                    assert_eq!(node.toggled(), Some(accesskit::Toggled::True));
                    assert_eq!(node.keyboard_shortcut(), Some("V"));
                    assert!(backend.round_fills.contains(&(
                        expect,
                        14.0,
                        Color::rgb_u8(46, 46, 50)
                    )));
                }
                if matches!(label, "Frame" | "Variables" | "Primitives" | "Move Tools") {
                    let size = height.min(16.0);
                    let at = center(expect) - Point2D::splat(size * 0.5);
                    assert!(backend
                        .svg_strokes
                        .iter()
                        .any(
                            |(_, origin, scale, ink, stroke)| (*origin, *scale, *ink, *stroke)
                                == (at, size, Color::rgb_u8(244, 244, 245), 1.0)
                        ));
                }
            }
            let disclosure = Point2D::new(rail_x + 18.0, rail_y + 82.0 - top_offset);
            assert!(toolbar.owns_surface(rail, disclosure));
            assert_eq!(
                toolbar.hit_test(rail, disclosure),
                Some(ToolbarHit::ToggleMoveTools)
            );
        }
    }
}

#[test]
fn move_tools_uses_keyboard_and_returns_to_the_real_disclosure() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.editor_ui.reduced_motion = true;
    let panel = LayerPanel::from_editor(&state);
    let size = (820.0, 900.0);
    let trigger = editor_menus::MOVE_TOOLS_TRIGGER_ID;
    assert!(matches!(
        editor_menus::accessibility_action(&mut state, &panel, size, trigger, false, 0),
        Some(Effect::Handled)
    ));
    assert!(editor_menus::move_tools::open(&state));
    assert_eq!(
        editor_menus::keyboard(&mut state, "End", (false, false, false), 0),
        Some(Effect::Handled)
    );
    assert_eq!(
        editor_menus::keyboard(&mut state, "Enter", (false, false, false), 0),
        Some(Effect::Tool(Tool::Scale))
    );
    assert_eq!(
        state.editor_ui.editor_menus.returned_focus,
        Some(MenuFocus::MoveTools)
    );
    assert!(!editor_menus::move_tools::open(&state));
    op_editor_core::host_keyboard_transitions::set_active_tool(&mut state, Tool::Scale);
    op_editor_core::host_keyboard_transitions::set_active_tool(&mut state, Tool::Rect);
    let bar = Toolbar::for_editor(&state);
    let rail = geometry::toolbar_rect_for(&state, size.0, size.1);
    assert_eq!(bar.slots(rail)[1].hit, ToolbarHit::Tool(Tool::Scale));
    assert!(!bar.active_slot(ToolbarHit::Tool(Tool::Scale)));
}

#[test]
fn r80_rail_focus_uses_existing_tool_and_toggle_effects() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    let panel = LayerPanel::from_editor(&state);
    let size = (820.0, 900.0);
    assert!(matches!(
        editor_menus::accessibility_action(&mut state, &panel, size, 71_004, true, 0),
        Some(Effect::Handled)
    ));
    assert_eq!(
        state.editor_ui.editor_menus.returned_focus,
        Some(MenuFocus::RailTool(Tool::Select))
    );
    assert!(matches!(
        editor_menus::keyboard(&mut state, "Enter", (false, false, false), 0),
        Some(Effect::Tool(Tool::Select))
    ));
    assert!(editor_menus::keyboard(&mut state, "k", (false, false, false), 0).is_none());
    assert!(matches!(
        editor_menus::accessibility_action(&mut state, &panel, size, 71_009, false, 0),
        Some(Effect::RailAction(ToolbarAction::ToggleComments))
    ));
    assert!(matches!(
        editor_menus::accessibility_action(&mut state, &panel, size, 71_010, false, 0),
        Some(Effect::RailAction(ToolbarAction::ToggleVariablesPanel))
    ));
}
