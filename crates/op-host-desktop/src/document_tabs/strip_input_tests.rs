use super::*;
use op_editor_core::TopBarButton as B;
use op_editor_ui::widgets::{editor_workspace::top_bar_rect, TopBar};
use op_editor_ui::{Point2D, Rect};
use std::time::Duration;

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
    let rect = bounds(app, button);
    rect.origin + rect.size * 0.5
}

fn bounds(app: &DesktopApp, button: B) -> Rect {
    TopBar::for_editor(app.host.editor_state())
        .button_rect(top_bar_rect(app.viewport_width), button)
        .unwrap()
}

fn press(app: &mut DesktopApp, id: DocumentTabId) {
    app.cancel_document_tab_drag();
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

pub(super) fn read_only_capture(app: &mut DesktopApp, env: &str, name: &str) {
    let Some(out) = std::env::var_os(env) else {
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
        read_only_capture(
            &mut app,
            "OP_R282_OUTPUT",
            &format!("library-{}-warm.png", width as u32),
        );
        read_only_capture(
            &mut app,
            "OP_R282_OUTPUT",
            &format!("library-{}-rest.png", width as u32),
        );
        assert!(app.scroll_document_tab_strip(6.0, 49.0));
        let after_wheel = app.host.editor_state().editor_ui.document_tab_scroll_x;
        assert!((before_scroll - after_wheel - 49.0).abs() < 0.01);
        assert!(app.scroll_document_tab_strip(37.0, 1.0));
        let after_pan = app.host.editor_state().editor_ui.document_tab_scroll_x;
        assert!((after_wheel - after_pan - 37.0).abs() < 0.01);

        read_only_capture(
            &mut app,
            "OP_R282_OUTPUT",
            &format!("library-{}-scrolled.png", width as u32),
        );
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
        .document_tab_presentation
        .is_none());

    let target_x = button(&app, B::ActivateDocumentTab(c)).x;
    app.pending_cursor_move = Some((target_x, 32.0));
    assert!(app.drain_pending_cursor_move());
    let preview = app
        .document_tabs
        .interaction
        .as_ref()
        .unwrap()
        .preview
        .unwrap();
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
        .document_tab_presentation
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

const MOTION_FILE: &[u8] = br##"{
  "version": "1.2",
  "children": [
    {"type":"rectangle","id":"fixture","name":"Motion fixture",
      "x":80,"y":120,"width":360,"height":210,
      "fill":[{"type":"solid","color":"#4d6fc7"}]}
  ]
}"##;
const START_MS: u64 = 1_000;
const HALF_EASED: f32 = 0.8392451; // cubic-bezier(0, 0, .2, 1) at 50% elapsed

fn motion_fixture() -> (DesktopApp, tempfile::TempDir, [DocumentTabId; 3]) {
    let mut app = app(1280.0);
    let scratch = tempfile::tempdir().unwrap();
    let titles = [
        "A.op",
        "Executive roadmap for branch operations.op",
        "Planning.op",
    ];
    for (i, title) in titles.into_iter().enumerate() {
        let path = scratch.path().join(title);
        std::fs::write(&path, MOTION_FILE).unwrap();
        if i == 0 {
            app.initial_file = Some(path);
            assert!(app.apply_initial_file());
        } else {
            assert!(app.open_document_tab(path));
        }
    }
    let ids = order(&app).try_into().unwrap();
    app.host.editor_state_mut().editor_ui.reduced_motion = false;
    (app, scratch, ids)
}

fn motion_frame(app: &mut DesktopApp, name: &str) {
    read_only_capture(app, "OP_R283_OUTPUT", &format!("{name}.png"));
}

fn tick(app: &mut DesktopApp, at_ms: u64) -> bool {
    // Consume the last redraw in this windowless harness, then use the same
    // clock/pump entry point that the native event loop calls on a wake.
    app.redraw_pending = false;
    app.redraw_dirty = false;
    app.advance_host_clock(at_ms);
    app.redraw_pending
}

fn expect_wake(app: &DesktopApp, at_ms: Option<u64>) {
    assert_eq!(app.next_document_tab_deadline_ms(), at_ms);
    if let Some(ms) = at_ms {
        let deadline = app.clock_start + Duration::from_millis(ms);
        // Startup and background polls may wake sooner, including after the
        // strip retires. They must not delay a frame requested by the strip.
        assert!(app.next_wake_instant().is_some_and(|wake| wake <= deadline));
    }
}

fn move_tab(app: &mut DesktopApp, x: f32) -> bool {
    // Keep the pointer within the window but off the header. The captured
    // tab, not a canvas or tooltip interaction, must own this move.
    let y = 180.0;
    (app.cursor_x, app.cursor_y) = (x, y);
    app.pending_cursor_move = Some((x, y));
    app.drain_pending_cursor_move()
}

fn release(app: &mut DesktopApp) -> bool {
    let changed = app.release_document_tab_drag();
    app.host
        .apply_release_with_viewport(app.viewport_width, app.viewport_height);
    changed
}

fn tab_bounds(app: &DesktopApp, id: DocumentTabId) -> Rect {
    let activate = bounds(app, B::ActivateDocumentTab(id));
    let close = bounds(app, B::CloseDocumentTab(id));
    Rect::xywh(
        activate.origin.x,
        activate.origin.y,
        close.origin.x + close.size.x - activate.origin.x,
        activate.size.y,
    )
}

fn tab_x(app: &DesktopApp, id: DocumentTabId) -> f32 {
    bounds(app, B::ActivateDocumentTab(id)).origin.x
}

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.006,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn document_tab_motion_tracks_pointer_eases_neighbors_and_commits_after_settle() {
    crate::bundled_fonts::register();
    let (mut app, scratch, [a, b, c]) = motion_fixture();
    tick(&mut app, START_MS);
    press(&mut app, a);
    assert_eq!(order(&app), vec![a, b, c]);
    let [first, second, third] = [a, b, c].map(|id| tab_bounds(&app, id));
    assert!(
        first.size.x < third.size.x && third.size.x < second.size.x,
        "the three motion slots should have distinct widths: {first:?}, {second:?}, {third:?}"
    );
    let span = second.origin.x - first.origin.x;
    let shift_to_last = third.origin.x + third.size.x - (first.origin.x + first.size.x);
    let home = button(&app, B::Home);
    let new = button(&app, B::NewFile);
    let start = app.cursor_x;
    let epoch = app.host.document_epoch();
    let doc = app.host.editor_state().doc.clone();
    let viewport = app.host.editor_state().viewport;
    app.host
        .editor_state_mut()
        .chat
        .input
        .set_text("Keep this draft in A");
    // Keep the font/cache warmup separate from the first motion sample.
    motion_frame(&mut app, "warmup");
    motion_frame(&mut app, "rest");

    assert!(!move_tab(&mut app, start + 3.5));
    assert!(!app.document_tab_drag_started());
    expect_wake(&app, None);
    assert!(move_tab(&mut app, start + 4.0));
    near(tab_x(&app, a), first.origin.x + 4.0);
    near(tab_x(&app, b), second.origin.x);
    expect_wake(&app, None);

    let input = START_MS + 20;
    tick(&mut app, input);
    let pointer_delta = shift_to_last - third.size.x / 2.0 + 9.0;
    assert!(move_tab(&mut app, start + pointer_delta));
    near(tab_x(&app, a), first.origin.x + pointer_delta);
    near(tab_x(&app, b), second.origin.x);
    near(tab_x(&app, c), third.origin.x);
    expect_wake(&app, Some(input + 16));
    motion_frame(&mut app, "drag-input");

    assert!(tick(&mut app, input + 75));
    near(tab_x(&app, a), first.origin.x + pointer_delta);
    near(tab_x(&app, b), second.origin.x - span * HALF_EASED);
    near(tab_x(&app, c), third.origin.x - span * HALF_EASED);
    motion_frame(&mut app, "drag-half");

    let drop = input + 150;
    assert!(tick(&mut app, drop));
    near(tab_x(&app, b), second.origin.x - span);
    near(tab_x(&app, c), third.origin.x - span);
    expect_wake(&app, None); // still held with no neighbor motion
    assert!(release(&mut app));
    near(tab_x(&app, a), first.origin.x + pointer_delta);
    assert_eq!(order(&app), vec![a, b, c]);
    expect_wake(&app, Some(drop + 16));
    motion_frame(&mut app, "drop-input");

    assert!(tick(&mut app, drop + 75));
    near(
        tab_x(&app, a),
        first.origin.x + pointer_delta + (shift_to_last - pointer_delta) * HALF_EASED,
    );
    near(tab_x(&app, b), second.origin.x - span);
    near(tab_x(&app, c), third.origin.x - span);
    assert_eq!(order(&app), vec![a, b, c]);
    motion_frame(&mut app, "drop-half");
    tick(&mut app, drop + 149);
    expect_wake(&app, Some(drop + 150));
    assert_eq!(order(&app), vec![a, b, c]);

    assert!(tick(&mut app, drop + 150));
    assert_eq!(order(&app), vec![b, c, a]);
    near(tab_x(&app, a), first.origin.x + shift_to_last);
    near(tab_x(&app, b), second.origin.x - span);
    near(tab_x(&app, c), third.origin.x - span);
    motion_frame(&mut app, "finished");
    expect_wake(&app, None);
    assert!(!tick(&mut app, drop + 1_000));
    motion_frame(&mut app, "idle");
    assert_eq!(button(&app, B::Home), home);
    assert_eq!(button(&app, B::NewFile), new);
    assert_eq!(app.host.document_epoch(), epoch);
    assert_eq!(app.host.editor_state().doc, doc);
    assert_eq!(app.host.editor_state().viewport, viewport);
    assert_eq!(
        app.host.editor_state().chat.input.text(),
        "Keep this draft in A"
    );
    for entry in std::fs::read_dir(scratch.path()).unwrap() {
        assert_eq!(std::fs::read(entry.unwrap().path()).unwrap(), MOTION_FILE);
    }
}

#[test]
fn document_tab_motion_uses_unclipped_widths_and_compensates_for_live_scroll() {
    let (mut app, _scratch, [a, b, c]) = motion_fixture();
    let [first, second] = [a, b].map(|id| tab_bounds(&app, id));
    let span = second.origin.x - first.origin.x;
    let gap = span - first.size.x;
    // Pick the same aperture on platforms with different traffic-light and
    // command widths: B is clipped at rest, but A's final slot is visible.
    app.viewport_width = (700..=950)
        .find(|&width| {
            let top = top_bar_rect(width as f32);
            let bar = TopBar::for_editor(app.host.editor_state());
            bar.button_rect(top, B::ActivateDocumentTab(a))
                .zip(bar.button_rect(top, B::NewFile))
                .is_some_and(|(a, new)| (190.0..210.0).contains(&(new.origin.x - gap - a.origin.x)))
        })
        .unwrap() as f32;
    app.reveal_document_tab(a);
    tick(&mut app, START_MS);
    press(&mut app, a);
    let start = app.cursor_x;
    let left = tab_x(&app, a);
    let new = bounds(&app, B::NewFile);
    let right = new.origin.x - gap;
    let home = button(&app, B::Home);

    assert!(app.scroll_document_tab_strip(-40.0, 0.0));
    near(tab_x(&app, a), left);
    assert!(bounds(&app, B::ActivateDocumentTab(a)).size.x < first.size.x - 24.0);
    let clipped_b = bounds(&app, B::ActivateDocumentTab(b));
    assert!(clipped_b.size.x < second.size.x - 24.0);
    assert!(!app.document_tab_drag_started()); // wheel movement isn't primary slop
    let crossing = span + second.size.x * 0.5 - first.size.x + 8.0;
    assert!(move_tab(&mut app, start + crossing - 40.0));
    near(tab_x(&app, a), left + crossing - 40.0);
    near(tab_x(&app, b), left + span - 40.0);
    assert!(tick(&mut app, START_MS + 75));
    near(
        tab_x(&app, b),
        (left + span - 40.0 - span * HALF_EASED).max(left),
    );
    assert!(release(&mut app));
    assert!(tick(&mut app, START_MS + 225));
    assert_eq!(order(&app), vec![b, a, c]);
    let placed = bounds(&app, B::ActivateDocumentTab(a));
    near(placed.origin.x, left + second.size.x + gap - 40.0);
    assert!(placed.origin.x + placed.size.x <= right + 0.001);
    assert_eq!(
        app.host.editor_state().editor_ui.document_tab_scroll_x,
        40.0
    );
    assert_eq!(button(&app, B::Home), home);
    assert_eq!(bounds(&app, B::NewFile), new);
    expect_wake(&app, None);
}

#[test]
fn document_tab_motion_retargets_from_the_displayed_position_and_settles_same_slot() {
    let (mut app, _scratch, [a, b, c]) = motion_fixture();
    tick(&mut app, START_MS);
    press(&mut app, a);
    let (start, first, second) = (app.cursor_x, tab_x(&app, a), tab_x(&app, b));
    let cross = button(&app, B::ActivateDocumentTab(b)).x;
    assert!(move_tab(&mut app, cross));
    assert!(tick(&mut app, START_MS + 75));
    assert!(move_tab(&mut app, cross + 2.0));
    let midway = tab_x(&app, b);
    near(midway, second - (second - first) * HALF_EASED);
    assert!(move_tab(&mut app, start + 9.0)); // return to original slot mid-transition
    near(tab_x(&app, b), midway);
    assert!(release(&mut app));
    near(tab_x(&app, a), first + 9.0);

    assert!(tick(&mut app, START_MS + 150));
    near(tab_x(&app, a), first + 9.0 * (1.0 - HALF_EASED));
    near(tab_x(&app, b), midway + (second - midway) * HALF_EASED);
    assert!(tick(&mut app, START_MS + 225));
    near(tab_x(&app, a), first);
    near(tab_x(&app, b), second);
    assert_eq!(order(&app), vec![a, b, c]);
    expect_wake(&app, None);
}

#[test]
fn document_tab_motion_interruptions_do_not_accept_a_gesture() {
    let (mut app, _scratch, [a, b, c]) = motion_fixture();
    for (i, interruption) in ["escape", "pointer loss", "resize", "other tab"]
        .into_iter()
        .enumerate()
    {
        let now = START_MS + 1_000 * i as u64;
        tick(&mut app, now);
        press(&mut app, a);
        let other = button(&app, B::ActivateDocumentTab(b)).x;
        assert!(move_tab(&mut app, other));
        expect_wake(&app, Some(now + 16));
        match interruption {
            "escape" => assert!(app.cancel_document_tab_drag()),
            "pointer loss" => assert!(app.cancel_document_strip_pointer()),
            "resize" => {
                // The resize handler calls this before changing the aperture.
                app.interrupt_document_tab_strip();
                app.viewport_width -= 32.0;
            }
            _ => action(&mut app, FileAction::ActivateDocumentTab(c)),
        }
        assert!(!release(&mut app));
        assert!(!tick(&mut app, now + 500));
        assert_eq!(order(&app), vec![a, b, c]);
        expect_wake(&app, None);
    }
    // Even if an aperture change reaches release before any scheduled frame,
    // the original slot geometry no longer validates.
    press(&mut app, a);
    let other = button(&app, B::ActivateDocumentTab(b)).x;
    assert!(move_tab(&mut app, other));
    app.viewport_width = 720.0;
    assert!(release(&mut app)); // clears the presentation, does not reorder
    assert_eq!(order(&app), vec![a, b, c]);
    expect_wake(&app, None);
}

#[test]
fn document_tab_motion_next_click_uses_painted_hit_and_new_keeps_accepted_order() {
    let (mut app, _scratch, [a, b, c]) = motion_fixture();
    tick(&mut app, START_MS);
    press(&mut app, a);
    let former_b_x = tab_x(&app, b);
    let target = button(&app, B::ActivateDocumentTab(c)).x;
    assert!(move_tab(&mut app, target));
    assert!(release(&mut app));
    assert!(tick(&mut app, START_MS + 75));
    assert!(tab_x(&app, b) < former_b_x - 60.0);
    press(&mut app, b);
    assert_eq!(active(&app), b);
    assert_eq!(order(&app), vec![a, b, c]);
    assert_eq!(app.drag_document_tab(target + 30.0), None);
    assert!(!release(&mut app)); // the next click neither arms nor accepts a second drag
    assert!(tick(&mut app, START_MS + 150));
    assert_eq!(order(&app), vec![b, c, a]);
    assert_eq!(active(&app), b);

    press(&mut app, a);
    let target = button(&app, B::ActivateDocumentTab(b)).x;
    assert!(move_tab(&mut app, target));
    assert!(release(&mut app));
    assert_eq!(order(&app), vec![b, c, a]);
    let home = button(&app, B::Home);
    assert!(app
        .host
        .apply_press(home.x, home.y, app.viewport_width, app.viewport_height));
    assert!(app
        .host
        .editor_state()
        .editor_ui
        .home
        .dashboard
        .interactive());
    assert!(!release(&mut app));
    press(&mut app, a); // the real tab returns from Home without rearming
    assert!(!app
        .host
        .editor_state()
        .editor_ui
        .home
        .dashboard
        .interactive());
    assert!(!release(&mut app));
    let new = button(&app, B::NewFile);
    (app.cursor_x, app.cursor_y) = (new.x, new.y);
    assert!(app
        .host
        .apply_press(new.x, new.y, app.viewport_width, app.viewport_height));
    app.arm_pressed_document_tab();
    assert!(app.drain_editor_file_action());
    let draft = active(&app);
    assert_eq!(order(&app), vec![a, b, c, draft]);
    assert!(!app.host.home_visible());
    assert!(!release(&mut app));
    expect_wake(&app, None);
}

#[test]
fn document_tab_motion_reduced_motion_preserves_drag_and_removes_the_clock() {
    let (mut app, _scratch, [a, b, c]) = motion_fixture();
    tick(&mut app, START_MS);
    app.host.editor_state_mut().editor_ui.reduced_motion = true;
    press(&mut app, a);
    let first = tab_x(&app, a);
    let target = button(&app, B::ActivateDocumentTab(b)).x;
    assert!(move_tab(&mut app, target));
    near(tab_x(&app, b), first);
    expect_wake(&app, None);
    assert!(release(&mut app));
    assert_eq!(order(&app), vec![b, a, c]);
    assert!(app
        .host
        .editor_state()
        .editor_ui
        .document_tab_presentation
        .is_none());
    expect_wake(&app, None);

    app.host.editor_state_mut().editor_ui.reduced_motion = false;
    press(&mut app, a);
    let left = button(&app, B::ActivateDocumentTab(b)).x;
    assert!(move_tab(&mut app, left));
    assert!(release(&mut app));
    assert_eq!(order(&app), vec![b, a, c]);
    app.host.editor_state_mut().editor_ui.reduced_motion = true;
    assert!(tick(&mut app, START_MS + 40));
    assert_eq!(order(&app), vec![a, b, c]);
    expect_wake(&app, None);
}
