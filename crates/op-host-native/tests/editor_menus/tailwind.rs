//! Real Skia layout, focus, actions and text delivery for the Tailwind row.

use super::*;
use op_editor_core::{pen_node_ext::PenNodeExt, walkers, NodeId};

const SAMPLE: &str = include_str!("../../../../docs/testing/fixtures/layer-copy-html.op");
const FRAME: &str = "Copy HTML frame";
const VECTOR: &str = "Copy HTML vector";
const TAILWIND: u64 = 71_275;

fn host() -> WidgetHostNative {
    let doc = op_pen_loader::load_canonical(SAMPLE).unwrap().value;
    let mut state = EditorState::from_document(doc);
    assert!(state.set_active_page(1));
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.home.hide();
    ui.set_host_locale_override(Some(Locale::EnUs));
    ui.reduced_motion = true;
    ui.editor_menus.layer_png_copy_available = true;
    host
}

fn open(host: &mut WidgetHostNative, size: Size, label: &str) -> (u64, u64, Rect) {
    let layers = tree(host, size);
    let (_, row) = item(&layers, Role::TreeItem, |name| name == label);
    let (eye, _) = item(&layers, Role::Button, |name| {
        name.starts_with(&format!("{label} · "))
    });
    let (_, y) = center(row);
    assert!(host.apply_right_press(199.0, y, size.0, size.1));
    let (id, rect) = item(&tree(host, size), Role::MenuItem, |name| name == "Copy as");
    (eye, id, rect)
}

#[test]
fn tailwind_copy_uses_the_static_selection_and_native_text_queue() {
    for size @ (w, _) in [(1298.0, 1029.0), (820.0, 760.0)] {
        let mut host = host();
        frame(&mut host, size, 5500, "tailwind-before");
        let original = host.editor_state().doc.clone();
        let camera = host.editor_state().viewport;
        let mut first = None;
        for (label, activation) in [
            (FRAME, "pointer"),
            (FRAME, "enter"),
            (FRAME, "space"),
            (VECTOR, "semantic"),
        ] {
            let (eye, opener, rect) = open(&mut host, size, label);
            let picked = host.editor_state().selection.clone();
            if activation == "pointer" {
                click(&mut host, size, rect);
            } else {
                key(&mut host, "ArrowDown");
                key(&mut host, "ArrowDown");
                key(&mut host, "ArrowRight");
                key(&mut host, "ArrowDown");
            }
            let child = tree(&mut host, size);
            let (_, target) = item(&child, Role::MenuItem, |name| {
                name == "Copy as HTML + Tailwind"
            });
            let (_, submenu) = item(&child, Role::Menu, |name| name == "Copy as");
            assert_eq!(submenu.height(), 148.0);
            assert!((submenu.x0 - bounds(&child, LAYER_MENU_ID).unwrap().x1 - 4.0).abs() < 0.001);
            if activation == "pointer" {
                let (x, y) = center(target);
                host.apply_cursor_move(x, y);
                frame(&mut host, size, 5500, "tailwind-open");
                click(&mut host, size, target);
            } else {
                assert_eq!(child.focus.0, TAILWIND);
                match activation {
                    "semantic" => assert!(host.apply_a11y_action(TAILWIND, false)),
                    "enter" => key(&mut host, "Enter"),
                    _ => key(&mut host, " "),
                }
            }
            let payload = host
                .editor_state_mut()
                .chat
                .pending_copy_text
                .take()
                .unwrap();
            assert!(
                payload.starts_with("<!DOCTYPE html>") && payload.contains("op-tailwind-utilities")
            );
            assert!(payload.contains("box-border") && !payload.contains(" style="));
            assert!(!payload.contains("<script") && !payload.contains("off-page"));
            if label == FRAME {
                assert!(payload.contains("w-[293px]") && payload.contains("font-bold"));
                assert!(payload.contains("HTML &lt;R28&gt; &amp; local"));
                assert!(!payload.contains("html-vector") && !payload.contains("hidden-layer"));
                if let Some(first) = &first {
                    assert_eq!(first, &payload);
                } else {
                    first = Some(payload.clone());
                }
            } else {
                assert!(payload.contains("w-[144px]") && payload.contains("fill-rule=\"evenodd\""));
                assert!(payload.contains("<path") && !payload.contains("html-frame"));
            }
            let state = host.editor_state();
            assert_eq!(state.selection, picked);
            assert_eq!(state.doc, original);
            assert_eq!(state.viewport, camera);
            assert!(!state.is_dirty() && !state.history.can_undo());
            assert_eq!(tree(&mut host, size).focus.0, eye);
            assert!(bounds(&tree(&mut host, size), opener).is_none());
            if let Some(folder) = std::env::var_os("OPENPENCIL_R8_SKIA_DIR") {
                let file = std::path::PathBuf::from(folder)
                    .join(format!("native-{w}-{activation}-tailwind.html"));
                std::fs::write(file, payload).unwrap();
            }
        }
    }
}

#[test]
fn stale_painted_tailwind_offer_is_checked_again_at_activation() {
    let mut host = host();
    let size = (1298.0, 1029.0);
    frame(&mut host, size, 5600, "tailwind-stale-before");
    let (_, opener, _) = open(&mut host, size, FRAME);
    assert!(host.apply_a11y_action(opener, false));
    assert!(bounds(&tree(&mut host, size), TAILWIND).is_some());
    let id = NodeId::new("html-frame");
    // The row was offered from the painted snapshot. A later hidden layer
    // must not be exported even if neither the popup nor canvas repainted.
    let layer = walkers::find_node_mut(host.editor_state_mut().active_children_mut(), &id).unwrap();
    layer.base_mut().visible = Some(false);
    assert!(
        host.editor_state()
            .editor_ui
            .editor_menus
            .copy_as
            .html_available
    );
    assert!(host.apply_a11y_action(TAILWIND, false));
    assert!(host.editor_state().chat.pending_copy_text.is_none());
    assert!(bounds(&tree(&mut host, size), TAILWIND).is_none());
    assert!(!host.editor_state().history.can_undo());
}
