//! Real native WidgetHost + raster Skia, not an OS window/input driver.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use accesskit::{Node, Role};
use jian_ops_schema::node::PenNode;
use op_editor_core::{
    editor_ui_state::FileAction, walkers::find_node, EditorState, Locale, NodeId, ThemeMode,
};
use op_editor_ui::widgets::{
    editor_navigation::ZOOM_TRIGGER_ID, file_menu::FILE_MENU_TRIGGER_ID, host_canvas_geometry,
    PreviewDeviceSwitcher, PropertyPanel,
};
use op_editor_ui::{Point2D, Rect};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::{json, Value};
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo};
use std::{fs, path::PathBuf, time::SystemTime};

const SOURCE: &str = include_str!("../../../docs/testing/fixtures/editor-stroke-join-geometry.op");
const RECT: &str = "r50-join";
const TEXT: &str = "r50-text";

struct Replay {
    host: WidgetHostNative,
    view: (f32, f32),
    dpr: f32,
    now: u64,
    out: Option<PathBuf>,
}

struct PixelSample {
    origin: (f32, f32),
    primary: Vec<u8>,
    legacy: Vec<u8>,
    probes: [u8; 4],
    interior: [u8; 3],
}

impl PixelSample {
    fn receipt(&self) -> Value {
        json!({"origin":self.origin,"probes":self.probes,"interior":self.interior,
            "sum":self.primary.iter().map(|&p|u32::from(p)).sum::<u32>(),
            "partial":self.primary.iter().filter(|&&p|p>0&&p<255).count(),
            "primary":self.primary,"legacy":self.legacy})
    }
}

impl Replay {
    fn new(view: (f32, f32), dpr: f32) -> Self {
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(SOURCE).unwrap().value);
        state.editor_ui.home.hide();
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        let chrome = &mut host.editor_state_mut().editor_ui;
        chrome.set_host_locale_override(Some(Locale::EnUs));
        chrome.set_host_theme_override(Some(ThemeMode::Dark));
        let out = std::env::var_os("OPENPENCIL_R50_SKIA_DIR").map(PathBuf::from);
        if let Some(out) = &out {
            fs::create_dir_all(out).unwrap();
        }
        Self {
            host,
            view,
            dpr,
            now: 1000,
            out,
        }
    }

    fn capture(&mut self, name: &str, zoom: f32) -> PixelSample {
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
        if name.is_empty() {
            return PixelSample {
                origin: (0.0, 0.0),
                primary: Vec::new(),
                legacy: Vec::new(),
                probes: [0; 4],
                interior: [0; 3],
            };
        }
        assert!(self.host.preview_active() || self.host.editor_state().selection.is_empty());
        assert_eq!(self.host.editor_state().viewport.zoom, zoom);
        let info = ImageInfo::new((pw, ph), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut pixels = vec![0; (pw * ph * 4) as usize];
        assert!(surface.read_pixels(&info, &mut pixels, pw as usize * 4, (0, 0)));
        let at = |x, y| {
            let i = ((y * pw + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let (mut mark_x, mut mark_y, mut max_x, mut max_y) = (pw, ph, 0, 0);
        let scan_x = if self.host.preview_active() {
            0.0
        } else {
            390.0
        };
        for y in (70.0 * dpr) as i32..ph {
            for x in (scan_x * dpr) as i32..pw {
                if at(x, y) == [231, 32, 173] {
                    mark_x = mark_x.min(x);
                    mark_y = mark_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(
            (max_x - mark_x + 1 - (6.0 * dpr * zoom) as i32).abs() <= 2,
            "real canvas scale, x"
        );
        assert!(
            (max_y - mark_y + 1 - (6.0 * dpr * zoom) as i32).abs() <= 2,
            "real canvas scale, y"
        );
        let origin = (
            mark_x as f32 / dpr - 12.0 * zoom,
            mark_y as f32 / dpr - 12.0 * zoom,
        );
        let region = |x: f32, y: f32, size: f32| {
            let x0 = ((origin.0 + x * zoom) * dpr).round() as i32;
            let y0 = ((origin.1 + y * zoom) * dpr).round() as i32;
            let n = (size * dpr * zoom).round() as i32;
            assert!(x0 >= 0 && y0 >= 0 && x0 + n <= pw && y0 + n <= ph);
            let mut rows = Vec::new();
            for i in y0..y0 + n {
                for j in x0..x0 + n {
                    rows.push(255 - at(j, i)[0]);
                }
            }
            rows
        };
        let probes = [13.5, 11.5, 7.5, 2.0].map(|v| {
            let x = ((origin.0 + (42.0 - v) * zoom) * dpr).floor() as i32;
            let y = ((origin.1 + (58.0 - v) * zoom) * dpr).floor() as i32;
            255 - at(x, y)[0]
        });
        if let Some(out) = &self.out {
            let png = surface
                .image_snapshot()
                .encode(None, EncodedImageFormat::PNG, 100)
                .unwrap();
            fs::write(out.join(format!("{w}-{dpr}x-{name}.png")), png.as_bytes()).unwrap();
        }
        PixelSample {
            origin,
            primary: region(28.0, 44.0, 14.0),
            legacy: region(140.0, 177.0, 8.0),
            probes,
            interior: at(
                ((origin.0 + 100.0 * zoom) * dpr).floor() as i32,
                ((origin.1 + 103.0 * zoom) * dpr).floor() as i32,
            ),
        }
    }

    fn play_canvas(&mut self, name: &str, edit: &PixelSample) -> Value {
        let original = self.host.editor_state().doc.clone();
        let depth = self.depth();
        // Same host entry invoked by the desktop Mod+Enter dispatcher.
        assert!(self.host.toggle_preview_with_cached_viewport());
        assert!(self.host.preview_active());
        self.capture("", 1.0); // Settle the inferred device frame first.
        let canvas = Rect::xywh(0.0, 0.0, self.view.0, self.view.1);
        let (_, segment) = PreviewDeviceSwitcher::segment_rects(canvas)[2];
        let center = segment.origin + segment.size * 0.5;
        self.click_at(center.x, center.y);
        assert_eq!(
            self.host.editor_state().editor_ui.preview.device,
            Some(op_editor_core::PreviewDeviceKind::Canvas)
        );
        let play = self.capture(name, 1.0);
        assert_eq!(play.probes, edit.probes);
        assert_eq!(play.interior, [204; 3]);
        assert!(self.host.apply_escape());
        self.capture("", 1.0);
        assert!(!self.host.preview_active());
        assert_eq!(self.host.editor_state().doc, original);
        assert_eq!(self.depth(), depth);
        play.receipt()
    }

    fn play_deck(&mut self, edit: &PixelSample) -> Value {
        use op_editor_core::scene_template_catalog::TemplateScene;
        use op_preview_core::presentation_host::PresentationHost;

        let state = self.host.editor_state_mut();
        state.editor_ui.scenario = Some(TemplateScene::Slides);
        state.set_single_selection(NodeId::new("r50-board"));
        let selection = state.selection.clone();
        let original = state.doc.clone();
        assert!(self.host.toggle_preview_with_cached_viewport());
        assert!(self.host.preview_slideshow_active());
        self.capture("", 1.0);
        assert!(self.host.dispatch_play_key("1", false));
        self.capture("", 1.0);
        // Suppress only selection sampling assertions in the full-screen
        // preview; the selected board is preserved in editor state.
        let play = self.capture("play-deck-bevel", 1.0);
        assert_eq!(play.probes, edit.probes);
        assert_eq!(play.interior, [204; 3]);
        assert!(self.host.apply_escape());
        self.capture("", 1.0);
        assert!(!self.host.preview_active());
        assert_eq!(self.host.editor_state().selection, selection);
        assert_eq!(self.host.editor_state().doc, original);
        assert_eq!(self.depth(), 0);
        self.host.editor_state_mut().editor_ui.scenario = None;
        self.clear();
        self.host.apply_workspace_fit(self.view.0, self.view.1);
        play.receipt()
    }

    fn access(&mut self, role: Role, label: &str) -> Option<(u64, Node)> {
        self.host
            .accessibility_tree_update(self.view.0, self.view.1)
            .nodes
            .into_iter()
            .find(|(_, n)| n.role() == role && n.label().is_some_and(|x| x == label))
            .map(|(id, n)| (id.0, n))
    }

    fn click(&mut self, node: &Node) {
        let bounds = node.bounds().unwrap();
        let (x, y) = (
            ((bounds.x0 + bounds.x1) * 0.5) as f32,
            ((bounds.y0 + bounds.y1) * 0.5) as f32,
        );
        self.click_at(x, y);
    }

    fn click_at(&mut self, x: f32, y: f32) {
        self.now += 150;
        self.host.set_now_ms(self.now);
        self.host.apply_cursor_move(x, y);
        assert!(self.host.apply_press(x, y, self.view.0, self.view.1));
        self.host
            .apply_release_with_viewport(self.view.0, self.view.1);
    }

    fn click_named(&mut self, role: Role, label: &str) {
        let (_, node) = self
            .access(role, label)
            .unwrap_or_else(|| panic!("missing {role:?}: {label}"));
        self.click(&node);
    }

    fn edit(&mut self, choice: &str) {
        self.click_named(Role::TreeItem, "Text");
        self.host.set_modifier_shift(true);
        self.click_named(Role::TreeItem, "Centered Join");
        self.host.set_modifier_shift(false);
        let selection = self.host.editor_state().selection.clone();
        assert_eq!(selection.set, [NodeId::new(TEXT), NodeId::new(RECT)]);
        if self.access(Role::ComboBox, "Join").is_none() {
            let (w, h) = self.view;
            let state = self.host.editor_state();
            let pane = host_canvas_geometry::property_panel_rect(state, w, h);
            let at = pane.origin + Point2D::new(134.0, 614.0);
            let panel = PropertyPanel::for_selection(state).unwrap();
            assert_eq!(
                panel.hit_test(pane, at),
                Some(op_editor_core::PropertyFocus::StrokeWidth)
            );
            self.click_at(at.x, at.y);
            assert!(self.host.apply_workspace_property_tab(false));
        }
        self.click_named(Role::ComboBox, "Join");
        self.click_named(Role::ListBoxOption, choice);
        assert_eq!(
            self.access(Role::ComboBox, "Join").unwrap().1.value(),
            Some(choice)
        );
        assert_eq!(self.host.editor_state().selection, selection);
        self.clear();
    }

    fn clear(&mut self) {
        if !self.host.editor_state().selection.is_empty() {
            assert!(self.host.apply_escape());
        }
        assert!(self.host.editor_state().selection.is_empty());
    }

    fn depth(&self) -> usize {
        self.host.editor_state().history.past.len()
    }

    fn join(&self) -> String {
        let n = find_node(
            self.host.editor_state().active_children(),
            &NodeId::new(RECT),
        )
        .unwrap();
        serde_json::to_value(n).unwrap()["stroke"]["join"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn menu(&mut self, label: &str, action: FileAction) {
        assert!(self.host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
        let tree = self
            .host
            .accessibility_tree_update(self.view.0, self.view.1);
        let (node, _) = tree
            .nodes
            .iter()
            .find(|(_, n)| {
                n.role() == Role::MenuItem
                    && n.label()
                        .is_some_and(|s| s.to_ascii_lowercase().starts_with(label))
            })
            .unwrap();
        assert!(self.host.apply_a11y_action(node.0, false));
        assert_eq!(
            self.host
                .editor_state_mut()
                .editor_ui
                .pending_file_action
                .take(),
            Some(action)
        );
    }

    fn reopen(&mut self) {
        self.menu("save", FileAction::Save);
        let state = self.host.editor_state();
        let mut bytes = Vec::new();
        op_pen_loader::write_source_with_current_schema(
            &mut bytes,
            &serde_json::to_string_pretty(&state.doc).unwrap(),
            op_pen_loader::EditorMeta::from_state(state),
        )
        .unwrap();
        let file = if let Some(out) = &self.out {
            out.join(format!("{}-{}x-saved.op", self.view.0, self.dpr))
        } else {
            let nonce = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            std::env::temp_dir().join(format!("op-r50-{}-{nonce}.op", std::process::id()))
        };
        fs::write(&file, bytes).unwrap();
        let source = fs::read_to_string(&file).unwrap();
        if self.out.is_none() {
            fs::remove_file(&file).unwrap();
        }
        let expect = self.host.editor_state().doc.pages.clone();
        self.menu("open file", FileAction::Open);
        self.host
            .install_open_document(
                jian_ops_schema::load_str(&source).unwrap().value,
                op_pen_loader::extract_editor_meta(&source),
                Some("stroke-geometry.op".into()),
            )
            .unwrap();
        assert_eq!(self.host.editor_state().doc.pages, expect);
        assert_eq!(self.depth(), 0);
        self.host.apply_workspace_fit(self.view.0, self.view.1);
    }
}

#[test]
fn centered_join_edit_undo_and_reopen_change_real_pixels_at_both_widths_and_dprs() {
    #[cfg(feature = "bundled-design-fonts")]
    op_host_native::bundled_design_fonts::register();
    for view in [(1298.0, 1029.0), (820.0, 700.0)] {
        for dpr in [1.0, 2.0] {
            let mut r = Replay::new(view, dpr);
            r.capture("", 1.0); // Initialize host geometry for the real Fit action.
            r.host.apply_workspace_fit(view.0, view.1);
            let original = r.host.editor_state().doc.clone();
            let m = r.capture("miter", 1.0);
            assert_eq!(m.probes, [0, 255, 255, 255]);
            let play_miter = r.play_canvas("play-miter", &m);
            r.edit("Round");
            assert_eq!(r.join(), "round");
            assert_eq!(r.depth(), 1);
            let round = r.capture("round", 1.0);
            assert_eq!(round.probes, [0, 0, 255, 255]);
            let play_round = r.play_canvas("play-round", &round);
            assert!(r.host.apply_undo());
            r.clear();
            let undone = r.capture("undone", 1.0);
            assert_eq!(r.depth(), 0);
            assert_eq!(r.host.editor_state().doc, original);
            assert_eq!(undone.primary, m.primary);
            r.edit("Bevel");
            assert_eq!(r.join(), "bevel");
            assert_eq!(r.depth(), 1);
            let bevel = r.capture("bevel", 1.0);
            assert_eq!(bevel.probes, [0, 0, 0, 255]);
            let play_bevel = r.play_canvas("play-bevel", &bevel);
            assert!(bevel.primary.iter().any(|&v| v > 0 && v < 255));
            assert!(round.primary.iter().any(|&v| v > 0 && v < 255));
            let mut expected = serde_json::to_value(&original).unwrap();
            expected["pages"][0]["children"][0]["children"][1]["stroke"]["join"] = json!("bevel");
            assert_eq!(
                serde_json::to_value(&r.host.editor_state().doc).unwrap(),
                expected
            );
            r.reopen();
            let reopened = r.capture("reopened", 1.0);
            assert_eq!(reopened.primary, bevel.primary);
            let deck_bevel = r.play_deck(&reopened);
            for s in [&round, &undone, &bevel, &reopened] {
                assert_eq!(m.legacy, s.legacy);
            }
            let cap = find_node(
                r.host.editor_state().active_children(),
                &NodeId::new("r50-cap"),
            )
            .unwrap();
            let PenNode::Path(cap) = cap else {
                unreachable!("fixture path")
            };
            assert_eq!(
                cap.stroke.as_ref().unwrap().cap,
                Some(jian_ops_schema::style::StrokeCap::Square)
            );
            let zoomed = if view.0 == 1298.0 {
                assert!(r.host.apply_a11y_action(ZOOM_TRIGGER_ID, false));
                let id = r.access(Role::MenuItem, "Zoom to 200%").unwrap().0;
                assert!(r.host.apply_a11y_action(id, false));
                let size = r.capture("zoom-200", 2.0);
                assert_eq!(size.probes, [0, 0, 0, 255]);
                Some(size.receipt())
            } else {
                None
            };
            let report = json!({"view":view,"dpr":dpr,"zoom":1,"undo":[0,1,0,1,0],
                "miter":m.receipt(),"round":round.receipt(),"bevel":bevel.receipt(),
                "playCanvas":{"miter":play_miter,"round":play_round,"bevel":play_bevel,"escapeRestored":true},
                "playDeck":{"bevel":deck_bevel,"escapeRestoredSelectedBoard":true},
                "zoom200":zoomed,
                "undoMatchesMiter":true,"reopenMatchesBevel":true,"unchangedUnsetJoinPixels":true});
            if let Some(out) = &r.out {
                fs::write(
                    out.join(format!("{}-{dpr}x.json", view.0)),
                    serde_json::to_vec(&report).unwrap(),
                )
                .unwrap();
            }
            println!(
                "{} × {} @{}x real Skia Join + one Undo and reopen PASS",
                view.0, view.1, dpr
            );
        }
    }
}
