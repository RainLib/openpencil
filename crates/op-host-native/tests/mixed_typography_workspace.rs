//! Mixed typography and stroke through the native host and raster Skia.
//! This is not an OS window or an input driver.
#![cfg(all(
    feature = "gl-host",
    feature = "bundled-design-fonts",
    not(target_os = "windows")
))]

use accesskit::{Node, Role};
use op_editor_core::{
    editor_ui_state::FileAction, walkers::find_node, EditorState, Locale, NodeId,
    PropertyFocus as F, ThemeMode,
};
use op_editor_ui::widgets::{
    editor_panel_chrome as chrome, file_menu::FILE_MENU_TRIGGER_ID, host_canvas_geometry as geom,
    PropertyPanel,
};
use op_editor_ui::{Point2D, Rect};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

#[path = "mixed_typography_workspace/mixed_stroke_edges.rs"]
mod stroke_edges;

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-mixed-inspector.op");
const STROKE_FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-mixed-stroke.op");
const TEXT: &str = "studio-text";
const RECT: &str = "studio-rect";
const REVIEW: &str = "studio-review";
const SPARE: &str = "studio-spare";
type Viewport = (f32, f32);

struct Replay {
    host: WidgetHostNative,
    size: Viewport,
    epoch: u64,
    out: Option<PathBuf>,
}

impl Replay {
    fn new(size: Viewport) -> Self {
        Self::from_source(size, FIXTURE, "OPENPENCIL_R34_SKIA_DIR")
    }

    fn from_source(size: Viewport, source: &str, evidence: &str) -> Self {
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(source).unwrap().value);
        state.editor_ui.home.hide();
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        let chrome = &mut host.editor_state_mut().editor_ui;
        chrome.set_host_locale_override(Some(Locale::EnUs));
        chrome.set_host_theme_override(Some(ThemeMode::Dark));
        let out = std::env::var_os(evidence).map(PathBuf::from);
        if let Some(ref path) = out {
            fs::create_dir_all(path).unwrap();
        }
        Self {
            host,
            size,
            epoch: 1000,
            out,
        }
    }

    fn capture(&mut self, tag: &str) {
        self.epoch += 30;
        self.host.set_now_ms(self.epoch);
        let (w, h) = self.size;
        let mut backend = NativeBackend::with_dpi(2.0);
        let mut surface =
            skia_safe::surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
        surface.canvas().scale((2.0, 2.0));
        self.host.paint(
            &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
            w,
            h,
        );
        if let Some(dir) = &self.out {
            let png = surface
                .image_snapshot()
                .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
                .unwrap();
            fs::write(dir.join(format!("{w}-{tag}.png")), png.as_bytes()).unwrap();
        }
    }

    fn click(&mut self, at: Point2D) {
        self.epoch += 370;
        self.host.set_now_ms(self.epoch);
        self.host.apply_cursor_move(at.x, at.y);
        assert!(self.host.apply_press(at.x, at.y, self.size.0, self.size.1));
        self.host
            .apply_release_with_viewport(self.size.0, self.size.1);
    }

    fn layer(&mut self, label: &str, shift: bool) {
        let (_, node) = self.a11y(Role::TreeItem, label);
        let r = node.bounds().unwrap();
        self.host.set_modifier_shift(shift);
        self.click(Point2D::new(
            ((r.x0 + r.x1) * 0.5) as f32,
            ((r.y0 + r.y1) * 0.5) as f32,
        ));
        self.host.set_modifier_shift(false);
    }

    fn a11y(&mut self, role: Role, label: &str) -> (u64, Node) {
        self.host
            .accessibility_tree_update(self.size.0, self.size.1)
            .nodes
            .into_iter()
            .find(|(_, n)| n.role() == role && n.label() == Some(label))
            .map(|(id, n)| (id.0, n))
            .unwrap_or_else(|| panic!("missing {role:?} {label}"))
    }

    fn panel(&self) -> Rect {
        geom::property_panel_rect(self.host.editor_state(), self.size.0, self.size.1)
    }

    fn toggle_panel(&mut self) {
        let rect = chrome::inspector_button_at(self.host.editor_state(), self.size.0, self.size.1)
            .unwrap();
        self.click(rect.origin + rect.size * 0.5);
    }

    fn scroll(&mut self, dy: f32) -> f32 {
        let (w, h) = self.size;
        let p = self.panel();
        assert!(self
            .host
            .apply_wheel(p.origin.x + 112.0, p.origin.y + 320.0, dy, w, h));
        self.host
            .editor_state()
            .editor_ui
            .property_panel_scroll
            .offset
    }

    fn choose_opacity(&mut self) {
        self.scroll(1500.0);
        let rect = self.panel();
        self.click(rect.origin + Point2D::new(61.0, 430.0));
        assert_eq!(self.host.editor_state().ui.property_focus, Some(F::Opacity));
    }

    fn tab(&mut self, target: F) -> Rect {
        assert!(self.host.apply_workspace_property_tab(false));
        self.anchor(target)
    }

    fn anchor(&mut self, target: F) -> Rect {
        assert_eq!(self.host.editor_state().ui.property_focus, Some(target));
        let r = self.host.ime_anchor_rect(self.size.0, self.size.1).unwrap();
        let panel = self.panel();
        assert!(r.origin.y >= panel.origin.y);
        assert!(r.origin.y + r.size.y <= panel.origin.y + panel.size.y);
        r
    }

    fn hit_anchor(&mut self, r: Rect, f: F) {
        let at = r.origin + Point2D::new(12.0, 10.0);
        let panel = PropertyPanel::for_selection(self.host.editor_state()).unwrap();
        assert_eq!(panel.hit_test(self.panel(), at), Some(f));
        self.click(at);
        assert_eq!(self.anchor(f), r);
    }

    fn draft(&mut self, value: &str) {
        assert!(self.host.apply_select_all());
        for ch in value.chars() {
            assert!(self.host.apply_text(ch));
        }
    }

    fn seeded(&self) -> &str {
        self.host.editor_state().ui.property_input.text()
    }

    fn node(&self, id: &str) -> Value {
        serde_json::to_value(
            find_node(self.host.editor_state().active_children(), &NodeId::new(id)).unwrap(),
        )
        .unwrap()
    }

    fn depths(&self) -> usize {
        self.host.editor_state().history.past.len()
    }

    fn selection(&self) -> Vec<&str> {
        self.host
            .editor_state()
            .selection
            .set
            .iter()
            .map(NodeId::as_str)
            .collect()
    }

    fn menu(&mut self, label: &str, action: FileAction) {
        assert!(self.host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
        let (id, _) = self
            .host
            .accessibility_tree_update(self.size.0, self.size.1)
            .nodes
            .into_iter()
            .find(|(_, node)| {
                node.role() == Role::MenuItem
                    && node
                        .label()
                        .is_some_and(|value| value.to_ascii_lowercase().starts_with(label))
            })
            .unwrap_or_else(|| panic!("missing File menu item {label}"));
        assert!(self.host.apply_a11y_action(id.0, false));
        assert_eq!(
            self.host
                .editor_state_mut()
                .editor_ui
                .pending_file_action
                .take(),
            Some(action)
        );
    }

    fn save(&mut self, tag: &str) -> String {
        self.menu("save", FileAction::Save);
        let mut bytes = Vec::new();
        op_pen_loader::write_source_with_current_schema(
            &mut bytes,
            &serde_json::to_string_pretty(&self.host.editor_state().doc).unwrap(),
            op_pen_loader::EditorMeta::from_state(self.host.editor_state()),
        )
        .unwrap();
        if let Some(dir) = &self.out {
            let path = dir.join(format!("{}-{tag}.op", self.size.0));
            fs::write(&path, &bytes).unwrap();
            bytes = fs::read(path).unwrap();
        }
        String::from_utf8(bytes).unwrap()
    }
}

fn xy(r: Rect) -> [f32; 2] {
    [r.origin.x, r.origin.y]
}

fn stroke_point(r: &Replay, partial: bool) -> Point2D {
    r.panel().origin + Point2D::new(133.0, if partial { 613.0 } else { 621.0 })
}

fn hit_stroke_width(r: &mut Replay, partial: bool) -> Rect {
    r.scroll(1500.0);
    let point = stroke_point(r, partial);
    let panel = PropertyPanel::for_selection(r.host.editor_state()).unwrap();
    assert_eq!(panel.hit_test(r.panel(), point), Some(F::StrokeWidth));
    r.click(point);
    r.anchor(F::StrokeWidth)
}

#[test]
fn real_mixed_stroke_host_edits_only_existing_scalar_strokes_and_round_trips() {
    const B: &str = "studio-outline-b";
    const P: &str = "studio-plain";
    let widths =
        |r: &Replay| [RECT, B, P, SPARE].map(|id| r.node(id)["stroke"]["thickness"].as_f64());
    let original = [Some(1.0), Some(3.0), None, Some(4.0)];
    op_host_native::bundled_design_fonts::register();
    for size in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut r = Replay::from_source(size, STROKE_FIXTURE, "OPENPENCIL_R38_SKIA_DIR");
        r.capture("ready");
        r.host.apply_workspace_fit(size.0, size.1);
        r.layer("Text", false);
        r.layer("Outline A", true);
        assert_eq!(widths(&r), original);
        let original_pages = r.host.editor_state().doc.pages.clone();
        let camera = r.host.editor_state().viewport;
        let pane = r.panel();
        r.capture("one-stroked-top");
        let offset = r.scroll(-1000.0);
        assert!(offset > 0.0);
        r.capture("one-stroked-scroll");
        assert_eq!(r.host.editor_state().viewport, camera);

        hit_stroke_width(&mut r, false);
        assert_eq!(r.seeded(), "1");
        r.draft("9");
        assert!(r.host.apply_escape());
        assert_eq!(r.host.editor_state().ui.property_focus, None);
        assert_eq!(r.selection(), [TEXT, RECT]);
        assert_eq!(widths(&r), original);
        assert_eq!(r.depths(), 0);
        r.choose_opacity();
        r.tab(F::StrokeHex);
        r.tab(F::StrokeOpacity);
        let width = r.tab(F::StrokeWidth);
        r.draft("6");
        let font = r.tab_after_weight();
        assert_eq!(font.origin.x - width.origin.x, 14.0);
        assert_eq!(r.seeded(), "16");
        assert_eq!(widths(&r), [Some(6.0), Some(3.0), None, Some(4.0)]);
        assert_eq!(r.depths(), 1);
        r.capture("one-width-tab");
        assert!(r.host.apply_escape());
        assert!(r.host.apply_undo());
        assert_eq!(r.host.editor_state().doc.pages, original_pages);
        assert_eq!(r.depths(), 0);

        r.layer("Text", false);
        r.layer("Plain", true);
        assert_eq!(r.selection(), [TEXT, RECT, B, P]);
        let selection = r.host.editor_state().selection.clone();
        r.scroll(1500.0);
        r.capture("partial-top");
        let partial = hit_stroke_width(&mut r, true);
        assert_eq!(width.origin.y - partial.origin.y, 8.0);
        assert!(r.seeded().is_empty());
        r.draft("8");
        assert!(r.host.apply_send());
        assert_eq!(widths(&r), [Some(8.0), Some(8.0), None, Some(4.0)]);
        assert_eq!(r.host.editor_state().selection, selection);
        assert_eq!(r.depths(), 1);
        r.capture("partial-width-enter");
        assert!(r.host.apply_undo());
        assert_eq!(r.host.editor_state().doc.pages, original_pages);
        assert_eq!(r.depths(), 0);

        hit_stroke_width(&mut r, true);
        r.draft("8");
        r.tab_after_weight();
        r.draft("24");
        r.tab(F::LineHeight);
        r.draft("150%");
        assert!(r.host.apply_send());
        assert_eq!(r.depths(), 3);
        assert_eq!(r.node(TEXT)["fontSize"], 24.0);
        assert_eq!(r.node(TEXT)["lineHeight"], 1.5);
        assert!(r.node(TEXT).get("width").is_none());
        let expected = r.host.editor_state().doc.pages.clone();
        let source = r.save("saved");
        r.menu("open file", FileAction::Open);
        r.host
            .install_open_document(
                jian_ops_schema::load_str(&source).unwrap().value,
                op_pen_loader::extract_editor_meta(&source),
                Some("mixed-stroke.op".into()),
            )
            .unwrap();
        assert!(r.selection().is_empty());
        assert_eq!(r.depths(), 0);
        assert_eq!(r.host.editor_state().doc.pages, expected);
        r.capture("opened");
        r.layer("Text", false);
        r.layer("Plain", true);
        hit_stroke_width(&mut r, true);
        assert_eq!(r.seeded(), "8");
        r.tab_after_weight();
        assert_eq!(r.seeded(), "24");
        r.tab(F::LineHeight);
        assert_eq!(r.seeded(), "150%");
        assert!(r.host.apply_escape());
        r.capture("reopened");
        assert_eq!(r.depths(), 0);
        assert_eq!(
            jian_ops_schema::load_str(&r.save("reopened"))
                .unwrap()
                .value
                .pages,
            expected
        );

        // A locked stroke-bearing target disables the whole width batch.
        let mut locked: Value = serde_json::from_str(STROKE_FIXTURE).unwrap();
        locked["pages"][0]["children"][0]["children"][2]["locked"] = json!(true);
        let mut l = Replay::from_source(size, &locked.to_string(), "OPENPENCIL_R38_SKIA_DIR");
        l.capture("locked-ready");
        l.layer("Text", false);
        l.layer("Outline B", true);
        assert_eq!(l.selection(), [TEXT, RECT, B]);
        let point = stroke_point(&l, false);
        assert_ne!(
            PropertyPanel::for_selection(l.host.editor_state())
                .unwrap()
                .hit_test(l.panel(), point),
            Some(F::StrokeWidth)
        );
        l.click(point);
        assert_ne!(
            l.host.editor_state().ui.property_focus,
            Some(F::StrokeWidth)
        );
        assert_eq!(widths(&l), original);
        assert_eq!(l.depths(), 0);
        l.capture("locked-width");
        println!(
            "{}",
            json!({"r38":true,"viewport":[size.0,size.1],"dpr":2,"host":"raster Skia",
            "panel":[pane.origin.x,pane.origin.y,pane.size.x,pane.size.y],"scroll":offset,
            "anchors":{"width":xy(width),"tabFont":xy(font),"partialWidth":xy(partial)},
            "selection":r.selection(),"oneWidthHistory":[0,1,0],"widths":[original,widths(&r)],
            "fontSize":r.node(TEXT)["fontSize"],"lineHeight":r.node(TEXT)["lineHeight"],
            "lockedWidthNotHit":true,"reopened":true})
        );
    }
}

fn paint_point(r: &Replay, focus: F) -> Point2D {
    r.panel().origin + Point2D::new(if focus == F::StrokeHex { 60.0 } else { 121.0 }, 575.0)
}

fn hit_paint(r: &mut Replay, focus: F) -> Rect {
    r.scroll(1500.0);
    let at = paint_point(r, focus);
    let panel = PropertyPanel::for_selection(r.host.editor_state()).unwrap();
    assert_eq!(panel.hit_test(r.panel(), at), Some(focus));
    r.click(at);
    r.anchor(focus)
}

fn no_paint_hits(r: &mut Replay) {
    r.scroll(1500.0);
    let panel = PropertyPanel::for_selection(r.host.editor_state()).unwrap();
    for focus in [F::StrokeHex, F::StrokeOpacity] {
        let at = paint_point(r, focus);
        assert_ne!(panel.hit_test(r.panel(), at), Some(focus));
        r.click(at);
        assert_eq!(r.host.editor_state().ui.property_focus, None);
    }
}

#[test]
fn real_mixed_stroke_paint_and_layer_opacity_stay_separate_through_native_save() {
    const B: &str = "studio-outline-b";
    const PLAIN: &str = "studio-plain";
    op_host_native::bundled_design_fonts::register();
    for size in [(1298.0, 1029.0), (820.0, 700.0)] {
        let evidence = "OPENPENCIL_R41_SKIA_DIR";
        let mut r = Replay::from_source(size, STROKE_FIXTURE, evidence);
        r.capture("paint-ready");
        r.host.apply_workspace_fit(size.0, size.1);
        r.layer("Text", false);
        r.layer("Outline A", true);
        let base = r.host.editor_state().doc.pages.clone();
        let start_a = r.node(RECT);
        let unaffected = [TEXT, B, PLAIN, SPARE].map(|id| r.node(id));
        r.capture("one-paint");

        let rgb = hit_paint(&mut r, F::StrokeHex);
        assert_eq!(r.seeded(), "#000000");
        r.draft("AB9842");
        assert!(r.host.apply_escape());
        assert_eq!(r.selection(), [TEXT, RECT]);
        assert_eq!(r.host.editor_state().ui.property_focus, None);
        assert_eq!(r.host.editor_state().doc.pages, base);
        assert_eq!(r.depths(), 0);

        hit_paint(&mut r, F::StrokeHex);
        r.draft("b53b6a");
        let opacity = r.tab(F::StrokeOpacity);
        assert_eq!(opacity.origin.x - rgb.origin.x, 74.0);
        assert_eq!(opacity.origin.y, rgb.origin.y);
        assert_eq!(r.seeded(), "100");
        let mut expected = start_a.clone();
        expected["stroke"]["fill"][0]["color"] = json!("#B53B6A");
        assert_eq!(r.node(RECT), expected);
        assert_eq!(r.depths(), 1);
        r.capture("one-hex-tab");
        r.draft("40.5");
        let width = r.tab(F::StrokeWidth);
        assert_eq!(r.seeded(), "1");
        expected["stroke"]["fill"][0]["opacity"] = json!(f64::from(0.405_f32));
        assert_eq!(r.node(RECT), expected);
        assert_eq!([TEXT, B, PLAIN, SPARE].map(|id| r.node(id)), unaffected);
        assert_eq!(r.depths(), 2);
        assert!(r.host.apply_escape());
        assert!(r.host.apply_undo());
        assert_eq!(r.depths(), 1);
        expected["stroke"]["fill"][0]
            .as_object_mut()
            .unwrap()
            .remove("opacity");
        assert_eq!(r.node(RECT), expected);
        assert!(r.host.apply_undo());
        assert_eq!(r.depths(), 0);
        assert_eq!(r.host.editor_state().doc.pages, base);

        r.layer("Text", false);
        r.layer("Plain", true);
        no_paint_hits(&mut r);
        hit_stroke_width(&mut r, true);
        assert!(r.host.apply_escape());
        r.capture("partial-strokes");
        r.layer("Text", false);
        r.layer("Outline B", true);
        hit_paint(&mut r, F::StrokeHex);
        r.draft("3466D4");
        r.tab(F::StrokeOpacity);
        r.draft("65");
        assert!(r.host.apply_send());
        assert_eq!(r.depths(), 2);
        assert_eq!(r.selection(), [TEXT, RECT, B]);
        for id in [RECT, B] {
            assert_eq!(
                r.node(id)["stroke"]["fill"][0],
                json!({"type":"solid","color":"#3466D4","opacity":f64::from(0.65_f32)})
            );
        }
        assert_eq!(r.node(RECT)["opacity"], 0.65);
        assert_eq!(r.node(RECT)["stroke"]["thickness"], 1.0);
        assert_eq!(r.node(B)["stroke"]["thickness"], 3.0);
        assert_eq!(
            [TEXT, PLAIN, SPARE].map(|id| r.node(id)),
            [
                unaffected[0].clone(),
                unaffected[2].clone(),
                unaffected[3].clone()
            ]
        );
        r.capture("two-paints-enter");
        let committed = r.host.editor_state().doc.pages.clone();
        let source = r.save("saved");
        r.menu("open file", FileAction::Open);
        r.host
            .install_open_document(
                jian_ops_schema::load_str(&source).unwrap().value,
                op_pen_loader::extract_editor_meta(&source),
                Some("mixed-stroke-paint.op".into()),
            )
            .unwrap();
        assert!(r.selection().is_empty());
        assert_eq!(r.depths(), 0);
        assert_eq!(r.host.editor_state().doc.pages, committed);
        r.capture("opened");
        r.layer("Text", false);
        r.layer("Outline B", true);
        hit_paint(&mut r, F::StrokeHex);
        assert_eq!(r.seeded(), "#3466D4");
        r.tab(F::StrokeOpacity);
        assert_eq!(r.seeded(), "65");
        r.tab(F::StrokeWidth);
        r.tab_after_weight();
        assert_eq!(r.seeded(), "16");
        r.tab(F::LineHeight);
        assert_eq!(r.seeded(), "Auto");
        assert!(r.host.apply_escape());
        assert_eq!(r.depths(), 0);
        r.capture("reopened");
        assert_eq!(
            jian_ops_schema::load_str(&r.save("reopened"))
                .unwrap()
                .value
                .pages,
            committed
        );

        for (tag, prop, val) in [
            ("different-colors", "color", json!("#197252")),
            ("different-opacities", "opacity", json!(0.47)),
            ("locked-target", "locked", json!(true)),
        ] {
            let mut variant: Value = serde_json::from_str(STROKE_FIXTURE).unwrap();
            let b = &mut variant["pages"][0]["children"][0]["children"][2];
            if prop == "locked" {
                b["locked"] = val;
            } else {
                b["stroke"]["fill"][0][prop] = val;
            }
            let mut p = Replay::from_source(size, &variant.to_string(), evidence);
            p.capture("variant-ready");
            p.layer("Text", false);
            p.layer("Outline B", true);
            assert_eq!(p.selection(), [TEXT, RECT, B]);
            no_paint_hits(&mut p);
            if prop != "locked" {
                hit_stroke_width(&mut p, true);
                assert!(p.host.apply_escape());
            }
            assert_eq!(p.depths(), 0);
            p.capture(tag);
        }
        println!(
            "{}",
            json!({"r41":true,"viewport":[size.0,size.1],"dpr":2,"host":"raster Skia",
            "anchors":{"hex":xy(rgb),"opacity":xy(opacity),"width":xy(width)},
            "fontAndLeadingAfterReopen":[16,"Auto"],"selection":r.selection(),"widths":[1,3],
            "layerOpacityRetained":r.node(RECT)["opacity"],"undo":[0,1,2,1,0],"saveAndReopen":true,
            "blockedPaint":["partly styled","different colors","different opacity","locked"]})
        );
    }
}

#[test]
fn real_native_hit_and_key_edit_only_mixed_text_and_reopen_both_widths() {
    op_host_native::bundled_design_fonts::register();
    for size in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut r = Replay::new(size);
        r.capture("ready");
        r.host.apply_workspace_fit(size.0, size.1);
        r.layer("Text", false);
        r.layer("Rectangle", true);
        let original = r.host.editor_state().doc.clone();
        let rect = r.node(RECT);
        let spare = r.node(SPARE);
        let camera = r.host.editor_state().viewport;
        let zoom = geom::status_bar_rect(r.host.editor_state(), size.0, size.1).unwrap();
        let panel = r.panel();
        assert_eq!(panel.origin.x, size.0 - 229.0);
        assert_eq!(panel.size.x, 221.0);
        r.capture("mixed-top");
        let offset = r.scroll(-313.0);
        if size.0 == 820.0 {
            assert!(offset > 0.0);
        }
        r.capture("mixed-scroll");
        r.toggle_panel();
        assert!(r.selection().contains(&TEXT) && r.selection().contains(&RECT));
        assert_eq!(
            geom::status_bar_rect(r.host.editor_state(), size.0, size.1)
                .unwrap()
                .origin
                .x
                - zoom.origin.x,
            229.0
        );
        r.toggle_panel();
        assert_eq!(r.host.editor_state().viewport, camera);
        let pair = r.host.editor_state().selection.clone();
        r.choose_opacity();
        let font = r.tab(F::FontSize);
        r.hit_anchor(font, F::FontSize);
        assert_eq!(r.seeded(), "16");
        r.draft("24");
        let leading = r.tab(F::LineHeight);
        let font_24 = r.node(TEXT);
        assert_eq!(font.origin.x - leading.origin.x, 98.5);
        assert_eq!(r.seeded(), "Auto");
        assert_eq!(font_24["fontSize"], 24.0);
        assert_eq!(font_24["textGrowth"], "auto");
        assert!(font_24.get("width").is_none());
        assert_eq!(r.node(RECT), rect);
        r.capture("mixed-font-tab");
        r.draft("150%");
        assert!(r.host.apply_escape());
        assert_eq!(r.host.editor_state().ui.property_focus, None);
        assert_eq!(r.node(TEXT), font_24);
        assert_eq!(r.host.editor_state().selection, pair);
        assert_eq!(r.depths(), 1);
        assert!(r.host.apply_undo());
        assert_eq!(r.host.editor_state().doc.pages, original.pages);
        assert_eq!(r.depths(), 0);
        assert_eq!(r.host.editor_state().viewport, camera);

        r.layer("Text", false);
        r.layer("Review copy", true);
        let (_, heading) = r.a11y(Role::Group, "3 items");
        assert!(heading.bounds().is_some());
        assert_eq!(r.selection(), [TEXT, RECT, REVIEW]);
        let three = r.host.editor_state().selection.clone();
        r.choose_opacity();
        r.tab(F::FontSize);
        assert!(r.seeded().is_empty());
        r.tab(F::LineHeight);
        assert_eq!(r.seeded(), "Mixed");
        assert!(r.host.apply_send());
        assert_eq!(r.host.editor_state().doc.pages, original.pages);
        assert_eq!(r.depths(), 0);
        r.capture("three-mixed-values");

        r.choose_opacity();
        let range_font = r.tab(F::FontSize);
        r.hit_anchor(range_font, F::FontSize);
        r.draft("22");
        r.tab(F::LineHeight);
        assert_eq!(r.depths(), 1);
        assert_eq!(r.node(TEXT)["fontSize"], 22.0);
        assert_eq!(r.node(REVIEW)["fontSize"], 22.0);
        assert_eq!(r.node(REVIEW)["width"], 92.0);
        assert_eq!(r.node(RECT), rect);
        assert_eq!(r.node(SPARE), spare);
        assert_eq!(r.host.editor_state().selection, three);
        r.draft("150%");
        assert!(r.host.apply_send());
        assert_eq!(r.depths(), 2);
        assert_eq!(r.node(TEXT)["lineHeight"], 1.5);
        assert_eq!(r.node(REVIEW)["lineHeight"], 1.5);
        assert!(r.host.apply_undo());
        assert_eq!(r.depths(), 1);
        assert!(r.node(TEXT).get("lineHeight").is_none());
        assert_eq!(r.node(REVIEW)["lineHeight"], 1.25);
        assert_eq!(r.node(REVIEW)["fontSize"], 22.0);
        assert_eq!(r.node(SPARE), spare);
        r.capture("three-font-enter");
        r.choose_opacity();
        r.tab(F::FontSize);
        let final_leading = r.tab(F::LineHeight);
        r.hit_anchor(final_leading, F::LineHeight);
        r.draft("150%");
        assert!(r.host.apply_send());
        assert_eq!(r.depths(), 2);

        let expected = r.host.editor_state().doc.pages.clone();
        let source = r.save("saved");
        r.menu("open file", FileAction::Open);
        r.host
            .install_open_document(
                jian_ops_schema::load_str(&source).unwrap().value,
                op_pen_loader::extract_editor_meta(&source),
                Some("mixed-inspector.op".into()),
            )
            .unwrap();
        assert!(r.selection().is_empty());
        assert_eq!(r.depths(), 0);
        assert_eq!(r.host.editor_state().doc.pages, expected);
        assert_eq!(r.node(RECT), rect);
        assert_eq!(r.node(SPARE), spare);
        r.capture("after-open");
        r.layer("Text", false);
        r.layer("Review copy", true);
        assert_eq!(r.selection(), [TEXT, RECT, REVIEW]);
        r.choose_opacity();
        r.tab(F::FontSize);
        assert_eq!(r.seeded(), "22");
        r.tab(F::LineHeight);
        assert_eq!(r.seeded(), "150%");
        assert!(r.host.apply_escape());
        r.capture("reopened");
        assert_eq!(r.depths(), 0);
        let reopened = r.save("reopened");
        assert_eq!(
            jian_ops_schema::load_str(&reopened).unwrap().value.pages,
            expected
        );
        println!(
            "{}",
            json!({"viewport":[size.0,size.1],"dpr":2,"host":"raster Skia",
            "panel":[panel.origin.x,panel.origin.y,panel.size.x,panel.size.y],"wheelOffset":offset,
            "unchangedCameraZoom":camera.zoom,"zoomDisplacementOnClose":229,
            "fontAnchor":xy(font),"lineHeightAnchor":xy(leading),"focus":["FontSize","LineHeight",null],
            "pair":["studio-text","studio-rect"],"pairSizes":[16,24,16],"pairUndo":[0,1,0],
            "range":r.selection(),"rangeSizes":[[16,20],[22,22]],"rangeLeadings":[[null,1.25],[1.5,1.5],[null,1.25]],
            "rangeUndo":[0,1,2,1],"publishedFile":r.out.is_some(),"reopened":true,
            "unchanged":[RECT,SPARE,"untouched-r34"]})
        );
    }
}
