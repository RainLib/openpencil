//! Synthetic A/C/B deck in the real native host and a 2x raster Skia
//! surface. This doesn't claim a desktop window, OS dialogs, or a screen reader.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use accesskit::{NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::{ExportFormat, FileAction};
use op_editor_core::{EditorState, LeftPanelTab, NodeId as DocId, ThemeMode};
use op_editor_ui::Point2D;
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo, Surface};

#[path = "r60_slides_rail/r66_selection.rs"]
mod r66_selection;
#[path = "r60_slides_rail/r69_framing.rs"]
mod r69_framing;
#[path = "r60_slides_rail/r72_escape.rs"]
mod r72_escape;
#[path = "r60_slides_rail/r73_camera.rs"]
mod r73_camera;
#[path = "r60_slides_rail/r76_keyboard.rs"]
mod r76_keyboard;
#[path = "r60_slides_rail/r77_card_visual.rs"]
mod r77_card_visual;

const EAST: &str = include_str!("../../../docs/testing/r48-deck-fallback/east.op");
const VIEWS: [(f32, f32); 2] = [(1298.0, 1029.0), (820.0, 900.0)];

fn new_host(longer: bool) -> WidgetHostNative {
    let mut sample = serde_json::from_str::<serde_json::Value>(EAST).unwrap();
    if longer {
        let children = sample["pages"][0]["children"].as_array_mut().unwrap();
        for idx in 0..8 {
            let mut extra = children[idx % 3].clone();
            extra["id"] = format!("r60-extra-{}", idx + 4).into();
            extra["name"] = format!("Slide {}", idx + 4).into();
            extra["x"] = (3200 + idx * 1000).into();
            extra["y"] = 55.into();
            children.push(extra);
        }
    }
    host_from_sample(&sample.to_string())
}

fn host_from_sample(sample: &str) -> WidgetHostNative {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(sample).unwrap().value);
    state.editor_ui.scenario = Some(op_editor_core::scene_template_catalog::TemplateScene::Slides);
    state.editor_ui.home.hide();
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    let state = host.editor_state_mut();
    state.editor_ui.sidebar_open = true;
    state.editor_ui.slides_panel.tab = LeftPanelTab::Slides;
    state.editor_ui.theme_mode = ThemeMode::Dark;
    state.editor_ui.locale = op_editor_ui::i18n::Locale::EnUs;
    state.editor_ui.reduced_motion = true;
    state.set_single_selection(DocId::new("r48-b"));
    host
}

fn paint(host: &mut WidgetHostNative, (w, h): (f32, f32), tag: &str) -> Surface {
    let mut surface = surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
    let mut backend = NativeBackend::with_dpi(2.0);
    surface.canvas().scale((2.0, 2.0));
    for beat in 1..=7 {
        host.set_now_ms(beat * 1_000);
        host.paint(
            &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
            w,
            h,
        );
    }
    if let Some(path) = std::env::var_os("OPENPENCIL_R60_NATIVE_OUT").filter(|_| !tag.is_empty()) {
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

fn pixel(surface: &mut Surface, x: f32, y: f32) -> [u8; 3] {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut bytes = [0; 4];
    assert!(surface.read_pixels(&info, &mut bytes, 4, ((x * 2.0) as i32, (y * 2.0) as i32)));
    bytes[..3].try_into().unwrap()
}

fn tree(host: &mut WidgetHostNative, view: (f32, f32)) -> TreeUpdate {
    host.accessibility_tree_update(view.0, view.1)
}

fn named(tree: &TreeUpdate, name: &str) -> (NodeId, accesskit::Rect) {
    tree.nodes
        .iter()
        .find(|(_, node)| {
            node.label() == Some(name)
                && matches!(node.role(), Role::Button | Role::TreeItem | Role::MenuItem)
        })
        .map(|(id, node)| (*id, node.bounds().unwrap()))
        .unwrap_or_else(|| panic!("missing {name}"))
}

fn active(tree: &TreeUpdate) -> Option<&str> {
    tree.nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, n)| n.label())
}

fn center(r: accesskit::Rect) -> Point2D {
    Point2D::new(((r.x0 + r.x1) * 0.5) as f32, ((r.y0 + r.y1) * 0.5) as f32)
}

fn pointer(host: &mut WidgetHostNative, view: (f32, f32), at: Point2D) {
    assert!(host.apply_press(at.x, at.y, view.0, view.1));
    assert!(host.apply_release_with_viewport(view.0, view.1));
}

#[test]
fn painted_rail_preserves_actual_board_undo_and_pdf_targets_at_two_widths() {
    for view in VIEWS {
        let mut host = new_host(false);
        paint(&mut host, view, "");
        let at = tree(&mut host, view);
        let mut boxes = Vec::new();
        for (i, name) in ["R48 A", "R48 C", "R48 B"].into_iter().enumerate() {
            let (_, r) = named(&at, name);
            assert_eq!(
                [r.x0, r.y0, r.x1 - r.x0, r.y1 - r.y0],
                [20.0, 155.0 + 164.0 * i as f64, 354.0, 160.0]
            );
            boxes.push(r);
        }
        pointer(&mut host, view, center(boxes[2]));
        let mut default = paint(&mut host, view, "default");
        assert_eq!(pixel(&mut default, 196.0, 230.0), [242, 114, 100]);
        assert_eq!(pixel(&mut default, 196.0, 395.0), [112, 169, 248]);
        assert_eq!(pixel(&mut default, 196.0, 555.0), [69, 187, 137]);
        let idle = pixel(&mut default, 28.0, 205.0);
        let selected = pixel(&mut default, 28.0, 545.0);
        assert!(selected[2] > idle[2] + 25);
        assert_ne!(
            pixel(&mut default, 20.5, 545.0),
            [59, 130, 246],
            "no selected blue outline"
        );
        assert!(host.apply_cursor_move(196.0, 230.0));
        let mut hover = paint(&mut host, view, "hover");
        assert_ne!(
            pixel(&mut hover, 28.0, 205.0),
            idle,
            "hover paints only its own row"
        );
        assert_eq!(pixel(&mut hover, 28.0, 545.0), selected);

        assert!(host.apply_slides_key("Tab", false));
        assert_eq!(active(&tree(&mut host, view)), Some("Present"));
        paint(&mut host, view, "key-focus");
        assert!(host.apply_slides_key("Tab", false));
        assert_eq!(active(&tree(&mut host, view)), Some("Export PDF"));
        assert!(host.apply_slides_key("Enter", false));
        let open = tree(&mut host, view);
        assert_eq!(active(&open), Some("Export all slides"));
        let selected_pdf = center(named(&open, "Export selected slides (1)").1);
        assert!(selected_pdf.y > view.1 - 107.0, "menu below the rail clip");
        paint(&mut host, view, "menu");
        assert!(host.apply_slides_key("Tab", false));
        assert_eq!(
            active(&tree(&mut host, view)),
            Some("Export selected slides (1)")
        );
        assert!(host.apply_slides_key("Escape", false));
        assert_eq!(active(&tree(&mut host, view)), Some("Export PDF"));
        assert_eq!(host.editor_state().editor_ui.pending_file_action, None);

        // A real mouse click on the below-dock row queues the desktop
        // PDF subset, not a composer focus or canvas click.
        let export = center(named(&tree(&mut host, view), "Export PDF").1);
        pointer(&mut host, view, export);
        pointer(&mut host, view, selected_pdf);
        assert_eq!(
            host.editor_state_mut().editor_ui.pending_file_action.take(),
            Some(FileAction::ExportDeckPdfSelection)
        );
        assert_eq!(
            host.editor_state().editor_ui.export_format,
            ExportFormat::Pdf
        );
        assert_eq!(
            op_editor_core::preview_slideshow::selected_page_boards(host.editor_state()),
            vec!["r48-b"]
        );
        assert!(host.apply_slides_key("Enter", false));
        assert!(host.apply_slides_key("Enter", false));
        assert_eq!(
            host.editor_state_mut().editor_ui.pending_file_action.take(),
            Some(FileAction::ExportImageConfirm)
        );

        let doc = host.editor_state().doc.clone();
        let viewport = host.editor_state().viewport;
        let present = center(named(&tree(&mut host, view), "Present").1);
        pointer(&mut host, view, present);
        assert_eq!(
            host.editor_state()
                .preview_slideshow()
                .unwrap()
                .current_board(),
            Some("r48-b")
        );
        let mut stage = paint(&mut host, view, "present");
        assert_eq!(
            pixel(&mut stage, view.0 / 2.0, view.1 / 2.0),
            [69, 187, 137]
        );
        assert!(host.apply_escape());
        assert_eq!(
            host.editor_state().viewport,
            viewport,
            "same-board return is not changed"
        );
        assert_eq!(host.editor_state().doc, doc);
        paint(&mut host, view, "return");

        let a = center(boxes[0]);
        let c = center(boxes[1]) + Point2D::new(0.0, 38.0);
        let history = host.editor_state().history.past.len();
        assert!(host.apply_press(a.x, a.y, view.0, view.1));
        assert!(host.apply_cursor_move(c.x, c.y));
        paint(&mut host, view, "drag");
        assert!(host.apply_release_with_viewport(view.0, view.1));
        assert_eq!(
            op_editor_core::preview_slideshow::active_page_boards(host.editor_state()),
            vec!["r48-c", "r48-a", "r48-b"]
        );
        let (id, _) = named(&tree(&mut host, view), "R48 A");
        assert_eq!(
            id,
            named(&at, "R48 A").0,
            "semantic key survives the reorder"
        );
        assert_eq!(host.editor_state().history.past.len(), history + 1);
        assert!(host.apply_undo());
        assert_eq!(host.editor_state().doc, doc);
        eprintln!("R60 native {view:?}: 2x Skia colors {idle:?}/{selected:?}, real B stage and same camera, 1 reorder history, selected/all PDF intent");
    }
}

#[test]
fn long_rail_scrolls_and_keeps_footer_and_camera_fixed() {
    for view in VIEWS {
        let mut host = new_host(true);
        paint(&mut host, view, "long-start");
        let before = tree(&mut host, view);
        let footer = named(&before, "Present");
        let camera = host.editor_state().viewport;
        let doc = host.editor_state().doc.clone();
        assert!(host.apply_wheel(180.0, 439.0, -670.0, view.0, view.1));
        let mid = tree(&mut host, view);
        assert!(!mid
            .nodes
            .iter()
            .any(|(_, n)| n.role() == Role::TreeItem && n.label() == Some("R48 A")));
        paint(&mut host, view, "long-wheel");
        let state = host.editor_state();
        let rail =
            op_editor_ui::widgets::host_canvas_geometry::layer_panel_rect_at(state, view.0, view.1);
        let layout = op_editor_ui::widgets::slides_panel_flow::layout(
            state,
            &op_editor_ui::widgets::slides_panel_flow::slides(state),
            &op_editor_ui::layout_scene::LayoutScene::default(),
            rail,
            view.1,
        )
        .unwrap();
        let thumb = layout.scrollbar_thumb().unwrap();
        let start = thumb.origin + thumb.size * 0.5;
        assert!(host.apply_press(start.x, start.y, view.0, view.1));
        assert!(host.apply_cursor_move(start.x, view.1 - 154.0));
        assert!(host.apply_release_with_viewport(view.0, view.1));
        let end = tree(&mut host, view);
        assert_eq!(named(&end, "Present"), footer);
        assert!(named(&end, "Slide 11").1.y1 <= f64::from(view.1 - 155.0));
        assert_eq!(host.editor_state().viewport, camera);
        assert_eq!(host.editor_state().doc, doc);
        paint(&mut host, view, "long-end");
        eprintln!("R60 native {view:?}: 11-slide wheel, captured scrollbar and fixed footer");
    }
}
