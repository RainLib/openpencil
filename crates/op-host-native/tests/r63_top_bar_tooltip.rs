//! Real native Skia and WidgetHost input/deadline/semantic regression.
//! A raster surface is not an operating-system window.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::{scene_template_catalog::TemplateScene, EditorState, ThemeMode, TopBarButton};
use op_editor_ui::widgets::{top_bar_tooltip::TOOLTIP_DWELL_MS, TopBar, TOP_BAR_HEIGHT};
use op_editor_ui::workspace_accessibility::TOP_BAR_PLAY_ID;
use op_editor_ui::Rect;
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo, Surface};

const DECK: &str = include_str!("../../../docs/testing/r48-deck-fallback/east.op");

fn paint(host: &mut WidgetHostNative, (w, h): (f32, f32), tag: &str) -> Surface {
    let mut surface = surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
    let mut backend = NativeBackend::with_dpi(2.0);
    surface.canvas().scale((2.0, 2.0));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        w,
        h,
    );
    if let Some(out) = std::env::var_os("OPENPENCIL_R63_NATIVE_OUT").filter(|_| !tag.is_empty()) {
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let png = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(out.join(format!("{tag}-{w}.png")), png.as_bytes()).unwrap();
    }
    surface
}

fn pixel(surface: &mut Surface, x: f32, y: f32) -> [u8; 3] {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut bytes = [0; 4];
    assert!(surface.read_pixels(&info, &mut bytes, 4, ((x * 2.0) as i32, (y * 2.0) as i32)));
    bytes[..3].try_into().unwrap()
}

#[test]
fn a_play_tip_uses_skia_pixels_and_only_the_host_deadline_chain() {
    for view @ (w, h) in [(1298.0, 1029.0), (820.0, 900.0)] {
        for (theme, name, fill) in [
            (ThemeMode::Dark, "dark", [250, 250, 250]),
            (ThemeMode::Light, "light", [24, 24, 27]),
        ] {
            for reduced in [false, true] {
                let tag = format!("{name}-{}", if reduced { "reduced" } else { "normal" });
                let mut state =
                    EditorState::from_document(jian_ops_schema::load_str(DECK).unwrap().value);
                state.editor_ui.home.hide();
                state.editor_ui.scenario = Some(TemplateScene::Slides);
                let mut host = WidgetHostNative::new();
                host.install_imported_state(state);
                let ui = &mut host.editor_state_mut().editor_ui;
                ui.locale = op_i18n::Locale::EnUs;
                ui.theme_mode = theme;
                ui.reduced_motion = reduced;
                let doc = host.editor_state().doc.clone();

                host.set_now_ms(1_000);
                let anchor = TopBar::for_editor_ui(&host.editor_state().editor_ui)
                    .button_rect(
                        Rect::xywh(0.0, 0.0, w, TOP_BAR_HEIGHT),
                        TopBarButton::TogglePreview,
                    )
                    .unwrap();
                let point = anchor.origin + anchor.size * 0.5;
                // Sample the caret for the envelope. The fixture's own
                // dark sheet may equal the light editor's bubble fill.
                let before = pixel(&mut paint(&mut host, view, ""), point.x, 43.0);
                assert_ne!(before, fill);
                assert!(host.apply_cursor_move(point.x, point.y));
                assert_eq!(
                    host.next_animation_deadline_ms(),
                    Some(1_000 + TOOLTIP_DWELL_MS)
                );
                host.set_now_ms(1_000 + TOOLTIP_DWELL_MS - 1);
                assert_eq!(
                    pixel(&mut paint(&mut host, view, ""), point.x, 43.0),
                    before
                );
                host.set_now_ms(1_000 + TOOLTIP_DWELL_MS + 60);
                let mid = pixel(
                    &mut paint(&mut host, view, &format!("{tag}-onset")),
                    point.x,
                    43.0,
                );
                assert_ne!(mid, before);
                assert_eq!(mid == fill, reduced);
                assert_eq!(host.next_animation_deadline_ms().is_none(), reduced);

                host.set_now_ms(1_800);
                let mut settled = paint(&mut host, view, &format!("{tag}-settled"));
                assert_eq!(pixel(&mut settled, w - 12.0, 57.0), fill);
                assert_eq!(
                    pixel(&mut settled, point.x, 43.0),
                    fill,
                    "caret meets the button"
                );
                assert_eq!(host.next_animation_deadline_ms(), None);
                assert!(host.apply_cursor_move(w * 0.57, 280.0));
                host.set_now_ms(1_860);
                let mut leaving = paint(&mut host, view, "");
                assert_eq!(pixel(&mut leaving, point.x, 43.0) == before, reduced);
                // The independently sampled hover wash started on the
                // preceding paint, not at this fixture's pointer time.
                host.set_now_ms(2_040);
                assert_eq!(
                    pixel(&mut paint(&mut host, view, ""), point.x, 43.0),
                    before
                );
                assert_eq!(host.next_animation_deadline_ms(), None);

                assert!(host.apply_a11y_action(TOP_BAR_PLAY_ID, true));
                let tree = host.accessibility_tree_update(w, h);
                assert_eq!(tree.focus.0, TOP_BAR_PLAY_ID);
                let node = &tree
                    .nodes
                    .iter()
                    .find(|(id, _)| id.0 == TOP_BAR_PLAY_ID)
                    .unwrap()
                    .1;
                assert_eq!(node.label(), Some("Start presentation"));
                assert!(node.keyboard_shortcut().is_some());
                paint(&mut host, view, &format!("{tag}-focus"));
                assert!(host.apply_a11y_action(TOP_BAR_PLAY_ID, false));
                assert!(host.preview_active());
                host.set_now_ms(2_600);
                paint(&mut host, view, "");
                assert!(host.apply_escape());
                host.set_now_ms(3_205);
                paint(&mut host, view, "");
                assert!(!host.preview_active());
                assert_eq!(host.editor_state().doc, doc);
            }
        }
    }
}
