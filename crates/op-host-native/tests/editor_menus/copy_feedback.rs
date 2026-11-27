//! Paint confirmed receipts through Skia without calling the OS clipboard.

use super::*;
use op_editor_core::editor_ui_state::editor_menus::CopyAsFormat;

fn status(host: &mut WidgetHostNative, size: Size, text: &str) -> Option<Rect> {
    tree(host, size).nodes.iter().find_map(|(_, node)| {
        (node.role() == Role::Status && node.label() == Some(text))
            .then(|| node.bounds())
            .flatten()
    })
}

fn rgb(image: &skia_safe::Image, point: (f64, f64)) -> [u8; 3] {
    let c = image
        .peek_pixels()
        .unwrap()
        .get_color(((point.0 * 2.0) as i32, (point.1 * 2.0) as i32));
    [c.r(), c.g(), c.b()]
}

#[test]
fn native_feedback_tracks_only_the_acknowledged_format_and_paints_the_observed_motion() {
    let doc = op_pen_loader::load_canonical(FIXTURE).unwrap().value;
    let formats = [
        ("Copy as HTML + CSS", CopyAsFormat::Html),
        ("Copy as HTML + Tailwind", CopyAsFormat::Tailwind),
        ("Copy as JSON", CopyAsFormat::Json),
        ("Copy as PNG", CopyAsFormat::Png),
        ("Copy as SVG", CopyAsFormat::Svg),
    ];
    for size @ (w, h) in [(1298.0, 1029.0), (820.0, 760.0)] {
        for (index, (label, format)) in formats.into_iter().enumerate() {
            let mut host = WidgetHostNative::new();
            host.install_imported_state(EditorState::from_document(doc.clone()));
            let ui = &mut host.editor_state_mut().editor_ui;
            ui.home.hide();
            ui.set_host_locale_override(Some(Locale::EnUs));
            ui.reduced_motion = true;
            ui.editor_menus.layer_png_copy_available = true;
            frame(&mut host, size, 1_000, "copy-feedback-initial");
            let tr = tree(&mut host, size);
            let (_, row) = item(&tr, Role::TreeItem, |name| name == "Rectangle");
            let (eye, _) = item(&tr, Role::Button, |name| {
                name == "Rectangle · Toggle Visibility"
            });
            let (_, y) = center(row);
            host.apply_cursor_move(199.0, y);
            assert!(host.apply_right_press(199.0, y, w, h));
            let (opener, copy_as) = item(&tree(&mut host, size), Role::MenuItem, |name| {
                name == "Copy as"
            });
            let (camera, selection) = (
                host.editor_state().viewport,
                host.editor_state().selection.clone(),
            );
            if index % 2 == 0 {
                click(&mut host, size, copy_as);
                let (_, rect) = item(&tree(&mut host, size), Role::MenuItem, |name| name == label);
                click(&mut host, size, rect);
            } else {
                key(&mut host, "ArrowDown");
                key(&mut host, "ArrowDown");
                key(&mut host, "ArrowRight");
                for _ in 0..index {
                    key(&mut host, "ArrowDown");
                }
                key(&mut host, "Enter");
            }
            if format == CopyAsFormat::Png {
                assert!(host.take_layer_png_copy().is_some());
            } else {
                let (tag, bytes) = host.take_layer_text_copy().expect("tagged text request");
                assert_eq!(tag, format);
                assert!(!bytes.is_empty());
            }
            assert!(host.editor_state().chat.pending_copy_text.is_none());
            let text = format!("Copied as {}", format.receipt_name());
            assert!(status(&mut host, size, &text).is_none());
            host.finish_layer_clipboard_write(format, false, 1_300);
            let original = frame(&mut host, size, 1_400, "copy-feedback-unconfirmed");
            assert!(status(&mut host, size, &text).is_none());
            host.editor_state_mut().editor_ui.reduced_motion = false;
            // Stand-in for the confirmed adapter result. Do not touch the OS.
            host.finish_layer_clipboard_write(format, true, 1_500);
            let into = frame(&mut host, size, 1_600, "copy-feedback-enter");
            let enter = status(&mut host, size, &text).unwrap();
            let shown = frame(&mut host, size, 1_900, "copy-feedback-shown");
            let steady = status(&mut host, size, &text).unwrap();
            assert_eq!((steady.y0, steady.height()), (52.0, 53.5));
            let canvas = op_editor_ui::widgets::host_canvas_geometry::usable_canvas_rect(
                host.editor_state(),
                w,
                h,
            );
            assert_eq!(steady.x1, f64::from(canvas.origin.x + canvas.size.x - 8.0));
            assert_eq!(steady.width(), f64::from((canvas.size.x - 16.0).min(356.0)));
            assert!((enter.y0 - (52.0 - 53.5 * 0.5915)).abs() < 0.2);
            let at = (steady.x1 - 12.0, steady.y0 + 10.0);
            let under = rgb(&original, at);
            let mid = rgb(&into, at);
            let face = rgb(&shown, at);
            assert_eq!(face, [39, 39, 42]);
            for ((b, m), a) in under.into_iter().zip(mid).zip(face) {
                assert!((m as f32 - (b as f32 + (a as f32 - b as f32) * 0.4085)).abs() < 3.0);
            }
            assert_eq!(tree(&mut host, size).focus.0, eye);
            assert!(bounds(&tree(&mut host, size), opener).is_none());
            frame(&mut host, size, 5_600, "copy-feedback-exit");
            let leaving = status(&mut host, size, &text).unwrap();
            assert!((leaving.y0 - (52.0 - 53.5 * 0.4085)).abs() < 0.2);
            frame(&mut host, size, 5_700, "copy-feedback-hidden");
            assert!(status(&mut host, size, &text).is_none());
            assert_eq!(host.editor_state().doc, doc);
            assert_eq!(host.editor_state().viewport, camera);
            assert_eq!(host.editor_state().selection, selection);
            assert!(!host.editor_state().history.can_undo());
            println!(
                "{w} {text}: enter {enter:?}, steady {steady:?}, exit {leaving:?}, focus {eye}"
            );
        }
    }
}
