use super::*;
use crate::backend::NativeBackend;

const W: i32 = 480;
const H: i32 = 520;
const CLIP: Rect = Rect {
    origin: Point2D::new(12.0, 14.0),
    size: Point2D::new(210.0, 220.0),
};
const BEZEL: Color = Color::rgb_u8(230, 234, 240);

const PAGE: &str = r##"{
  "version":"1.1","formatVersion":"1.1","id":"preview-cache",
  "children":[{"type":"frame","id":"page","width":210,"height":2600,"clipContent":true,
    "fill":[{"type":"solid","color":"#E6EAF0"}],"children":[
    {"type":"rectangle","id":"cyan","x":0,"y":320,"width":210,"height":350,
     "fill":[{"type":"solid","color":"#3DA4C6"}]},
    {"type":"rectangle","id":"dark","x":0,"y":670,"width":210,"height":150,
     "fill":[{"type":"solid","color":"#133B50"}]},
    {"type":"rectangle","id":"blur","x":33,"y":520,"width":144,"height":163,
     "effects":[{"type":"blur","radius":52}],
     "fill":[{"type":"solid","color":"#F356A3"}]},
    {"type":"rectangle","id":"glass","x":18,"y":658,"width":174,"height":75,
     "effects":[{"type":"background_blur","radius":26}],
     "fill":[{"type":"solid","color":"#FFFFFF30"}]},
    {"type":"rectangle","id":"card","x":44,"y":975,"width":117,"height":90,"cornerRadius":12,
     "effects":[{"type":"shadow","shadowType":"outer","blur":42,"spread":0,"offsetX":0,"offsetY":18,"color":"#00000099"}],
     "fill":[{"type":"solid","color":"#FAE37E"}]},
    {"type":"rectangle","id":"tail","x":20,"y":1650,"width":120,"height":145,
     "fill":[{"type":"solid","color":"#78107C"}]}
  ]}]
}"##;

fn session(src: &str) -> PreviewSession {
    let doc = jian_ops_schema::load_str(src).unwrap().value;
    PreviewSession::enter(
        &doc,
        (W as f32 / 2.0, H as f32 / 2.0),
        &Default::default(),
        0,
        true,
        false,
        Rc::new(jian_skia::SkiaMeasure::new()),
        0,
    )
    .unwrap()
}

fn raster(
    backend: &mut NativeBackend,
    session: &PreviewSession,
    cache: Option<&mut PreviewFrameRaster>,
    scroll: f32,
) -> Vec<u8> {
    let mut surface = skia_safe::surfaces::raster_n32_premul((W, H)).unwrap();
    surface.canvas().clear(skia_safe::Color::BLACK);
    surface.canvas().scale((2.0, 2.0));
    let mut frame = NativeFrameBackend::new(backend, surface.canvas());
    frame.fill_rect(CLIP, BEZEL);
    if let Some(cache) = cache {
        assert!(cache.paint(
            &mut frame,
            session,
            FrameRasterInput {
                root_id: "page",
                clip: CLIP,
                origin: CLIP.origin,
                fit: 1.0,
                bezel: BEZEL,
                scroll,
                scroll_extent: 2600.0 - CLIP.size.y,
                bottom: None,
                top: None,
            },
        ));
    } else {
        session.paint_framed(
            &mut frame,
            "page",
            CLIP,
            CLIP.origin - Point2D::new(0.0, scroll),
            1.0,
            None,
            None,
            0,
        );
    }
    let info = skia_safe::ImageInfo::new_n32_premul((W, H), None);
    let mut pixels = vec![0; (W * H * 4) as usize];
    assert!(surface.read_pixels(&info, &mut pixels, (W * 4) as usize, (0, 0)));
    pixels
}

#[test]
fn scrolling_bands_preserve_shadows_blurs_and_reuse_pixels() {
    let mut session = session(PAGE);
    let mut cache = PreviewFrameRaster::default();
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut first_band = None;
    let font_generation = jian_skia::font_generation();
    for offset in [
        0.0, 35.0, 130.0, 430.0, 480.0, 550.0, 590.0, 665.0, 840.0, 960.0, 1370.0, 1540.0, 880.0,
        550.0, 0.0,
    ] {
        // Host-owned scroll mirrors into $scroll without changing the base
        // scene. It must not disable the cache or translate the tree again.
        session.set_page_scroll(offset, 2380.0, -35.0);
        let cached = raster(&mut backend, &session, Some(&mut cache), offset);
        let direct = raster(&mut backend, &session, None, offset);
        let mismatched = cached
            .chunks_exact(4)
            .zip(direct.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 3))
            .count();
        assert!(
            mismatched < 200,
            "scroll {offset}: {mismatched} visibly different pixels"
        );
        let bands = &cache
            .state
            .as_ref()
            .unwrap()
            .content
            .as_ref()
            .unwrap()
            .bands;
        if offset == 0.0 && first_band.is_none() {
            first_band = Some(bands[0].image.unique_id());
        } else if offset < 140.0 && offset != 0.0 && jian_skia::font_generation() == font_generation
        {
            assert_eq!(first_band, Some(bands[0].image.unique_id()));
        }
        assert!(
            bands
                .iter()
                .map(|b| i64::from(b.image.width()) * i64::from(b.image.height()))
                .sum::<i64>()
                <= MAX_RETAINED_PIXELS
        );
    }
}

#[test]
fn resetting_the_session_cannot_reuse_old_scene_pixels() {
    let mut cache = PreviewFrameRaster::default();
    let mut backend = NativeBackend::with_dpi(2.0);
    let old = session(PAGE);
    let before = raster(&mut backend, &old, Some(&mut cache), 450.0);
    let new = session(&PAGE.replace("#3DA4C6", "#D70000"));
    let after = raster(&mut backend, &new, Some(&mut cache), 450.0);
    assert!(
        before != after,
        "the replacement scene must paint its own pixels"
    );
    assert!(after == raster(&mut backend, &new, None, 450.0));
}

#[test]
fn installing_a_decoded_image_invalidates_the_visible_band() {
    let source = PAGE.replace(
        r#"{"type":"rectangle","id":"tail""#,
        r#"{"type":"image","src":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=","id":"tail""#,
    );
    let session = session(&source);
    let node = session
        .static_framed_scene()
        .unwrap()
        .page
        .find("tail")
        .unwrap();
    assert!(node.image_src.is_some());
    let mut cache = PreviewFrameRaster::default();
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut decoded = skia_safe::surfaces::raster_n32_premul((4, 4)).unwrap();
    let before = raster(&mut backend, &session, Some(&mut cache), 1610.0);
    decoded.canvas().clear(skia_safe::Color::BLUE);
    backend.install_raster_image(node.image_src_id, decoded.image_snapshot(), u32::MAX);
    let after = raster(&mut backend, &session, Some(&mut cache), 1610.0);
    assert!(
        before != after,
        "the decoded image must replace the old band"
    );
    assert!(after == raster(&mut backend, &session, None, 1610.0));
}
