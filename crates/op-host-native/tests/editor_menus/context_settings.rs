//! Settings uses the same accessible disclosure from Layers and empty canvas.

use super::document_clipboard::{member, open};
use super::*;
use op_editor_core::AgentSettingsTab;

const OPENER: u64 = 71_256;
const CHILD: u64 = 71_290;
const PIXEL_GRID: u64 = 71_291;
const SNAP_PIXEL: u64 = 71_292;
const SNAP_OBJECTS: u64 = 71_293;
const OPEN_SETTINGS: u64 = 71_294;

fn delayed_frame(host: &mut WidgetHostNative, size: Size, now: &mut u64, name: &str) {
    *now += 250;
    frame(host, size, *now, name);
}

fn checked(tr: &TreeUpdate, id: u64, expected: bool) {
    let item = member(tr, id);
    assert_eq!(item.role(), Role::MenuItemCheckBox);
    assert_eq!(
        item.toggled(),
        Some(if expected {
            Toggled::True
        } else {
            Toggled::False
        })
    );
}

fn scratch(state: EditorState) -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    assert!(host.install_imported_state(state));
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.home.hide();
    ui.set_host_locale_override(Some(Locale::EnUs));
    host
}

#[test]
fn layer_settings_keeps_menus_and_keyboard_focus_without_document_history() {
    let size = (1298.0, 1029.0);
    let mut host = scratch(EditorState::from_document(
        op_pen_loader::load_canonical(FIXTURE).unwrap().value,
    ));
    let before = host.editor_state().doc.clone();
    let mut now = 4000;
    frame(&mut host, size, now, "r129-before");
    let source = open(&mut host, size, "Rectangle", &mut now);
    key(&mut host, "End");
    assert_eq!(tree(&mut host, size).focus.0, OPENER);
    key(&mut host, "ArrowRight");
    delayed_frame(&mut host, size, &mut now, "r129-layer-settings");
    let tr = tree(&mut host, size);
    let root = bounds(&tr, LAYER_MENU_ID).unwrap();
    let child = bounds(&tr, CHILD).unwrap();
    assert_eq!(child.x0 - root.x1, 4.0);
    assert!((child.x1 - child.x0 - 160.40625).abs() < 0.01);
    assert_eq!(child.y1 - child.y0, 129.0);
    assert_eq!(tr.focus.0, PIXEL_GRID);
    let rows =
        [PIXEL_GRID, SNAP_PIXEL, SNAP_OBJECTS, OPEN_SETTINGS].map(|id| bounds(&tr, id).unwrap());
    assert_eq!(rows.map(|r| r.y1 - r.y0), [28.0; 4]);
    assert_eq!(rows[0].y0 - child.y0, 4.0);
    assert_eq!(rows[3].y0 - rows[2].y1, 9.0);

    for id in [PIXEL_GRID, SNAP_PIXEL, SNAP_OBJECTS] {
        checked(&tr, id, true);
    }
    click(&mut host, size, rows[1]);
    let toggled = tree(&mut host, size);
    checked(&toggled, PIXEL_GRID, true);
    checked(&toggled, SNAP_PIXEL, false);
    checked(&toggled, SNAP_OBJECTS, true);
    assert_eq!(toggled.focus.0, SNAP_PIXEL);
    assert!(bounds(&toggled, CHILD).is_some() && bounds(&toggled, LAYER_MENU_ID).is_some());
    key(&mut host, "ArrowDown");
    key(&mut host, " ");
    checked(&tree(&mut host, size), SNAP_OBJECTS, false);
    key(&mut host, "Escape");
    delayed_frame(&mut host, size, &mut now, "r129-layer-child-dismissed");
    let tr = tree(&mut host, size);
    assert_eq!(tr.focus.0, OPENER);
    assert!(bounds(&tr, CHILD).is_none() && bounds(&tr, LAYER_MENU_ID).is_some());
    key(&mut host, "Escape");
    delayed_frame(&mut host, size, &mut now, "r129-layer-root-dismissed");
    assert_eq!(tree(&mut host, size).focus.0, source);
    assert_eq!(host.editor_state().doc, before);
    assert!(!host.editor_state().history.can_undo());
}

#[test]
fn blank_canvas_settings_flips_and_opens_the_actual_system_tab() {
    let size = (820.0, 760.0);
    let mut host = scratch(EditorState::new());
    let before = host.editor_state().doc.clone();
    let mut now = 6000;
    frame(&mut host, size, now, "r129-blank");
    assert!(host.apply_right_press(555.0, 455.0, size.0, size.1));
    delayed_frame(&mut host, size, &mut now, "r129-blank-root");
    key(&mut host, "End");
    key(&mut host, "ArrowRight");
    delayed_frame(&mut host, size, &mut now, "r129-blank-child");
    let tr = tree(&mut host, size);
    assert_eq!(
        bounds(&tr, LAYER_MENU_ID).unwrap().x0 - bounds(&tr, CHILD).unwrap().x1,
        4.0
    );
    key(&mut host, "Escape");
    delayed_frame(&mut host, size, &mut now, "r129-blank-child-hidden");
    assert_eq!(tree(&mut host, size).focus.0, OPENER);
    key(&mut host, "Escape");
    delayed_frame(&mut host, size, &mut now, "r129-blank-root-hidden");
    assert_eq!(tree(&mut host, size).focus.0, 4000);

    assert!(host.apply_right_press(555.0, 455.0, size.0, size.1));
    delayed_frame(&mut host, size, &mut now, "r129-blank-root-again");
    key(&mut host, "End");
    key(&mut host, "ArrowRight");
    key(&mut host, "End");
    key(&mut host, "Enter");
    delayed_frame(&mut host, size, &mut now, "r129-system");
    let ui = &host.editor_state().editor_ui;
    assert!(ui.agent_settings_open);
    assert_eq!(ui.agent_settings.tab, AgentSettingsTab::System);
    assert!(bounds(&tree(&mut host, size), LAYER_MENU_ID).is_none());
    assert_eq!(host.editor_state().doc, before);
    assert!(!host.editor_state().history.can_undo());
}
