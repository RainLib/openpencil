//! R34 through the actual native host and Skia raster. No OS window or input driver.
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

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-mixed-inspector.op");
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
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
        state.editor_ui.home.hide();
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        let chrome = &mut host.editor_state_mut().editor_ui;
        chrome.set_host_locale_override(Some(Locale::EnUs));
        chrome.set_host_theme_override(Some(ThemeMode::Dark));
        let out = std::env::var_os("OPENPENCIL_R34_SKIA_DIR").map(PathBuf::from);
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
        let rect = chrome::inspector_button(self.host.editor_state(), self.size.0).unwrap();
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
