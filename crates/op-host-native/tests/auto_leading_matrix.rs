//! R29: real WidgetHostNative input and raster Skia rows for the web fixture.
#![cfg(all(
    feature = "gl-host",
    feature = "bundled-design-fonts",
    not(target_os = "windows")
))]

use accesskit::Role;
use jian_ops_schema::node::{FontWeight, PenNode};
use op_editor_core::{
    editor_ui_state::FileAction, EditorState, Locale, PropertyFocus, ThemeMode, Viewport,
};
use op_editor_ui::widgets::{
    host_canvas_geometry as geometry, CanvasViewport, PaintCx, PropertyPanel, Widget,
};
use op_editor_ui::{Point2D, Rect};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::{json, Value};

const MATRIX: &str =
    include_str!("../../../docs/testing/editor-auto-leading-r29/fixtures/matrix.json");
const FONT: &[u8] = include_bytes!("../assets/Roboto-Regular.ttf");

struct Batch {
    id: String,
    cases: Vec<Value>,
}

fn fixture(id: &str) -> &'static str {
    match id {
        "size-12" => {
            include_str!("../../../docs/testing/editor-auto-leading-r29/fixtures/size-12.op")
        }
        "size-16" => {
            include_str!("../../../docs/testing/editor-auto-leading-r29/fixtures/size-16.op")
        }
        "size-24" => {
            include_str!("../../../docs/testing/editor-auto-leading-r29/fixtures/size-24.op")
        }
        "r25-boundary" => {
            include_str!("../../../docs/testing/editor-auto-leading-r29/fixtures/r25-boundary.op")
        }
        _ => panic!("unexpected R29 fixture {id}"),
    }
}

fn save(image: &skia_safe::Image, name: &str) {
    if let Some(dir) = std::env::var_os("OPENPENCIL_R29_SKIA_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = image
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{name}.png")), png.as_bytes()).unwrap();
    }
}

fn raster(w: i32, h: i32) -> skia_safe::Surface {
    let mut surface = skia_safe::surfaces::raster_n32_premul((w * 2, h * 2)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    surface
}

const W: f32 = 1298.0;
const H: f32 = 1029.0;

fn click(host: &mut WidgetHostNative, at: Point2D) {
    host.apply_cursor_move(at.x, at.y);
    assert!(host.apply_press(at.x, at.y, W, H));
    host.apply_release_with_viewport(W, H);
}

fn select(host: &mut WidgetHostNative, name: &str) {
    let tree = host.accessibility_tree_update(W, H);
    let row = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::TreeItem && node.label() == Some(name))
        .unwrap_or_else(|| panic!("missing layer row {name}"))
        .1
        .bounds()
        .unwrap();
    click(
        host,
        Point2D::new(
            ((row.x0 + row.x1) / 2.0) as f32,
            ((row.y0 + row.y1) / 2.0) as f32,
        ),
    );
    assert_eq!(host.editor_state().selection.anchor.as_str(), name);
}

fn ink_rows(image: &skia_safe::Image, rect: Rect) -> Value {
    let px = image.peek_pixels().unwrap();
    let x0 = (rect.origin.x * 2.0).round() as i32;
    let y0 = (rect.origin.y * 2.0).round() as i32;
    let end = x0 + ((rect.size.x + 10.0).min(135.0) * 2.0).ceil() as i32;
    let rows: Vec<_> = (y0 - 2..y0 + ((rect.size.y + 10.0) * 2.0).ceil() as i32)
        .map(|y| {
            (x0 - 1..end)
                .filter(|x| {
                    let p = px.get_color((*x, y));
                    p.r() < 84 && p.g() < 84 && p.b() < 84
                })
                .count()
        })
        .collect();
    let mut bands: Vec<[f32; 2]> = vec![];
    for (i, n) in rows.iter().enumerate() {
        if *n < 3 {
            continue;
        }
        let y = (i as f32 - 2.0) / 2.0;
        if let Some(band) = bands.last_mut().filter(|b| y - b[1] <= 1.0) {
            band[1] = y;
        } else {
            bands.push([y, y]);
        }
    }
    bands.retain(|b| b[1] - b[0] >= 1.0);
    json!({"dpr":2,"physicalOrigin":[x0,y0],"rowOffset":-2,"leftOffset":-1,
        "width":end-x0+1,"rows":rows,"bands":bands})
}

fn node_value(host: &WidgetHostNative) -> Value {
    serde_json::to_value(host.editor_state().selected_node().unwrap()).unwrap()
}

fn menu(host: &mut WidgetHostNative, label: &str, action: FileAction) {
    use op_editor_ui::widgets::file_menu::FILE_MENU_TRIGGER_ID;
    assert!(host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
    let tree = host.accessibility_tree_update(W, H);
    let item = tree.nodes.iter().find(|(_, node)| {
        node.role() == Role::MenuItem
            && node
                .label()
                .is_some_and(|s| s.to_ascii_lowercase().starts_with(label))
    });
    let (id, _) = item.unwrap_or_else(|| panic!("missing File menu row {label}"));
    assert!(host.apply_a11y_action(id.0, false));
    assert_eq!(
        host.editor_state_mut().editor_ui.pending_file_action.take(),
        Some(action)
    );
}

fn size_mode_roundtrip(
    host: &mut WidgetHostNative,
    backend: &mut NativeBackend,
    window: &mut skia_safe::Surface,
) {
    select(host, "16-r25-72-auto");
    let before = node_value(host);
    let before_history = host.editor_state().history.past.len();
    let rail = geometry::property_panel_rect(host.editor_state(), W, H);
    click(host, rail.origin + Point2D::new(68.0, 699.0));
    assert_eq!(
        host.editor_state().ui.property_focus,
        Some(PropertyFocus::LineHeight)
    );
    assert!(host.apply_select_all());
    for c in "150%".chars() {
        assert!(host.apply_text(c));
    }
    assert!(host.apply_send());
    let explicit = node_value(host);
    assert_eq!(explicit["lineHeight"], 1.5);
    assert_eq!(host.editor_state().history.past.len(), before_history + 1);

    // The host issues real File commands. The harness supplies the local
    // scratch path and common .op schema writer rather than an OS picker.
    let out = std::env::var_os("OPENPENCIL_R29_SKIA_DIR").map(std::path::PathBuf::from);
    let write = |host: &mut WidgetHostNative, tag: &str| {
        let folder = out.as_ref()?;
        menu(host, "save", FileAction::Save);
        let path = folder.join(format!("leading-{tag}.op"));
        let source = serde_json::to_string_pretty(&host.editor_state().doc).unwrap();
        op_pen_loader::write_source_with_current_schema(
            &mut std::fs::File::create(&path).unwrap(),
            &source,
            op_pen_loader::EditorMeta::from_state(host.editor_state()),
        )
        .unwrap();
        Some(path)
    };
    write(host, "explicit");
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().history.past.len(), before_history);
    assert_eq!(node_value(host), before);
    let mut reopened = None;
    if let Some(auto_path) = write(host, "auto") {
        let expected = host.editor_state().doc.clone();
        menu(host, "open file", FileAction::Open);
        let content = std::fs::read_to_string(auto_path).unwrap();
        host.install_open_document(
            jian_ops_schema::load_str(&content).unwrap().value,
            op_pen_loader::extract_editor_meta(&content),
            Some("leading-auto.op".into()),
        )
        .unwrap();
        assert!(host.editor_state().history.past.is_empty());
        assert_eq!(host.editor_state().doc.pages, expected.pages);
        host.apply_workspace_fit(W, H);
        host.set_now_ms(10_000);
        host.paint(&mut NativeFrameBackend::new(backend, window.canvas()), W, H);
        select(host, "16-r25-72-auto");
        assert_eq!(node_value(host), before);
        reopened = write(host, "reopened");
    }
    println!(
        "{}",
        json!({"stage":"custom-number-edit","explicit":explicit,"undoRestored":before,
        "oneUndo":true,"savedAndReopenedWithHostIntents":reopened.is_some()})
    );
}

fn probe(batch: Batch, public_inter: bool) {
    let mut doc = jian_ops_schema::load_str(fixture(&batch.id)).unwrap().value;
    if public_inter {
        let PenNode::Frame(frame) = &mut doc.pages.as_mut().unwrap()[0].children[0] else {
            unreachable!("matrix root artboard");
        };
        for node in frame.children.iter_mut().flatten() {
            if let PenNode::Text(text) = node {
                if text.font_family.is_none() {
                    text.font_family = Some("Inter".into());
                    text.font_weight = Some(FontWeight::Keyword("400".into()));
                }
            }
        }
    }
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.set_host_locale_override(Some(Locale::EnUs));
    ui.set_host_theme_override(Some(ThemeMode::Dark));
    host.set_now_ms(1000);
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut window = raster(W as i32, H as i32);
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, window.canvas()),
        W,
        H,
    );
    host.apply_workspace_fit(W, H);
    let scene = host.layout_scene().clone();
    let mut identity = host.editor_state().clone();
    identity.viewport = Viewport::IDENTITY;
    let mut canvas = raster(W as i32, H as i32);
    let mut identity_canvas = CanvasViewport::from_editor(&identity, &scene);
    identity_canvas.set_auto_line_boxes(host.canvas_line_boxes());
    identity_canvas.paint(
        &mut PaintCx {
            backend: &mut NativeFrameBackend::new(&mut backend, canvas.canvas()),
        },
        Rect::xywh(0.0, 0.0, W, H),
    );
    let art = canvas.image_snapshot();
    save(&art, &format!("{}-identity-canvas", batch.id));
    for (i, spec) in batch.cases.iter().enumerate() {
        host.set_now_ms(1500 + 300 * i as u64);
        let name = spec["id"].as_str().unwrap();
        select(&mut host, name);
        let node = scene.active_page().unwrap().find(name).unwrap();
        let panel = PropertyPanel::for_selection_with_scene(host.editor_state(), &scene).unwrap();
        let actual = ink_rows(&art, node.bounds);
        assert_eq!(
            actual["bands"].as_array().unwrap().len(),
            spec["count"].as_u64().unwrap() as usize,
            "{name}: {actual}"
        );
        let initial = node_value(&host);
        assert_eq!(initial["content"], spec["content"]);
        assert_eq!(initial["textGrowth"], "fixed-width");
        assert!(!initial.as_object().unwrap().contains_key("height"));
        let line_box = host.canvas_line_boxes().get(name).cloned();
        if std::env::var_os("OPENPENCIL_R29_VERIFY").is_some() {
            if node.font_family == "Inter" && node.line_height == 0.0 {
                let box_data = line_box
                    .as_ref()
                    .expect("measured line box for named Inter");
                let observed = match spec["size"].as_u64().unwrap() {
                    12 => [12.0, 15.0],
                    16 => [16.0, 19.0],
                    24 => [23.0, 29.0],
                    size => panic!("unobserved size {size}"),
                };
                assert_eq!([box_data.baseline, box_data.pitch], observed);
                assert_eq!(
                    node.bounds.size.y,
                    box_data.pitch * spec["count"].as_u64().unwrap() as f32
                );
            } else {
                assert!(line_box.is_none(), "{name}");
            }
        }
        let rail = geometry::property_panel_rect(host.editor_state(), W, H);
        if name == "16-soft-3-auto" || name.contains("r25") {
            host.paint(
                &mut NativeFrameBackend::new(&mut backend, window.canvas()),
                W,
                H,
            );
            save(&window.image_snapshot(), &format!("{name}-skia"));
        }
        let history = host.editor_state().history.past.len();
        click(&mut host, rail.origin + Point2D::new(175.0, 394.0));
        let fixed = node_value(&host);
        assert_eq!(fixed["textGrowth"], "fixed-width-height");
        assert_eq!(
            fixed["height"].as_f64(),
            Some(f64::from(node.bounds.size.y))
        );
        assert_eq!(host.editor_state().history.past.len(), history + 1);
        assert!(host.apply_undo());
        assert_eq!(node_value(&host), initial);
        assert_eq!(host.editor_state().history.past.len(), history);
        assert_eq!(
            host.layout_scene()
                .active_page()
                .unwrap()
                .find(name)
                .unwrap()
                .bounds,
            node.bounds
        );
        println!(
            "{}",
            json!({"stage":"case","spec":spec,"viewport":[W,H],"dpr":2,
            "layoutHeight":node.bounds.size.y,"inspector":[panel.snapshot.width,panel.snapshot.height],
            "paintRows":actual,"initial":initial,"frozen":fixed,"undo":node_value(&host),
            "undoDepth":[history,history+1,history],"sceneFontFamily":node.font_family,"sceneLineHeight":node.line_height,
            "autoLineBox":line_box.map(|m|[m.baseline,m.pitch]),
            "productPublicInterProbe":public_inter})
        );
    }
    if batch.id == "r25-boundary" {
        size_mode_roundtrip(&mut host, &mut backend, &mut window);
    }
}

fn fractional_width_through_native_inspector() {
    let text = "alignment";
    let doc = jian_ops_schema::load_str(
        r##"{"version":"1.0","children":[{"type":"text","id":"fractional","name":"fractional",
          "x":40,"y":70,"width":68,"textGrowth":"fixed-width","fontSize":16,"fontFamily":"Inter",
          "content":"alignment","fill":[{"type":"solid","color":"#FFFFFF"}]}]}"##,
    )
    .unwrap()
    .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut window = raster(W as i32, H as i32);
    let paint = |host: &mut WidgetHostNative,
                 backend: &mut NativeBackend,
                 window: &mut skia_safe::Surface| {
        host.paint(&mut NativeFrameBackend::new(backend, window.canvas()), W, H);
    };
    paint(&mut host, &mut backend, &mut window);
    select(&mut host, "fractional");
    let rail = geometry::property_panel_rect(host.editor_state(), W, H);
    let width_field = rail.origin + Point2D::new(67.0, 326.0);
    let observe_lines = |host: &mut WidgetHostNative, width: f64, displayed: &str, end: usize| {
        let bounds = host
            .layout_scene()
            .active_page()
            .unwrap()
            .find("fractional")
            .unwrap()
            .bounds;
        let label = op_editor_ui::widgets::property_panel_commit::property_focus_initial(
            PropertyFocus::SizeW,
            &PropertyPanel::for_selection(host.editor_state()).unwrap(),
        );
        assert_eq!(label, displayed);
        let prepared = host.canvas_line_boxes()["fractional"]
            .emergency_ranges(text, bounds.size.x)
            .expect("prepared Skia line ranges");
        assert_eq!(prepared, &[0..end, end..9]);
        assert_eq!((bounds.size.x, bounds.size.y), (width as f32, 38.0));
        println!(
            "{}",
            json!({"stage":"r116-native-width","authoredWidth":width,"label":label,
                "scene":[bounds.size.x,bounds.size.y],"preparedRanges":prepared})
        );
    };
    let start = node_value(&host);
    observe_lines(&mut host, 68.0, "68", 7);

    for (typed, expected, displayed, end) in [
        ("67.99", 67.99, "67.99", 7),
        ("68.000001", 68.000_001, "68", 8),
    ] {
        let history = host.editor_state().history.past.len();
        click(&mut host, width_field);
        assert_eq!(
            host.editor_state().ui.property_focus,
            Some(PropertyFocus::SizeW)
        );
        assert!(host.apply_select_all());
        for letter in typed.chars() {
            assert!(host.apply_text(letter));
        }
        assert!(host.apply_send());
        let changed = node_value(&host);
        assert_eq!(changed["width"].as_f64(), Some(expected));
        assert!(!changed.as_object().unwrap().contains_key("height"));
        assert_eq!(host.editor_state().history.past.len(), history + 1);
        paint(&mut host, &mut backend, &mut window);
        observe_lines(&mut host, expected, displayed, end);

        click(&mut host, width_field);
        assert!(host.apply_send());
        assert_eq!(node_value(&host), changed);
        assert_eq!(host.editor_state().history.past.len(), history + 1);
        assert!(host.apply_undo());
        assert_eq!(node_value(&host), start);
        paint(&mut host, &mut backend, &mut window);
        observe_lines(&mut host, 68.0, "68", 7);
    }
}

#[test]
fn auto_leading_matrix_through_skia_canvas_and_real_inspector() {
    op_host_native::bundled_design_fonts::register();
    jian_skia::register_imported_font(FONT.to_vec()).unwrap();
    let public_inter = std::env::var_os("OPENPENCIL_R29_PUBLIC_INTER").map(|path| {
        let bytes = std::fs::read(path).unwrap();
        let length = bytes.len();
        let face = jian_skia::register_imported_font(bytes).unwrap();
        assert_eq!(face.family, "Inter");
        println!(
            "{}",
            json!({"stage":"font","inter":face.family,"bytes":length})
        );
    });
    let matrix: Vec<Value> = serde_json::from_str(MATRIX).unwrap();
    for batch in matrix {
        probe(
            Batch {
                id: batch["id"].as_str().unwrap().to_string(),
                cases: batch["cases"].as_array().unwrap().clone(),
            },
            public_inter.is_some(),
        );
    }
    if public_inter.is_some() {
        fractional_width_through_native_inspector();
    }
}
