//! Real Skia WidgetHost paints, with the original R56 command route and
//! separate R64 Inspector input tests.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::{
    scene_template_catalog::TemplateScene, walkers::find_node, EditorCommand, EditorState, Locale,
    NodeId, PreviewDeviceKind, ThemeMode,
};
use op_editor_ui::widgets::PreviewDeviceSwitcher;
use op_editor_ui::{Point2D, Rect};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use op_preview_core::presentation_host::PresentationHost;
use serde_json::{json, Value};
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo};
use std::{fs, path::PathBuf};

#[path = "open_cap_inspector/replay.rs"]
mod inspector;
#[path = "open_cap_inspector/upstream.rs"]
mod upstream;

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-open-cap-geometry.op");
const TARGETS: [&str; 5] = [
    "r56-path",
    "r56-line",
    "r56-closed",
    "r56-multi",
    "r56-curve",
];

#[derive(Debug, PartialEq, Eq)]
struct Pixels {
    endpoints: Vec<Vec<u8>>,
    probes: Vec<[u8; 5]>,
    controls: Vec<Vec<u8>>,
}

impl Pixels {
    fn assert_cap(&self, cap: [u8; 2]) {
        assert_eq!(self.probes, vec![[cap[0], cap[1], 255, 0, 0]; 4]);
    }

    fn receipt(&self) -> Value {
        json!({
            "probes":self.probes,
            "sum": self.endpoints.iter().map(|s| s.iter().map(|&a| u32::from(a)).sum::<u32>()).collect::<Vec<_>>(),
            "partial": self.endpoints.iter().map(|s| s.iter().filter(|&&a| a!=0&&a!=255).count()).collect::<Vec<_>>(),
        })
    }
}

struct Replay {
    host: WidgetHostNative,
    view: (f32, f32),
    dpr: f32,
    now: u64,
    out: PathBuf,
}

impl Replay {
    fn new(view: (f32, f32), dpr: f32, out: &std::path::Path) -> Self {
        let mut state =
            EditorState::from_document(op_pen_loader::load_canonical(FIXTURE).unwrap().value);
        state.editor_ui.home.hide();
        state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
        state
            .editor_ui
            .set_host_theme_override(Some(ThemeMode::Dark));
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        let mut replay = Self {
            host,
            view,
            dpr,
            now: 1000,
            out: out.to_path_buf(),
        };
        replay.capture(None);
        replay.host.apply_workspace_fit(view.0, view.1);
        replay
    }

    fn capture(&mut self, name: Option<&str>) -> Option<Pixels> {
        let (w, h) = self.view;
        let dpr = self.dpr;
        let (pw, ph) = ((w * dpr) as i32, (h * dpr) as i32);
        let mut surface = surfaces::raster_n32_premul((pw, ph)).unwrap();
        surface.canvas().scale((dpr, dpr));
        let mut backend = NativeBackend::with_dpi(dpr);
        self.now += 370;
        self.host.set_now_ms(self.now);
        self.host.apply_cursor_move(25.0, 8.0);
        self.host.paint(
            &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
            w,
            h,
        );
        let name = name?;
        let info = ImageInfo::new((pw, ph), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut bytes = vec![0_u8; (pw * ph * 4) as usize];
        assert!(surface.read_pixels(&info, &mut bytes, pw as usize * 4, (0, 0)));
        let at = |x, y| {
            assert!(x >= 0 && y >= 0 && x < pw && y < ph);
            let i = ((y * pw + x) * 4) as usize;
            &bytes[i..i + 3]
        };
        let mut marker = (pw, ph, -1, -1);
        for y in (60.0 * dpr) as i32..ph {
            for x in 0..pw {
                if at(x, y) == [231, 32, 173] {
                    marker = (
                        marker.0.min(x),
                        marker.1.min(y),
                        marker.2.max(x),
                        marker.3.max(y),
                    );
                }
            }
        }
        assert!((marker.2 - marker.0 + 1 - (6.0 * dpr) as i32).abs() <= 2);
        assert!((marker.3 - marker.1 + 1 - (6.0 * dpr) as i32).abs() <= 2);
        let origin = Point2D::new(marker.0 as f32 / dpr - 12.0, marker.1 as f32 / dpr - 12.0);
        let box_pixels = |p: Point2D, w: f32, h: f32| {
            let tl = ((origin + p) * dpr).round().as_ivec2();
            let mut out = Vec::new();
            for y in tl.y..tl.y + (h * dpr) as i32 {
                for x in tl.x..tl.x + (w * dpr) as i32 {
                    out.push(255 - at(x, y)[0]);
                }
            }
            out
        };
        let (mut endpoints, mut probes) = (Vec::new(), Vec::new());
        for ([ax, ay], [bx, by]) in [
            ([50.0, 56.0], [192.0, 56.0]),
            ([53.0, 108.0], [158.0, 176.0]),
        ] {
            let (a, b) = (Point2D::new(ax, ay), Point2D::new(bx, by));
            for (p, q) in [(a, b), (b, a)] {
                let u = (p - q).normalize();
                let v = Point2D::new(-u.y, u.x);
                probes.push(
                    [
                        (8.0, 0.0),
                        (10.0, 10.0),
                        (-6.0, 0.0),
                        (-6.0, 14.0),
                        (14.0, 0.0),
                    ]
                    .map(|(t, n)| {
                        let at_point = ((origin + p + u * t + v * n) * dpr).floor().as_ivec2();
                        255 - at(at_point.x, at_point.y)[0]
                    }),
                );
                endpoints.push(box_pixels(p - Point2D::splat(18.0), 36.0, 36.0));
            }
        }
        let controls = [
            [23.0, 207.0, 62.0, 18.0],
            [200.0, 95.0, 38.0, 33.0],
            [200.0, 142.0, 38.0, 33.0],
            [200.0, 188.0, 38.0, 34.0],
        ]
        .map(|[x, y, w, h]| box_pixels(Point2D::new(x, y), w, h))
        .to_vec();
        let png = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        fs::write(
            self.out.join(format!("{w}-{dpr}x-{name}.png")),
            png.as_bytes(),
        )
        .unwrap();
        Some(Pixels {
            endpoints,
            probes,
            controls,
        })
    }

    fn set_cap(&mut self, cap: &str) {
        let commands = TARGETS
            .map(|id| {
                let id = NodeId::new(id);
                let node = find_node(self.host.editor_state().active_children(), &id).unwrap();
                let mut value = serde_json::to_value(node).unwrap();
                value["stroke"]["cap"] = json!(cap);
                EditorCommand::PatchNodeData {
                    node_id: id,
                    patch_json: json!({"stroke":value["stroke"]}).to_string(),
                    page_id: None,
                }
            })
            .into();
        assert!(self
            .host
            .editor_state_mut()
            .apply(EditorCommand::Batch { commands }));
        self.host.mark_editor_state_dirty();
    }

    fn play(&mut self, stage: &str, deck: bool) -> Pixels {
        if deck {
            self.host.editor_state_mut().editor_ui.scenario = Some(TemplateScene::Slides);
            self.host
                .editor_state_mut()
                .set_single_selection(NodeId::new("r56-board"));
        }
        let doc = self.host.editor_state().doc.clone();
        let history = self.host.editor_state().history.past.len();
        assert!(self.host.toggle_preview_with_cached_viewport());
        assert_eq!(self.host.preview_slideshow_active(), deck);
        self.capture(None);
        if deck {
            assert!(self.host.dispatch_play_key("1", false));
        } else {
            let (_, r) = PreviewDeviceSwitcher::segment_rects(Rect::xywh(
                0.0,
                0.0,
                self.view.0,
                self.view.1,
            ))[2];
            let p = r.origin + r.size * 0.5;
            self.host.apply_cursor_move(p.x, p.y);
            assert!(self.host.apply_press(p.x, p.y, self.view.0, self.view.1));
            self.host
                .apply_release_with_viewport(self.view.0, self.view.1);
            assert_eq!(
                self.host.editor_state().editor_ui.preview.device,
                Some(PreviewDeviceKind::Canvas)
            );
        }
        let pixels = self.capture(Some(stage)).unwrap();
        assert!(self.host.apply_escape());
        self.capture(None);
        assert!(!self.host.preview_active());
        if deck {
            assert_eq!(
                self.host.editor_state().selection.set,
                [NodeId::new("r56-board")]
            );
            self.host.editor_state_mut().editor_ui.scenario = None;
            assert!(self.host.apply_escape());
        }
        self.host.apply_workspace_fit(self.view.0, self.view.1);
        assert_eq!(self.host.editor_state().history.past.len(), history);
        assert_eq!(self.host.editor_state().doc, doc);
        pixels
    }

    fn reopen(&mut self) {
        let state = self.host.editor_state();
        let mut doc = state.doc.clone();
        let file = self
            .out
            .join(format!("{}-{}x-saved.op", self.view.0, self.dpr));
        let mut bytes = Vec::new();
        op_pen_loader::write_source_with_current_schema(
            &mut bytes,
            &serde_json::to_string_pretty(&doc).unwrap(),
            op_pen_loader::EditorMeta::from_state(state),
        )
        .unwrap();
        fs::write(&file, bytes).unwrap();
        let source = fs::read_to_string(&file).unwrap();
        let loaded = op_pen_loader::load_canonical(&source).unwrap().value;
        // Save explicitly stamps the current schema. Compare all authored
        // data and allow only that expected format marker to change.
        doc.format_version = loaded.format_version.clone();
        self.host
            .install_open_document(
                loaded,
                op_pen_loader::extract_editor_meta(&source),
                Some("r56-reopened.op".into()),
            )
            .unwrap();
        self.host.apply_workspace_fit(self.view.0, self.view.1);
        assert_eq!(self.host.editor_state().doc, doc);
        assert_eq!(self.host.editor_state().history.past.len(), 0);
    }
}

#[test]
fn explicit_caps_survive_native_pixels_one_style_undo_reopen_and_static_play() {
    let provided = std::env::var_os("OPENPENCIL_R56_SKIA_DIR");
    let out = provided.as_ref().map_or_else(
        || std::env::temp_dir().join(format!("op-r56-skia-{}", std::process::id())),
        PathBuf::from,
    );
    fs::create_dir_all(&out).unwrap();
    for view in [(1298.0, 1029.0), (820.0, 700.0)] {
        for dpr in [1.0, 2.0] {
            let mut r = Replay::new(view, dpr, &out);
            let original = r.host.editor_state().doc.clone();
            let none = r.capture(Some("none")).unwrap();
            none.assert_cap([0, 0]);
            let play_none = r.play("play-none", false);
            play_none.assert_cap([0, 0]);
            r.set_cap("round");
            assert_eq!(r.host.editor_state().history.past.len(), 1);
            let round = r.capture(Some("round")).unwrap();
            round.assert_cap([255, 0]);
            let play_round = r.play("play-round", false);
            play_round.assert_cap([255, 0]);
            assert!(r.host.apply_undo());
            assert_eq!(r.host.editor_state().history.past.len(), 0);
            assert_eq!(r.host.editor_state().doc, original);
            assert_eq!(r.capture(Some("undone")).unwrap(), none);
            r.set_cap("square");
            let square = r.capture(Some("square")).unwrap();
            square.assert_cap([255, 255]);
            assert_eq!(none.controls, round.controls);
            assert_eq!(none.controls, square.controls);
            let play_square = r.play("play-square", false);
            play_square.assert_cap([255, 255]);
            let deck = r.play("deck-square", true);
            deck.assert_cap([255, 255]);
            r.reopen();
            let reopen = r.capture(Some("reopened")).unwrap();
            assert_eq!(reopen, square);
            fs::write(
                out.join(format!("{}-{dpr}x.json", view.0)),
                serde_json::to_vec(&json!({
                    "view":view,"dpr":dpr,"edit":[none.receipt(),round.receipt(),square.receipt()],
                    "canvasPlay":[play_none.receipt(),play_round.receipt(),play_square.receipt()],
                    "deckSquare":deck.receipt(),"history":[0,1,0,1,0],"controlsExact":true,
                    "saveOpenPixelsExact":true,"styleUndoPixelsExact":true,
                }))
                .unwrap(),
            )
            .unwrap();
            println!(
                "{}×{} @{}x Native Skia Cap / canonical style Undo / Save and Play PASS",
                view.0, view.1, dpr
            );
        }
    }
    if provided.is_none() {
        fs::remove_dir_all(out).unwrap();
    }
}
