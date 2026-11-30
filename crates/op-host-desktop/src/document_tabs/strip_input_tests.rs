use super::*;
use op_editor_core::TopBarButton as B;
use op_editor_ui::widgets::{editor_workspace::top_bar_rect, TopBar};
use op_editor_ui::Point2D;

fn app(width: f32) -> DesktopApp {
    crate::test_config_root::guard_user_config();
    let mut app = DesktopApp::new(None);
    app.viewport_width = width;
    app.viewport_height = if width > 1000.0 { 1130.0 } else { 760.0 };
    app.host.editor_state_mut().editor_ui.home.hide();
    app.host.editor_state_mut().editor_ui.reduced_motion = true;
    app.sync_document_tab_view();
    app
}

fn active(app: &DesktopApp) -> DocumentTabId {
    app.document_tabs.active.unwrap()
}

fn order(app: &DesktopApp) -> Vec<DocumentTabId> {
    app.document_tabs.slots.iter().map(|slot| slot.id).collect()
}

fn action(app: &mut DesktopApp, action: FileAction) {
    assert_eq!(app.dispatch_document_tab_action(action), Some(true));
}

fn button(app: &DesktopApp, button: B) -> Point2D {
    let rect = TopBar::for_editor(app.host.editor_state())
        .button_rect(top_bar_rect(app.viewport_width), button)
        .unwrap();
    rect.origin + rect.size * 0.5
}

fn press(app: &mut DesktopApp, id: DocumentTabId) {
    let p = button(app, B::ActivateDocumentTab(id));
    (app.cursor_x, app.cursor_y) = (p.x, p.y);
    assert!(app
        .host
        .apply_press(p.x, p.y, app.viewport_width, app.viewport_height));
    app.arm_pressed_document_tab();
    let pending = app
        .host
        .editor_state_mut()
        .editor_ui
        .pending_file_action
        .take();
    assert_eq!(pending, Some(FileAction::ActivateDocumentTab(id)));
    app.dispatch_document_tab_action(pending.unwrap());
    assert_eq!(active(app), id);
}

fn read_only_capture(app: &mut DesktopApp, name: &str) {
    let Some(out) = std::env::var_os("OP_R282_OUTPUT") else {
        return;
    };
    let (w, h) = (app.viewport_width, app.viewport_height);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((2.0 * w) as i32, (2.0 * h) as i32)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    let mut backend = op_host_native::NativeBackend::with_dpi(2.0);
    // First paint brings the host's text-measure callback and caches up
    // to the same state as the second, steady frame in a real window.
    for _ in 0..2 {
        let canvas = surface.canvas();
        canvas.clear(skia_safe::Color::TRANSPARENT);
        let mut frame = op_host_native::NativeFrameBackend::new(&mut backend, canvas);
        app.host.paint(&mut frame, w, h);
    }
    let png = surface
        .image_snapshot()
        .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
        .unwrap();
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join(name), png.as_bytes()).unwrap();
}

#[test]
fn document_tab_strip_wheel_keeps_canvas_and_library_panels_in_place() {
    // The real desktop entry point registers the embedded Inter face
    // before a document opens. Use the same fonts for this raster replay.
    crate::bundled_fonts::register();
    let catalog = include_bytes!("../../assets/starter-library.op");
    let scratch = tempfile::tempdir().unwrap();
    for width in [1280.0, 820.0] {
        let mut app = app(width);
        for i in 0..8 {
            let path = scratch.path().join(format!("{i:02} Field notes board.op"));
            std::fs::write(&path, catalog).unwrap();
            assert!(app.open_document_tab(path));
        }
        action(&mut app, FileAction::OpenBundledLibrary);
        let lib = active(&app);
        assert!(!app.host.editor_state().editor_ui.missing_fonts_modal_open);
        assert!(app.host.apply_toggle_comment_mode());
        let before_order = order(&app);
        let before_view = app.host.editor_state().viewport;
        let before_doc = app.host.editor_state().doc.clone();
        let zoom = before_view.zoom;
        if width == 1280.0 {
            assert!((zoom - 0.4).abs() < 1.0e-4);
        }
        let p = button(&app, B::ActivateDocumentTab(lib));
        (app.cursor_x, app.cursor_y) = (p.x, p.y);
        let new_button = button(&app, B::NewFile);
        let home_button = button(&app, B::Home);
        let before_scroll = app.host.editor_state().editor_ui.document_tab_scroll_x;
        assert!(before_scroll > 100.0);
        read_only_capture(&mut app, &format!("library-{}-warm.png", width as u32));
        read_only_capture(&mut app, &format!("library-{}-rest.png", width as u32));
        assert!(app.scroll_document_tab_strip(6.0, 49.0));
        let after_wheel = app.host.editor_state().editor_ui.document_tab_scroll_x;
        assert!((before_scroll - after_wheel - 49.0).abs() < 0.01);
        assert!(app.scroll_document_tab_strip(37.0, 1.0));
        let after_pan = app.host.editor_state().editor_ui.document_tab_scroll_x;
        assert!((after_wheel - after_pan - 37.0).abs() < 0.01);

        read_only_capture(&mut app, &format!("library-{}-scrolled.png", width as u32));
        assert_eq!(active(&app), lib);
        assert_eq!(order(&app), before_order);
        assert_eq!(app.host.editor_state().viewport, before_view);
        assert_eq!(app.host.editor_state().doc, before_doc);
        assert!(app.host.editor_state().editor_ui.comments.mode);
        assert_eq!(button(&app, B::NewFile), new_button);
        assert_eq!(button(&app, B::Home), home_button);
        assert!(app.scroll_document_tab_strip(0.0, 1_000_000.0));
        assert_eq!(app.host.editor_state().editor_ui.document_tab_scroll_x, 0.0);
        assert!(app.scroll_document_tab_strip(0.0, 12.0)); // no fallthrough at the limit
        (app.cursor_x, app.cursor_y) = (new_button.x, new_button.y);
        assert!(!app.scroll_document_tab_strip(0.0, 30.0));

        assert_eq!(
            std::fs::read(scratch.path().join("00 Field notes board.op")).unwrap(),
            catalog
        );
    }
}

#[test]
fn document_tab_drag_commits_only_the_window_order_and_cancels_cleanly() {
    let mut app = app(1280.0);
    let a = active(&app);
    app.host
        .editor_state_mut()
        .chat
        .input
        .set_text("Keep this draft with A");
    let a_doc = app.host.editor_state().doc.clone();
    let a_camera = app.host.editor_state().viewport;
    action(&mut app, FileAction::New);
    let b = active(&app);
    action(&mut app, FileAction::New);
    let c = active(&app);
    press(&mut app, a); // genuine inactive-tab press activates before the drag
    let a_x = app.cursor_x;
    assert_eq!(app.drag_document_tab(a_x + 3.0), Some(false));
    assert!(app
        .host
        .editor_state()
        .editor_ui
        .document_tab_drag
        .is_none());

    let target_x = button(&app, B::ActivateDocumentTab(c)).x;
    app.pending_cursor_move = Some((target_x, 32.0));
    assert!(app.drain_pending_cursor_move());
    let preview = app.host.editor_state().editor_ui.document_tab_drag.unwrap();
    assert_eq!(preview.id, a);
    assert_eq!(preview.target_index, 2);
    assert_eq!(order(&app), vec![a, b, c]);
    let epoch = app.host.document_epoch();
    assert!(app.release_document_tab_drag());
    assert_eq!(order(&app), vec![b, c, a]);
    assert_eq!(app.host.document_epoch(), epoch);
    assert_eq!(app.host.editor_state().doc, a_doc);
    assert_eq!(app.host.editor_state().viewport, a_camera);
    assert_eq!(
        app.host.editor_state().chat.input.text(),
        "Keep this draft with A"
    );

    press(&mut app, a);
    let target_x = button(&app, B::ActivateDocumentTab(b)).x;
    assert_eq!(app.drag_document_tab(target_x), Some(true));
    assert!(app.cancel_document_strip_pointer());
    assert!(!app.release_document_tab_drag());
    assert_eq!(order(&app), vec![b, c, a]);
    assert!(app
        .host
        .editor_state()
        .editor_ui
        .document_tab_drag
        .is_none());
}

#[test]
fn document_tab_middle_click_closes_the_target_and_not_the_canvas_or_active_tab() {
    let mut app = app(820.0);
    let a = active(&app);
    action(&mut app, FileAction::New);
    let b = active(&app);
    let p = button(&app, B::ActivateDocumentTab(a));
    let moved = button(&app, B::ActivateDocumentTab(b));
    let camera = app.host.editor_state().viewport;
    (app.cursor_x, app.cursor_y) = (p.x, p.y);
    assert!(app.arm_middle_document_tab());
    (app.cursor_x, app.cursor_y) = (moved.x, moved.y);
    assert!(app.release_middle_document_tab());
    assert_eq!(order(&app), vec![a, b]);
    (app.cursor_x, app.cursor_y) = (p.x, p.y);
    assert!(app.arm_middle_document_tab() && app.release_middle_document_tab());
    assert_eq!(order(&app), vec![b]);
    assert_eq!(active(&app), b);
    assert_eq!(app.host.editor_state().viewport, camera);
}
