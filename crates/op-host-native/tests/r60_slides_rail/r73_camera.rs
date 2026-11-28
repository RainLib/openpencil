//! Run the production frame sampler and real native input above raster Skia.
use super::*;
use op_editor_core::Viewport;

const PORTRAIT: &str = include_str!("../../../../docs/testing/r69-slides-framing/portrait.op");

fn esc(host: &mut WidgetHostNative) -> bool {
    host.apply_slides_key("Escape", false) || host.apply_escape()
}

fn pose(host: &WidgetHostNative) -> Viewport {
    host.editor_state().viewport
}

fn pending(host: &WidgetHostNative) -> bool {
    host.editor_state().editor_ui.slide_camera.is_some()
}

fn frame(host: &mut WidgetHostNative, (w, h): (f32, f32), now: u64, tag: &str) -> Surface {
    host.set_now_ms(now);
    let mut surface = surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
    let mut backend = NativeBackend::with_dpi(2.0);
    surface.canvas().scale((2.0, 2.0));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        w,
        h,
    );
    if let Some(path) = std::env::var_os("OPENPENCIL_R73_NATIVE_OUT").filter(|_| !tag.is_empty()) {
        let dir = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&dir).unwrap();
        let png = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{w}-{tag}.png")), png.as_bytes()).unwrap();
    }
    surface
}

fn center_is(v: Viewport, doc: Point2D, screen: Point2D, zoom: f32) {
    let observed = Point2D::new(v.pan_x, v.pan_y) + doc * v.zoom;
    assert!(
        (observed - screen).length() < 0.02 && (v.zoom - zoom).abs() < 0.0002,
        "{v:?} {observed:?}"
    );
}

#[test]
fn row_motion_has_an_actual_frame_boundary_and_retargets_only_owned_escapes() {
    for (view, source, cy, ch) in [
        (VIEWS[0], EAST, 1125.0_f32, 260.0_f32),
        (VIEWS[1], EAST, 1125.0, 260.0),
        ((1044.0, 765.0), PORTRAIT, 1695.0, 1400.0),
    ] {
        let (w, h) = view;
        let work = Point2D::new((438.0 + w) * 0.5, h * 0.5);
        let c_world = Point2D::new(320.0, cy);
        let c_full = ((w - 518.0) / 500.0).min((h - 196.0) / ch);
        let mut host = host_from_sample(source);
        frame(&mut host, view, 10_000, "");
        let deck = tree(&mut host, view);
        let a = center(named(&deck, "R48 A").1);
        let b = center(named(&deck, "R48 B").1);
        let c = center(named(&deck, "R48 C").1);
        pointer(&mut host, view, c); // Reduced setup keeps a known R69 fit.
        let doc = host.editor_state().doc.clone();
        let fit = pose(&host);
        host.editor_state_mut().editor_ui.reduced_motion = false;

        for target in [a, b] {
            pointer(&mut host, view, c);
            pointer(&mut host, view, target);
            assert!(pending(&host));
            assert!(host.next_animation_deadline_ms().is_some());
            let now = host.now_ms();
            frame(&mut host, view, now + 16, "");
            assert_eq!(
                pose(&host),
                fit,
                "first painted switch still owns the old composition"
            );
            assert!(esc(&mut host));
            assert!(!pending(&host));
            assert!(host.editor_state().selection.is_empty());
            assert_eq!(pose(&host), fit);
        }

        pointer(&mut host, view, c);
        let cursor = work.x.min(w - 245.0);
        assert!(host.apply_pan_gesture(cursor, h * 0.5, -31.0, 12.0, w, h));
        let start = pose(&host);
        pointer(&mut host, view, c);
        let now = host.now_ms() + 16;
        frame(&mut host, view, now, "");
        assert_eq!(pose(&host), start);
        frame(&mut host, view, now + 82, "running");
        let middle = pose(&host);
        assert_ne!(middle, start);
        assert_ne!(middle, fit);
        assert!(esc(&mut host));
        assert_eq!(
            pose(&host),
            middle,
            "Escape cannot jump ahead of the painted pose"
        );
        assert!(host.editor_state().selection.is_empty());
        let mut terminal = frame(&mut host, view, now + 225, "unreserved");
        center_is(pose(&host), c_world, work, c_full);
        assert_eq!(pixel(&mut terminal, work.x, work.y), [112, 169, 248]);
        assert!(!pending(&host));

        // Pass the real deadline without painting it first. The next Esc
        // is ordinary clear-selection and still settles the last frame.
        pointer(&mut host, view, c);
        let now = host.now_ms() + 16;
        frame(&mut host, view, now, "");
        frame(&mut host, view, now + 140, "");
        host.set_now_ms(now + 270);
        assert!(esc(&mut host));
        assert_eq!(pose(&host), fit);
        assert!(!pending(&host));
        assert_eq!(doc, host.editor_state().doc);
        assert!(host.editor_state().history.past.is_empty());
        eprintln!("R73 Skia {view:?}: first unchanged, midpoint {middle:?}, unreserved {c_full:.5}, retired fit {fit:?}");
    }
}

#[test]
fn manual_input_reduce_and_play_displace_the_existing_row_camera() {
    let view = VIEWS[0];
    let (w, h) = view;
    let mut host = new_host(false);
    frame(&mut host, view, 10_000, "");
    let deck = tree(&mut host, view);
    let c = center(named(&deck, "R48 C").1);
    pointer(&mut host, view, c);
    let fit = pose(&host);
    host.editor_state_mut().editor_ui.reduced_motion = false;
    for zoom in [false, true] {
        assert!(host.apply_pan_gesture(800.0, 500.0, -51.0, 24.0, w, h));
        pointer(&mut host, view, c);
        let now = host.now_ms() + 16;
        frame(&mut host, view, now, "");
        frame(&mut host, view, now + 72, "");
        assert!(pending(&host));
        assert!(if zoom {
            host.apply_pinch_gesture(800.0, 500.0, 120.0, w, h)
        } else {
            host.apply_pan_gesture(800.0, 500.0, 41.0, -17.0, w, h)
        });
        let manual = pose(&host);
        assert!(!pending(&host));
        frame(&mut host, view, now + 560, "");
        assert_eq!(pose(&host), manual);
    }

    pointer(&mut host, view, c);
    let now = host.now_ms() + 16;
    frame(&mut host, view, now, "");
    frame(&mut host, view, now + 72, "");
    host.editor_state_mut().editor_ui.reduced_motion = true;
    frame(&mut host, view, now + 90, "reduce-settle");
    assert_eq!(pose(&host), fit);
    assert!(!pending(&host));

    host.editor_state_mut().editor_ui.reduced_motion = false;
    assert!(host.apply_pan_gesture(800.0, 500.0, -51.0, 24.0, w, h));
    pointer(&mut host, view, c);
    let now = host.now_ms() + 16;
    frame(&mut host, view, now, "");
    frame(&mut host, view, now + 72, "");
    let handoff = pose(&host);
    let deck = tree(&mut host, view);
    pointer(&mut host, view, center(named(&deck, "Present").1));
    assert!(!pending(&host));
    assert_eq!(
        host.editor_state()
            .preview_slideshow()
            .unwrap()
            .current_board(),
        Some("r48-c")
    );
    frame(&mut host, view, now + 700, "");
    assert!(host.apply_escape());
    frame(&mut host, view, now + 1600, "");
    assert!(!pending(&host));
    assert_eq!(
        pose(&host),
        handoff,
        "Play and Escape retain the submitted editor camera"
    );
}
