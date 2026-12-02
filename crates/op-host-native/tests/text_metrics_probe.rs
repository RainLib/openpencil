//! R25 evidence from the native widget host and its real Skia canvas.
#![cfg(all(
    feature = "gl-host",
    feature = "bundled-design-fonts",
    not(target_os = "windows")
))]

use accesskit::Role;
use jian_core::layout::measure::{
    EstimateBackend, FontStyleKind, MeasureBackend, MeasureRequest, StyledRun,
};
use jian_ops_schema::node::{FontWeight, PenNode, TextContent};
use op_editor_core::{EditorState, Locale, NodeId, PropertyFocus, ThemeMode, Viewport};
use op_editor_ui::widgets::{
    host_canvas_geometry as geometry, CanvasViewport, PaintCx, PropertyPanel, Widget,
};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend, TextBaselineRequest, TextLayout};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::{json, Value};
use skia_safe::textlayout::{FontCollection, ParagraphBuilder, ParagraphStyle, TextStyle};
use skia_safe::{Font, FontMgr, Typeface};

const FONT: &[u8] = include_bytes!("../assets/Roboto-Regular.ttf");
const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-text-sizing.op");
const W: f32 = 1298.0;
const H: f32 = 1029.0;
const TEXT: &str = "Studio notes";

fn save(surface: &mut skia_safe::Surface, name: &str) {
    if let Some(dir) = std::env::var_os("OPENPENCIL_R25_SKIA_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = surface
            .image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{name}.png")), png.as_bytes()).unwrap();
    }
}

fn click(host: &mut WidgetHostNative, p: Point2D, now: u64) {
    host.set_now_ms(now);
    host.apply_cursor_move(p.x, p.y);
    assert!(host.apply_press(p.x, p.y, W, H));
    host.apply_release_with_viewport(W, H);
}

fn typeface(tf: &Typeface) -> Value {
    json!({"family":tf.family_name(),"postScript":tf.post_script_name(),"weight":*tf.font_style().weight()})
}

// A second paint of the very same shared design canvas, not another line
// layout. Forward every primitive used by the fixture to real Skia. This
// records the baseline before Skia rasterizes the line at that position.
struct Trace<'a> {
    frame: NativeFrameBackend<'a>,
    lines: Vec<Value>,
    resolver: jian_skia::FontResolver,
}

macro_rules! forward {
    ($($name:ident($($k:ident : $t:ty),*);)*) => {
        $(fn $name(&mut self,$($k:$t),*) {self.frame.$name($($k),*);})*
    };
}

impl RenderBackend for Trace<'_> {
    forward! {
        begin_frame(); end_frame(); fill_rect(r:Rect,c:Color); stroke_rect(r:Rect,c:Color,w:f32);
        clip_rect(r:Rect); stroke_line(a:Point2D,b:Point2D,c:Color,w:f32);
        fill_round_rect(r:Rect,radius:f32,c:Color); stroke_round_rect(r:Rect,radius:f32,c:Color,w:f32);
        stroke_svg_path(path:&str,origin:Point2D,size:f32,c:Color,w:f32); save(); restore();
        translate(o:Point2D); scale(o:Point2D,p:Point2D); resize(w:u32,h:u32);
    }

    fn dpi_scale(&self) -> f32 {
        self.frame.dpi_scale()
    }

    fn draw_text(&mut self, layout: &TextLayout, at: Point2D) {
        self.frame.draw_text(layout, at);
        for run in layout.runs().iter().filter(|run| {
            TEXT.contains(&run.content) && !run.content.is_empty() && run.font_size == 16.0
        }) {
            let fonts: Vec<_> = self.resolver.segment_text(&run.content,Some(&run.font_family),run.font_weight,false)
                .into_iter().map(|seg| {
                    let font=Font::new(&seg.typeface,run.font_size);
                    let (_,m)=font.metrics();
                    let glyphs:Vec<_>=seg.text.chars().map(|c|seg.typeface.unichar_to_glyph(c as i32)).collect();
                    let adv: Vec<_>=seg.text.chars().map(|c|font.measure_str(c.to_string(),None).0).collect();
                    json!({"text":seg.text,"face":typeface(&seg.typeface),"glyphIds":glyphs,"advances":adv,
                        "metrics":{"ascent":m.ascent,"descent":m.descent,"leading":m.leading},"syntheticBold":seg.synthetic_bold})
                }).collect();
            self.lines.push(json!({"text":run.content,"requestedFamily":run.font_family,"size":run.font_size,
                "weight":run.font_weight,"origin":[at.x,at.y],"fonts":fonts,
                "advance":self.frame.measure_text_family_styled(&run.content,run.font_size,&run.font_family,run.font_weight,false)}));
        }
    }

    fn text_ascent_family(&mut self, size: f32, family: &str, weight: u16) -> f32 {
        self.frame.text_ascent_family(size, family, weight)
    }

    fn text_first_baseline(&mut self, request: &TextBaselineRequest<'_>) -> f32 {
        self.frame.text_first_baseline(request)
    }

    fn measure_text_family_styled(
        &mut self,
        text: &str,
        size: f32,
        family: &str,
        weight: u16,
        italic: bool,
    ) -> f32 {
        self.frame
            .measure_text_family_styled(text, size, family, weight, italic)
    }
}

fn paragraph_receipt(family: Option<&str>, width: f32, line_height: f32) -> Value {
    let shaper = jian_skia::SkiaMeasure::new();
    let runs = [StyledRun {
        text: TEXT,
        font_family: family,
        font_size: 16.0,
        font_weight: 400,
        font_style: FontStyleKind::Normal,
        letter_spacing: 0.0,
    }];
    let request = MeasureRequest {
        runs: &runs,
        line_height,
        max_width: Some(width),
    };
    let result = shaper.measure(&request);
    let estimate = EstimateBackend.measure(&request);
    // Recreate the same Skia Paragraph request only to expose line
    // boundaries and actual font info that MeasureResult does not expose.
    let resolver = jian_skia::FontResolver::new(FontMgr::default());
    let mut fc = FontCollection::new();
    fc.set_default_font_manager(resolver.ordered_font_manager(), Some("Roboto"));
    if let Some(provider) = jian_skia::bundled_fonts::asset_provider() {
        fc.set_asset_font_manager(Some(provider.into()));
    }
    let mut style = TextStyle::new();
    style.set_font_size(16.0);
    if let Some(family) = family {
        let fonts = resolver.font_families_for_shaping(Some(family));
        let names = fonts.iter().map(String::as_str).collect::<Vec<_>>();
        if !names.is_empty() {
            style.set_font_families(&names);
        }
    }
    if line_height > 0.0 {
        style.set_height(line_height);
        style.set_height_override(true);
        style.set_half_leading(true);
    }
    let mut builder = ParagraphBuilder::new(&ParagraphStyle::new(), fc);
    builder.push_style(&style);
    builder.add_text(TEXT);
    let mut p = builder.build();
    p.layout(width);
    let lines = p
        .get_line_metrics()
        .into_iter()
        .map(|l| {
            let font = p.get_font_at(l.start_index);
            json!({"text":&TEXT[l.start_index..l.end_excluding_whitespaces],"start":l.start_index,
            "end":l.end_index,"baseline":l.baseline,"ascent":l.ascent,"descent":l.descent,
            "cumulativeHeight":l.height,"advance":l.width,"face":typeface(&font.typeface())})
        })
        .collect::<Vec<_>>();
    json!({"request":{"family":family,"lineHeight":line_height,"w":width,"size":16,"weight":400},
        "result":{"w":result.width,"h":result.height,"lines":result.line_count,"firstBaseline":result.baseline},
        "estimateBackend":{"w":estimate.width,"h":estimate.height,"lines":estimate.line_count,"firstBaseline":estimate.baseline},
        "paragraphLines":lines})
}

fn run(case: &str, explicit: bool, authored_height: bool, width: u32) -> Value {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
    state.editor_ui.home.hide();
    if let Some(PenNode::Text(node)) = op_editor_core::walkers::find_node_mut(
        state.active_children_mut(),
        &NodeId::new("measure-text"),
    ) {
        assert!(matches!(&node.content,TextContent::Plain(s) if s==TEXT));
        if explicit {
            node.font_family = Some("Roboto".into());
            node.font_weight = Some(FontWeight::Keyword("400".into()));
        }
        if authored_height {
            node.line_height = Some(1.5);
        }
    } else {
        panic!("R21 fixture has a plain Text");
    }
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    host.editor_state_mut()
        .editor_ui
        .set_host_locale_override(Some(Locale::EnUs));
    host.editor_state_mut()
        .editor_ui
        .set_host_theme_override(Some(ThemeMode::Dark));
    let mut skia = NativeBackend::with_dpi(2.0);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((2.0 * W) as i32, (2.0 * H) as i32)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    host.paint(
        &mut NativeFrameBackend::new(&mut skia, surface.canvas()),
        W,
        H,
    );
    host.apply_workspace_fit(W, H);
    let tree = host.accessibility_tree_update(W, H);
    let row = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::TreeItem && n.label() == Some("Text"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    click(
        &mut host,
        Point2D::new(
            ((row.x0 + row.x1) / 2.0) as f32,
            ((row.y0 + row.y1) / 2.0) as f32,
        ),
        1000,
    );
    let rail = geometry::property_panel_rect(host.editor_state(), W, H);
    click(&mut host, rail.origin + Point2D::new(111.5, 394.0), 1400);
    click(&mut host, rail.origin + Point2D::new(67.0, 326.0), 1900);
    assert_eq!(
        host.editor_state().ui.property_focus,
        Some(PropertyFocus::SizeW)
    );
    assert!(host.apply_select_all());
    for digit in width.to_string().chars() {
        assert!(host.apply_text(digit));
    }
    assert!(host.apply_send());
    host.set_now_ms(2500);
    host.paint(
        &mut NativeFrameBackend::new(&mut skia, surface.canvas()),
        W,
        H,
    );
    save(&mut surface, case);
    let scene = host.layout_scene().clone();
    let node = scene.active_page().unwrap().find("measure-text").unwrap();
    assert!(node.text_wrap && (node.bounds.size.x - width as f32).abs() < 0.01);
    let Some(auto_node @ PenNode::Text(text)) = host.editor_state().selected_node() else {
        panic!("selected R21 node")
    };
    assert!(text.height.is_none());
    let auto = serde_json::to_value(auto_node).unwrap();
    let measure = paragraph_receipt(
        text.font_family.as_deref(),
        node.bounds.size.x,
        node.line_height,
    );
    let panel = PropertyPanel::for_selection_with_scene(host.editor_state(), &scene).unwrap();
    // Keep the raw painted line coordinates in doc space. The real shell
    // image above uses the fit camera; this supplementary pass removes it.
    let mut identity = host.editor_state().clone();
    identity.viewport = Viewport::IDENTITY;
    let mut replay = skia_safe::surfaces::raster_n32_premul((1298, 1029)).unwrap();
    let fonts = FontMgr::default();
    let fallback = fonts.new_from_data(FONT, None).unwrap();
    let mut trace = Trace {
        frame: NativeFrameBackend::new(&mut skia, replay.canvas()),
        lines: vec![],
        resolver: jian_skia::FontResolver::with_default_typeface(fonts, Some(fallback)),
    };
    let canvas = CanvasViewport::from_editor(&identity, &scene);
    canvas.paint(
        &mut PaintCx {
            backend: &mut trace,
        },
        Rect::xywh(0.0, 0.0, W, H),
    );
    let painted: Vec<_> = trace
        .lines
        .iter()
        .map(|line| line["text"].as_str().unwrap().trim_end())
        .collect();
    assert_eq!(
        painted,
        if width == 72 {
            vec!["Studio", "notes"]
        } else {
            vec![TEXT]
        }
    );
    let lines = std::mem::take(&mut trace.lines);
    drop(trace);
    // Fixed size must author the measured height and undo to the same
    // real auto layout. No independent probe rect writes into the document.
    let before = host.editor_state().history.past.len();
    click(&mut host, rail.origin + Point2D::new(175.0, 394.0), 3000);
    let fixed = serde_json::to_value(host.editor_state().selected_node().unwrap()).unwrap();
    assert_eq!(fixed["height"], f64::from(node.bounds.size.y));
    if std::env::var_os("OPENPENCIL_R25_VERIFY").is_some() {
        let pitch = 16.0 * if authored_height { 1.5 } else { 1.2 };
        assert_eq!(node.bounds.size.y, (lines.len() as f32 * pitch).round());
        for pair in lines.windows(2) {
            let observed =
                pair[1]["origin"][1].as_f64().unwrap() - pair[0]["origin"][1].as_f64().unwrap();
            assert!((observed - f64::from(pitch)).abs() < 0.01);
        }
    }
    assert_eq!(host.editor_state().history.past.len(), before + 1);
    assert!(host.apply_undo());
    let after = host
        .layout_scene()
        .active_page()
        .unwrap()
        .find("measure-text")
        .unwrap()
        .bounds;
    assert_eq!(after, node.bounds);
    assert_eq!(
        serde_json::to_value(host.editor_state().selected_node().unwrap()).unwrap(),
        auto
    );
    save(&mut replay, &format!("{case}-canvas-pass"));
    json!({"case":case,"viewport":[W,H],"dpr":2,"fontGeneration":jian_skia::font_generation(),"paragraphProbe":measure,
        "paintLines":lines,"sceneFamily":node.font_family,"paintHeightFallback":node.line_height,
        "bounds":[node.bounds.origin.x,node.bounds.origin.y,node.bounds.size.x,node.bounds.size.y],
        "inspector":[panel.snapshot.width,panel.snapshot.height],"frozenHeight":fixed["height"],
        "undoDepth":[before,before+1,before],"undoRestored":auto})
}

#[test]
fn r25_native_wrapping_receipts() {
    // Only test in this executable. Never attach to the user's system font
    // import store or register the forced face in a shared test process.
    assert_eq!(jian_skia::font_generation(), 0);
    println!("{}", run("default-standalone", false, false, 72));
    op_host_native::bundled_design_fonts::register();
    println!("{}", run("default-desktop-bundles", false, false, 72));
    jian_skia::register_imported_font(FONT.to_vec()).unwrap();
    println!("{}", run("same-roboto-auto", true, false, 72));
    println!("{}", run("same-roboto-explicit-150", true, true, 72));
    println!("{}", run("same-roboto-fit-92", true, false, 92));
}
