use super::{RunKey, TextRuns, MAX_KEY_BYTES};
use crate::NativeBackend;

#[cfg(target_os = "macos")]
#[test]
fn mixed_fallback_advances_and_tracked_ink_match_direct_skia() {
    use op_editor_ui::{tracked_text::TrackedText, Color, Point2D, TextLayout};
    let _guard = crate::font_registry_test_support::lock();
    let mut backend = NativeBackend::with_dpi(1.0);
    let family = "Missing Test Face, Helvetica, PingFang SC, sans-serif";
    for scale in [1.0, 1.5, 2.0] {
        let mut batch = skia_safe::surfaces::raster_n32_premul((640, 230)).unwrap();
        let mut direct = skia_safe::surfaces::raster_n32_premul((640, 230)).unwrap();
        for canvas in [batch.canvas(), direct.canvas()] {
            canvas.clear(skia_safe::Color::WHITE);
            canvas.scale((scale, scale));
        }
        for (row, (size, weight, italic, tracking, justify)) in [
            (14.0, 400, false, -0.45, 0.0),
            (19.5, 700, true, 1.1, 0.0),
            (16.0, 500, true, 0.0, 3.25),
        ]
        .into_iter()
        .enumerate()
        {
            let ink = Color::rgba_u8(45, 110, 222, 0.72);
            let origin = Point2D::new(3.25, 24.5 + row as f32 * 36.0);
            let text = TrackedText {
                text: "文A字V mixed画板 A",
                family,
                size,
                weight,
                italic,
                ink,
                origin,
                tracking,
                justify,
            };
            let (mut cursor, mut end) = (origin.x, origin.x);
            for ch in text.text.chars() {
                let mut bytes = [0; 4];
                let s = ch.encode_utf8(&mut bytes);
                let layout = TextLayout::single_run(s, family, size, ink.to_jian(), Point2D::ZERO)
                    .with_font_weight(weight)
                    .with_italic(italic);
                backend.draw_text(direct.canvas(), &layout, Point2D::new(cursor, origin.y));
                end = cursor
                    + backend
                        .font_resolver
                        .measure_text(s, size, Some(family), weight, italic);
                cursor = end + tracking;
                if ch == ' ' {
                    cursor += justify;
                }
            }
            assert_eq!(
                backend.paint_tracked_text(batch.canvas(), &text),
                Some((cursor, end))
            );
        }
        let a = direct.image_snapshot();
        let b = batch.image_snapshot();
        let a = a.peek_pixels().unwrap();
        assert!(a.bytes().unwrap().iter().any(|b| *b != 255));
        assert!(
            a.bytes() == b.peek_pixels().unwrap().bytes(),
            "scale {scale}"
        );
    }
}

#[test]
fn oversized_runs_remain_transient() {
    let backend = NativeBackend::with_dpi(1.0);
    let text = "A".repeat(MAX_KEY_BYTES + 1);
    let mut cache = TextRuns::default();
    jian_skia::with_font_lock(|| {
        let key = RunKey::new(&text, "Arial", 16.0, 400, false);
        cache.with_run(key, &backend.font_resolver, |run| assert!(run.width > 0.0));
    });
    assert!(cache.slots.is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn replacing_document_faces_invalidates_cached_fallback() {
    use op_editor_core::browser_fonts::{BrowserFonts, ALIAS_PREFIX};
    let id = "8cc3643535edf039aa5d95440a8542735e9197e4f4b8d9303e980fefbf5ab616";
    let family = format!("{ALIAS_PREFIX}{id}, Helvetica");
    let mut backend = NativeBackend::with_dpi(1.0);
    let measure = |b: &mut NativeBackend| b.measure_text_family("Wim", 37.0, &family);
    let unmounted = measure(&mut backend);
    let mut fonts = BrowserFonts::default();
    assert!(fonts.insert_validated(
        id.to_owned(),
        include_bytes!("../../../../op-host-desktop/assets/fonts/DMSerifDisplay-Regular.ttf")
            .to_vec(),
        None,
    ));
    let initial = backend.replace_browser_fonts(&fonts);
    assert_eq!(
        backend
            .typeface_for_family_char('W', &family, 400)
            .unwrap()
            .family_name(),
        "DM Serif Display"
    );
    let mounted = measure(&mut backend);
    assert_ne!(mounted, unmounted);
    assert_eq!(measure(&mut backend), mounted);
    backend.replace_browser_fonts(&initial);
    assert_eq!(measure(&mut backend), unmounted);
}
