//! R70 rail geometry at actual selected Scaled Skia host states.
use super::*;
use accesskit::{NodeId as AccessId, Role, TreeUpdate};
use op_editor_ui::widgets::{
    editor_navigation_host::NavigationHost, host_canvas_geometry, PaintCx, PropertyPanel, Widget,
};
use op_editor_ui::{Color, RenderBackend, TextLayout};

const SOURCE: &str =
    include_str!("../../../../docs/testing/fixtures/editor-open-stroke-upstream.op");

// Supplemental logical paint trace. It records the same shared widget on
// the live host snapshot, not the pixels used for the Skia screenshot.
#[derive(Default)]
struct RailTrace {
    rules: Vec<f32>,
    text: Vec<(String, [f32; 2])>,
}

impl RenderBackend for RailTrace {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, r: Rect, _: Color) {
        if r.size.x >= 200.0 && r.size.y == 1.0 {
            self.rules.push(r.origin.y);
        }
    }
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, text: &TextLayout, origin: Point2D) {
        if let Some(run) = text.runs().first() {
            self.text.push((run.content.clone(), [origin.x, origin.y]));
        }
    }
    fn clip_rect(&mut self, _: Rect) {}
    fn stroke_line(&mut self, a: Point2D, b: Point2D, _: Color, width: f32) {
        if a.y == b.y && (b.x - a.x).abs() >= 200.0 && width == 1.0 {
            self.rules.push(a.y);
        }
    }
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _: Point2D) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        2.0
    }
}

struct RailCapture {
    host: WidgetHostNative,
    view: (f32, f32),
    now: u64,
    out: PathBuf,
}

impl RailCapture {
    fn new(view: (f32, f32), source: &str, out: PathBuf) -> Self {
        let mut state =
            EditorState::from_document(op_pen_loader::load_canonical(source).unwrap().value);
        state.editor_ui.home.hide();
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        let ui = &mut host.editor_state_mut().editor_ui;
        ui.set_host_locale_override(Some(Locale::EnUs));
        ui.set_host_theme_override(Some(ThemeMode::Dark));
        ui.reduced_motion = true;
        let mut r = Self {
            host,
            view,
            now: 1000,
            out,
        };
        r.capture("ready");
        r
    }

    fn tree(&mut self) -> TreeUpdate {
        self.host
            .accessibility_tree_update(self.view.0, self.view.1)
    }

    fn click(&mut self, predicate: impl Fn(AccessId, &accesskit::Node) -> bool) {
        let r = self
            .tree()
            .nodes
            .into_iter()
            .find(|(id, node)| predicate(*id, node))
            .and_then(|(_, node)| node.bounds())
            .expect("visible trusted hit target");
        let (x, y) = (((r.x0 + r.x1) / 2.0) as f32, ((r.y0 + r.y1) / 2.0) as f32);
        self.host.apply_cursor_move(x, y);
        assert!(self.host.apply_press(x, y, self.view.0, self.view.1));
        self.host
            .apply_release_with_viewport(self.view.0, self.view.1);
    }

    fn wheel(&mut self, delta: f32) {
        let (w, h) = self.view;
        let r = host_canvas_geometry::property_panel_rect(self.host.editor_state(), w, h);
        assert!(self.host.apply_wheel(
            r.origin.x + 100.0,
            (h - 65.0).min(r.origin.y + r.size.y - 25.0),
            delta,
            w,
            h
        ));
    }

    fn capture(&mut self, tag: &str) -> Value {
        let (w, h) = self.view;
        let mut surface =
            surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
        surface.canvas().scale((2.0, 2.0));
        let mut backend = NativeBackend::with_dpi(2.0);
        self.now += 180;
        self.host.set_now_ms(self.now);
        self.host.apply_cursor_move(w * 0.5, 4.0);
        self.host.paint(
            &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
            w,
            h,
        );
        let png = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        fs::write(self.out.join(format!("{w}-{tag}.png")), png.as_bytes()).unwrap();
        let tree = self.tree();
        let panel_box = |id| {
            tree.nodes
                .iter()
                .find(|(key, _)| *key == AccessId(id))
                .and_then(|(_, n)| n.bounds())
                .map(|r| [r.x0, r.y0, r.x1, r.y1])
        };
        let panel = panel_box(2000);
        let (state, scene) = self.host.navigation_cached_scene();
        let mut trace = RailTrace::default();
        let content = if panel.is_some() {
            let widget =
                PropertyPanel::for_selection_at_with_scene(state, scene, self.now).unwrap();
            let r = host_canvas_geometry::property_panel_rect(state, w, h);
            widget.paint(
                &mut PaintCx {
                    backend: &mut trace,
                },
                r,
            );
            Some(widget.content_height(r))
        } else {
            None
        };
        json!({
            "panel":panel,"cap":panel_box(2025),"rules":trace.rules,"text":trace.text,
            "scroll":state.editor_ui.property_panel_scroll.offset,"content":content,
            "selection":state.selection.anchor.as_str()
        })
    }
}

#[test]
fn record_selected_open_folded_reopened_and_scrolled_stroke_rails() {
    // Region replay emits PNGs only when an evidence directory is requested.
    let Some(out) = std::env::var_os("OPENPENCIL_R70_PANEL_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&out).unwrap();
    #[cfg(feature = "bundled-design-fonts")]
    op_host_native::bundled_design_fonts::register();
    for view in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut r = RailCapture::new(view, SOURCE, out.clone());
        let mut results = json!({});
        for (kind, label, id) in [
            ("path", "Open Horizontal", "r56-path"),
            ("line", "Open Diagonal", "r56-line"),
            ("rect", "Filled Rectangle", "r70-rect"),
        ] {
            r.click(|_, n| n.role() == Role::TreeItem && n.label() == Some(label));
            r.wheel(1800.0);
            let open = r.capture(&format!("{kind}-open"));
            assert_eq!(open["selection"], id);
            let clipped = kind == "path"
                && view.1 <= 700.0
                && r.tree().nodes.iter().any(|(id, _)| *id == AccessId(2030));
            assert_eq!(open["cap"].is_null(), kind == "rect" || clipped);
            r.wheel(if view.1 <= 700.0 { -180.0 } else { -76.0 });
            let scrolled = r.capture(&format!("{kind}-scrolled"));
            if clipped {
                assert!(!scrolled["cap"].is_null());
            }
            assert_eq!(scrolled["selection"], id);
            r.wheel(1800.0);
            r.click(|key, _| key == AccessId(2010));
            let folded = r.capture(&format!("{kind}-folded"));
            assert!(folded["panel"].is_null());
            assert_eq!(folded["selection"], id);
            r.click(|key, _| key == AccessId(2010));
            let reopened = r.capture(&format!("{kind}-reopened"));
            assert_eq!(open, reopened);
            results[kind] =
                json!({"open":open,"scrolled":scrolled,"folded":folded,"reopened":reopened});
        }
        fs::write(
            out.join(format!("{}-sections.json", view.0)),
            serde_json::to_vec_pretty(&results).unwrap(),
        )
        .unwrap();
    }
}

#[path = "alignment.rs"]
mod alignment;
#[path = "appearance.rs"]
mod appearance;
#[path = "context.rs"]
mod context;
