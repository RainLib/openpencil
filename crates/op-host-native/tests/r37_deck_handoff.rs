//! Real WidgetHost + 2x Skia census, with explicit host timestamps. No OS
//! window, compositor-present timing or physical keyboard is simulated.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::scene_template_catalog::TemplateScene;
use op_editor_core::{EditorState, NodeId, ThemeMode, Viewport};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use op_preview_core::presentation_host::PresentationHost;
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo, Surface};

const DECK: &str = include_str!("../../../docs/testing/r27-presentation/two-slides.op");
const WIDE: (f32, f32) = (1298.0, 1029.0);
const NARROW: (f32, f32) = (820.0, 900.0);

fn host() -> WidgetHostNative {
    let doc = jian_ops_schema::load_str(DECK).unwrap().value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.theme_mode = ThemeMode::Dark;
    state.editor_ui.scenario = Some(TemplateScene::Slides);
    state.viewport = Viewport {
        pan_x: 390.0,
        pan_y: 72.0,
        zoom: 1.0,
    };
    state.set_single_selection(NodeId::new("r27-card-a"));
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    host.set_now_ms(1_000);
    host
}

fn paint(h: &mut WidgetHostNative, view: (f32, f32), tag: &str) -> Surface {
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut surface =
        surfaces::raster_n32_premul(((2.0 * view.0) as i32, (2.0 * view.1) as i32)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    h.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        view.0,
        view.1,
    );
    if let Some(out) = std::env::var_os("OPENPENCIL_R37_NATIVE_OUT").filter(|_| !tag.is_empty()) {
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let image = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(out.join(format!("{tag}.png")), image.as_bytes()).unwrap();
    }
    surface
}

fn rgb(surface: &mut Surface, x: f32, y: f32) -> [u8; 3] {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut pixel = [0; 4];
    assert!(surface.read_pixels(&info, &mut pixel, 4, ((2.0 * x) as i32, (2.0 * y) as i32)));
    [pixel[0], pixel[1], pixel[2]]
}

#[test]
fn deck_entry_fades_only_context_and_return_reprojects_the_editable_canvas() {
    let mut h = host();
    let editor = h.editor_state().viewport;
    let original_doc = h.editor_state().doc.clone();
    let mut before = paint(&mut h, WIDE, "editor-before");
    assert_eq!(rgb(&mut before, 550.0, 210.0), [204; 3]);
    assert_ne!(rgb(&mut before, 550.0, 503.0), [255; 3]);
    assert!(h.enter_preview(WIDE));
    let pose0 = h.slideshow_camera(WIDE.0, WIDE.1).unwrap().0;
    assert_eq!(pose0, editor);
    assert_eq!(h.next_animation_deadline_ms(), Some(1_016));
    paint(&mut h, WIDE, "entry-source");
    h.set_now_ms(1_055);
    let mut moving = paint(&mut h, WIDE, "entry-context");
    let (cam, board) = h.slideshow_camera(WIDE.0, WIDE.1).unwrap();
    assert!(cam.zoom > 1.3 && cam.zoom < 1.6);
    assert!(board.origin.x > 160.0 && board.origin.x < 290.0);
    assert_eq!(
        rgb(
            &mut moving,
            cam.pan_x + 168.0 * cam.zoom,
            cam.pan_y + 140.0 * cam.zoom
        ),
        [204; 3]
    );
    let inactive = rgb(
        &mut moving,
        cam.pan_x + 320.0 * cam.zoom,
        cam.pan_y + 493.0 * cam.zoom,
    );
    assert!(
        inactive[0] > 24 && inactive[0] < 130,
        "context alpha: {inactive:?}"
    );
    let backdrop = rgb(&mut moving, 21.0, 120.0);
    assert!(backdrop
        .iter()
        .zip([24u8, 24, 27])
        .all(|(c, stage)| c.abs_diff(stage) <= 1));

    // The resize starts from the displayed pose, then resolves against
    // the new viewport's Fit before the original deadline.
    paint(&mut h, NARROW, "entry-resize");
    assert_eq!(h.slideshow_camera(NARROW.0, NARROW.1).unwrap().0, cam);
    h.set_now_ms(1_470);
    assert_eq!(h.next_animation_deadline_ms(), Some(1_471));
    let mut terminal = paint(&mut h, NARROW, "entry-narrow-terminal");
    let (_, target) = h.slideshow_camera(NARROW.0, NARROW.1).unwrap();
    assert_eq!(target.size.x, 740.0);
    assert_eq!(rgb(&mut terminal, 41.0, 450.0), [255; 3]);
    assert_eq!(rgb(&mut terminal, 39.0, 450.0), [24, 24, 27]);
    assert_eq!(h.next_animation_deadline_ms(), None);

    assert!(h.apply_escape());
    assert!(!h.preview_active());
    assert_eq!(h.editor_state().viewport, editor);
    let mut returned = paint(&mut h, WIDE, "return-editor-ui");
    assert_ne!(rgb(&mut returned, 21.0, 120.0), [24, 24, 27]);
    assert_eq!(rgb(&mut returned, 550.0, 503.0), [255; 3]);
    // Keys are no longer handled by Deck while the editor is still moving.
    assert!(h.apply_nudge(1.0, 0.0));
    assert_ne!(h.editor_state().doc, original_doc);
    paint(&mut h, WIDE, "early-key-edit");
    assert!(h.editor_state().editor_ui.preview.deck_handoff.is_none());
    assert!(h.apply_undo());
    assert_eq!(h.editor_state().doc, original_doc);
    assert_eq!(h.editor_state().selection.anchor, NodeId::new("r27-card-a"));

    // Interrupt a second entry and finish the return through the real paint
    // chain. No hidden runtime, stage frame, or history remains.
    h.set_now_ms(1_800);
    assert!(h.enter_preview(WIDE));
    paint(&mut h, WIDE, "");
    h.set_now_ms(1_895);
    paint(&mut h, WIDE, "entry-before-interrupt");
    assert!(h.apply_escape());
    assert!(!h.preview_active());
    assert!(h
        .editor_state()
        .editor_ui
        .preview
        .deck_handoff
        .unwrap()
        .is_returning());
    h.set_now_ms(2_300);
    let mut final_editor = paint(&mut h, WIDE, "interrupt-editor-terminal");
    assert_eq!(rgb(&mut final_editor, 550.0, 210.0), [204; 3]);
    assert!(h.editor_state().editor_ui.preview.deck_handoff.is_none());
    assert_eq!(h.editor_state().viewport, editor);
    assert_eq!(h.editor_state().doc, original_doc);
}

#[test]
fn reduced_motion_uses_the_existing_editor_and_stage_without_a_handoff_deadline() {
    let mut h = host();
    h.editor_state_mut().editor_ui.reduced_motion = true;
    paint(&mut h, WIDE, "");
    assert!(h.enter_preview(WIDE));
    let mut stage = paint(&mut h, WIDE, "reduced-stage");
    assert_eq!(rgb(&mut stage, 41.0, 514.0), [255; 3]);
    assert!(h.editor_state().editor_ui.preview.deck_handoff.is_none());
    assert!(h.apply_escape());
    let mut editor = paint(&mut h, WIDE, "reduced-editor");
    assert_eq!(rgb(&mut editor, 550.0, 210.0), [204; 3]);
    assert!(h.editor_state().editor_ui.preview.deck_handoff.is_none());
}
