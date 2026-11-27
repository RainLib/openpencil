//! Canvas compositing, hit tests and focus at the real Skia widget-host boundary.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::{EditorState, Locale, NodeId};
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};

const ROOT: u64 = 43_001;
const CHILD: u64 = 43_002;
const TRIGGER: u64 = 43_000;
const EXPLORE: u64 = 43_022;
const OFF: u64 = 43_030;
const COUNT_1: u64 = 43_011;
const COUNT_3: u64 = 43_013;
const DPR: f32 = 2.0;
const PROVIDED: &str = include_str!("../../../docs/testing/fixtures/editor-ux-pair.op");

fn frame(host: &mut WidgetHostNative, w: f32, h: f32, t: u64, name: &str) -> skia_safe::Image {
    host.set_now_ms(t);
    let mut backend = NativeBackend::with_dpi(DPR);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((w * DPR) as i32, (h * DPR) as i32)).unwrap();
    surface.canvas().scale((DPR, DPR));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        w,
        h,
    );
    let image = surface.image_snapshot();
    if let Some(dir) = std::env::var_os("OPENPENCIL_R4_SKIA_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = image
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("skia-{w}-{name}.png")), png.as_bytes()).unwrap();
    }
    image
}

fn bounds(tree: &accesskit::TreeUpdate, id: u64) -> Option<accesskit::Rect> {
    tree.nodes.iter().find(|(node, _)| node.0 == id)?.1.bounds()
}

fn click(host: &mut WidgetHostNative, size: (f32, f32), target: u64) {
    let (w, h) = size;
    let rect = bounds(&host.accessibility_tree_update(w, h), target).unwrap();
    let x = ((rect.x0 + rect.x1) * 0.5) as f32;
    let y = ((rect.y0 + rect.y1) * 0.5) as f32;
    host.apply_cursor_move(x, y);
    assert!(host.apply_press(x, y, w, h));
    host.apply_release();
}

fn escape(host: &mut WidgetHostNative) {
    assert_eq!(
        host.apply_editor_navigation_key("Escape", "Escape", None, (false, false, false), false),
        Some(true)
    );
}

#[test]
fn run_settings_real_skia_hit_targets_and_nested_focus_recover_at_both_widths() {
    for size in [(1298.0, 1029.0), (820.0, 760.0)] {
        let (w, h) = size;
        let doc = jian_ops_schema::load_str(PROVIDED).unwrap().value;
        let mut state = EditorState::from_document(doc);
        state.editor_ui.home.hide();
        state.editor_ui.locale = Locale::EnUs;
        state.set_single_selection(NodeId::new("square-card"));
        // Match the reference's work zoom without opening any user document.
        state.viewport.pan(475.0, 306.0);
        state.viewport.zoom = 0.734;
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        let before = frame(&mut host, w, h, 1000, "closed");
        let selection = host.editor_state().selection.set.clone();
        let trigger = bounds(&host.accessibility_tree_update(w, h), TRIGGER).unwrap();
        assert_eq!(trigger.x1 - trigger.x0, 27.0);
        assert_eq!(trigger.y1 - trigger.y0, 24.0);
        click(&mut host, size, TRIGGER);
        let start = host.accessibility_tree_update(w, h);
        assert_eq!(start.focus.0, COUNT_1);
        let mid = frame(&mut host, w, h, 1075, "parent-half");
        let open = frame(&mut host, w, h, 1150, "parent");
        let parent = bounds(&host.accessibility_tree_update(w, h), ROOT).unwrap();
        assert_eq!(parent.x1 - parent.x0, 340.0);
        assert_eq!(parent.y1 - parent.y0, 228.25);
        assert!((parent.y1 + 3.75 - trigger.y0).abs() < 0.01);
        let point = (
            ((parent.x0 + 200.0) * 2.0) as i32,
            ((parent.y0 + 16.0) * 2.0) as i32,
        );
        let rgb = |img: &skia_safe::Image| {
            let color = img.peek_pixels().unwrap().get_color(point);
            [color.r(), color.g(), color.b()]
        };
        assert_ne!(rgb(&before), rgb(&open));
        assert_eq!(rgb(&open), [39, 39, 42]);
        for ((before, mid), open) in rgb(&before).into_iter().zip(rgb(&mid)).zip(rgb(&open)) {
            let expected = f32::from(before) + (f32::from(open) - f32::from(before)) * 0.7756;
            assert!(
                (f32::from(mid) - expected).abs() < 2.0,
                "mid-frame Skia group alpha"
            );
        }
        click(&mut host, size, COUNT_3);
        assert_eq!(host.editor_state().chat.agent_team_size, 3);
        click(&mut host, size, EXPLORE);
        let under = host.accessibility_tree_update(w, h);
        assert_eq!(under.focus.0, OFF);
        assert_eq!(bounds(&under, ROOT), Some(parent));
        frame(&mut host, w, h, 1300, "child");
        if w == 1298.0 {
            assert!((parent.x0 - 296.0).abs() < 0.01 && (parent.y0 - 756.5).abs() < 0.01);
            let nested = bounds(&host.accessibility_tree_update(w, h), CHILD).unwrap();
            assert!((nested.x0 - 559.0).abs() < 0.01 && (nested.y0 - 725.5).abs() < 0.01);
        }
        escape(&mut host);
        let departing = host.accessibility_tree_update(w, h);
        assert_eq!(departing.focus.0, OFF);
        assert!(bounds(&departing, CHILD).is_some());
        frame(&mut host, w, h, 1450, "child-return");
        let return_to_combo = host.accessibility_tree_update(w, h);
        assert_eq!(return_to_combo.focus.0, EXPLORE);
        assert_eq!(bounds(&return_to_combo, ROOT), Some(parent));
        assert!(bounds(&return_to_combo, CHILD).is_none());
        escape(&mut host);
        frame(&mut host, w, h, 1525, "parent-exit-half");
        assert!(!host.text_input_focus_active());
        frame(&mut host, w, h, 1600, "composer-restored");
        assert!(host.text_input_focus_active());
        assert!(host.ime_anchor_rect(w, h).is_some());
        assert_eq!(host.editor_state().chat.agent_team_size, 3);
        assert!(host.apply_ime_commit("草稿"));
        assert_eq!(host.editor_state().chat.input.text(), "草稿");
        assert_eq!(host.editor_state().selection.set, selection);
        assert!(!host.editor_state().is_dirty());
        host.editor_state_mut().editor_ui.reduced_motion = true;
        click(&mut host, size, TRIGGER);
        assert!(host
            .editor_state()
            .editor_ui
            .run_settings
            .deadline(1600)
            .is_none());
        click(&mut host, size, EXPLORE);
        escape(&mut host);
        assert_eq!(host.accessibility_tree_update(w, h).focus.0, EXPLORE);
        escape(&mut host);
        assert!(host.text_input_focus_active());
        assert!(host
            .editor_state()
            .editor_ui
            .run_settings
            .deadline(1600)
            .is_none());
    }
}
