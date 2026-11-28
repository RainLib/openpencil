//! Native Skia and the real host keys and file pipeline for Path Appearance.

use super::*;
use accesskit::Node;
use op_editor_core::{editor_ui_state::FileAction, PropertyFocus};
use op_editor_ui::widgets::{
    file_menu::FILE_MENU_TRIGGER_ID, property_panel_compositing as compositing,
    property_panel_inputs::TAB_HEIGHT,
};

const SOURCE: &str =
    include_str!("../../../../docs/testing/fixtures/editor-open-path-appearance.op");
const EYE: u64 = 2038;
const OPACITY: u64 = 2039;
const DETAILS: u64 = 2040;
const CONTEXT: u64 = 2036;
const NOTE: u64 = 2037;
const ROOT: &str = "Root Horizontal";
const CHILD: &str = "Open Horizontal";
const TEXT: &str = "R75 note\n保存后再打开";

fn node(r: &mut RailCapture, id: u64) -> Option<Node> {
    r.tree()
        .nodes
        .into_iter()
        .find_map(|(key, n)| (key.0 == id).then_some(n))
}

fn y(r: &mut RailCapture, id: u64) -> f64 {
    node(r, id).unwrap().bounds().unwrap().y0
}

fn click(r: &mut RailCapture, id: u64) {
    r.click(|key, _| key.0 == id);
}

fn press(r: &mut RailCapture, p: Point2D) {
    r.host.apply_cursor_move(p.x, p.y);
    assert!(r.host.apply_press(p.x, p.y, r.view.0, r.view.1));
    r.host.apply_release_with_viewport(r.view.0, r.view.1);
}

fn choose_compositing(r: &mut RailCapture, trigger: usize, option: usize, capture: &str) {
    let field = node(r, DETAILS).unwrap().bounds().unwrap();
    let pane = host_canvas_geometry::property_panel_rect(r.host.editor_state(), r.view.0, r.view.1);
    let (target, anchor) = compositing::node_trigger_rects(
        pane.origin.x,
        field.y1 as f32 + compositing::COMPOSITING_ROW_GAP,
        pane.size.x,
    )[trigger];
    press(r, anchor.origin + anchor.size * 0.5);
    assert!(r.host.editor_state().editor_ui.compositing_picker.open);
    r.capture(capture);
    let viewport = Rect::xywh(
        pane.origin.x,
        pane.origin.y + TAB_HEIGHT,
        pane.size.x,
        pane.size.y - TAB_HEIGHT,
    );
    let popup = compositing::popup_rect(anchor, viewport, target);
    press(
        r,
        popup.origin + Point2D::new(35.0, 19.0 + option as f32 * 30.0),
    );
    assert!(!r.host.editor_state().editor_ui.compositing_picker.open);
}

fn select(r: &mut RailCapture, label: &str) {
    r.click(|_, n| n.role() == Role::TreeItem && n.label() == Some(label));
    r.wheel(1800.0);
}

fn key(r: &mut RailCapture, name: &str, modifier: (bool, bool, bool)) {
    assert_eq!(
        r.host
            .apply_editor_navigation_key(name, name, None, modifier, false),
        Some(true),
        "{name}"
    );
}

fn focus(r: &mut RailCapture, id: u64) {
    assert_eq!(r.tree().focus, AccessId(id));
}

fn disclosure(r: &mut RailCapture, open: bool) {
    if node(r, CONTEXT).unwrap().is_expanded() != Some(open) {
        click(r, CONTEXT);
    }
    assert_eq!(node(r, CONTEXT).unwrap().is_expanded(), Some(open));
}

fn document(r: &RailCapture) -> Value {
    serde_json::to_value(&r.host.editor_state().doc).unwrap()
}

fn target(doc: &mut Value) -> &mut Value {
    doc["pages"][0]["children"][0]["children"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["id"] == "r56-path")
        .unwrap()
}

fn save(r: &mut RailCapture, path: &std::path::Path) {
    assert!(r.host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
    let id = r
        .tree()
        .nodes
        .into_iter()
        .find(|(_, n)| n.role() == Role::MenuItem && n.label() == Some("Save"))
        .unwrap()
        .0;
    assert!(r.host.apply_a11y_action(id.0, false));
    assert_eq!(
        r.host
            .editor_state_mut()
            .editor_ui
            .pending_file_action
            .take(),
        Some(FileAction::Save)
    );
    let state = r.host.editor_state();
    let mut output = fs::File::create(path).unwrap();
    op_pen_loader::write_source_with_current_schema(
        &mut output,
        &serde_json::to_string(&state.doc).unwrap(),
        op_pen_loader::EditorMeta::from_state(state),
    )
    .unwrap();
}

fn sample(r: &mut RailCapture, stage: &str) -> [u8; 2] {
    r.capture(stage);
    let png = fs::read(r.out.join(format!("{}-{stage}.png", r.view.0))).unwrap();
    let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&png)).unwrap();
    let size = image.dimensions();
    let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Unpremul, None);
    let row = size.width as usize * 4;
    let mut rgba = vec![0; row * size.height as usize];
    assert!(image.read_pixels(
        &info,
        &mut rgba,
        row,
        (0, 0),
        skia_safe::image::CachingHint::Disallow
    ));
    let (x, y) = (100..size.height as usize)
        .find_map(|y| {
            (0..size.width as usize)
                .find(|x| &rgba[y * row + x * 4..y * row + x * 4 + 3] == [231, 32, 173])
                .map(|x| (x, y))
        })
        .expect("painted scene marker");
    let at = |x: usize, y: usize| rgba[y * row + x * 4];
    // Marker (12,12), stroke (50..192,56), first probe clear of selection chrome.
    [at(x + 2 * 78, y + 2 * 49), at(x + 2 * 78, y + 2 * 30)]
}

#[test]
fn horizontal_path_appearance_visibility_opacity_and_round_trip_skia() {
    #[cfg(feature = "bundled-design-fonts")]
    op_host_native::bundled_design_fonts::register();
    let provided = std::env::var_os("OPENPENCIL_R75_SKIA_DIR");
    let out = provided.as_ref().map_or_else(
        || std::env::temp_dir().join(format!("op-r75-appearance-{}", std::process::id())),
        PathBuf::from,
    );
    fs::create_dir_all(&out).unwrap();
    for view in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut r = RailCapture::new(view, SOURCE, out.clone());
        r.host.apply_workspace_fit(view.0, view.1);
        let original = document(&r);
        let initial = sample(&mut r, "r75-original");
        assert_eq!(initial, [0, 255]);
        let mut metrics = json!({});
        for (kind, label) in [("root", ROOT), ("frame", CHILD)] {
            select(&mut r, label);
            let mut before = None;
            for (variant, open) in [("closed", false), ("expanded", true)] {
                disclosure(&mut r, open);
                let eye = y(&mut r, EYE);
                let field = y(&mut r, OPACITY);
                assert_eq!(field - eye, 29.0);
                assert_eq!(y(&mut r, DETAILS), field);
                if let Some(previous) = before {
                    assert_eq!(eye - previous, 69.0);
                }
                before = Some(eye);
                let panel = r.capture(&format!("r75-{kind}-{variant}"));
                r.wheel(-50.0);
                let scroll = eye - y(&mut r, EYE);
                if view.0 == 820.0 {
                    assert!(scroll > 0.0);
                }
                assert_eq!(y(&mut r, OPACITY) + scroll, field);
                r.capture(&format!("r75-{kind}-{variant}-scrolled"));
                r.wheel(1800.0);
                metrics[kind][variant] = json!({"appearanceTop":eye-8.0,"eyeY":eye,"opacityY":field,"scroll":scroll,"sections":panel});
            }
            disclosure(&mut r, false);
            click(&mut r, OPACITY);
            assert_eq!(
                r.host.editor_state().ui.property_focus,
                Some(PropertyFocus::Opacity)
            );
            key(&mut r, "Tab", (false, true, false));
            focus(&mut r, EYE);
            key(&mut r, "Tab", (false, false, false));
            focus(&mut r, OPACITY);
            key(&mut r, "Tab", (false, false, false));
            focus(&mut r, DETAILS);
            assert_eq!(
                document(&r),
                original,
                "untouched opacity keeps None/the variable binding"
            );
            assert!(r.host.editor_state().history.past.is_empty());
        }

        select(&mut r, CHILD);
        disclosure(&mut r, true);
        click(&mut r, NOTE);
        assert!(r.host.apply_ime_commit(TEXT));
        key(&mut r, "Enter", (true, false, false));
        let mut expected = original.clone();
        target(&mut expected)["explain"] = json!(TEXT);
        assert_eq!(document(&r), expected);
        let with_note = expected.clone();
        click(&mut r, OPACITY);
        assert!(r.host.apply_select_all());
        assert!(r.host.apply_ime_commit("43"));
        key(&mut r, "Tab", (false, true, false));
        focus(&mut r, EYE);
        target(&mut expected)["opacity"] = json!(f64::from(0.43_f32));
        assert_eq!(document(&r), expected);
        let edited = sample(&mut r, "r75-opacity43");
        assert_eq!(edited, [145, 255]);
        assert!(r.host.apply_undo());
        assert_eq!(document(&r), with_note);
        assert!(r.host.apply_redo());
        assert_eq!(document(&r), expected);
        click(&mut r, EYE);
        focus(&mut r, EYE);
        assert_eq!(node(&mut r, EYE).unwrap().label(), Some("Show layer"));
        assert!(node(&mut r, OPACITY).unwrap().is_read_only());
        assert_eq!(r.host.editor_state().selection.anchor.as_str(), "r56-path");
        let mut hidden = expected.clone();
        target(&mut hidden)["visible"] = json!(false);
        assert_eq!(document(&r), hidden);
        let invisible = sample(&mut r, "r75-invisible");
        assert_eq!(invisible, [255, 255]);
        assert!(r.host.apply_undo());
        assert_eq!(document(&r), expected);
        assert!(r.host.apply_redo());
        assert_eq!(document(&r), hidden);
        click(&mut r, EYE);
        assert_eq!(node(&mut r, EYE).unwrap().label(), Some("Hide layer"));
        assert!(r.host.apply_undo());
        assert_eq!(document(&r), hidden);
        assert!(r.host.apply_undo());
        assert_eq!(document(&r), expected);

        select(&mut r, CHILD);
        assert_eq!(node(&mut r, DETAILS).unwrap().is_expanded(), Some(false));
        click(&mut r, DETAILS);
        focus(&mut r, DETAILS);
        assert_eq!(node(&mut r, DETAILS).unwrap().is_expanded(), Some(true));
        r.capture("r75-compositing");
        disclosure(&mut r, false);
        for (trigger, option, field, value) in
            [(0, 2, "blendMode", "multiply"), (1, 1, "maskType", "alpha")]
        {
            choose_compositing(&mut r, trigger, option, &format!("r75-{field}-menu"));
            let mut picked = expected.clone();
            target(&mut picked)[field] = json!(value);
            assert_eq!(document(&r), picked);
            assert!(r.host.apply_undo());
            assert_eq!(document(&r), expected);
        }
        assert!(r.host.apply_a11y_action(DETAILS, true));
        key(&mut r, "Enter", (false, false, false));
        assert_eq!(node(&mut r, DETAILS).unwrap().is_expanded(), Some(false));
        assert_eq!(document(&r), expected);

        for label in ["Filled Rectangle", "Open Diagonal", "Locked Horizontal"] {
            select(&mut r, label);
            assert!(node(&mut r, EYE).is_none());
            assert!(node(&mut r, DETAILS).is_none());
            assert!(node(&mut r, OPACITY).is_none());
            assert!(!r.host.apply_a11y_action(EYE, false));
            r.capture(&format!(
                "r75-negative-{}",
                label.to_lowercase().replace(' ', "-")
            ));
            assert_eq!(document(&r), expected);
        }
        select(&mut r, CHILD);
        r.host.set_modifier_shift(true);
        r.click(|_, n| n.role() == Role::TreeItem && n.label() == Some(ROOT));
        r.host.set_modifier_shift(false);
        assert!(r.host.editor_state().selection_count() > 1);
        assert!(node(&mut r, EYE).is_none());
        r.capture("r75-mixed");
        let path = out.join(format!("{}-appearance.op", view.0));
        save(&mut r, &path);
        let opened = fs::read_to_string(&path).unwrap();
        let mut cold = RailCapture::new(view, SOURCE, out.clone());
        cold.host
            .install_open_document(
                op_pen_loader::load_canonical(&opened).unwrap().value,
                op_pen_loader::extract_editor_meta(&opened),
                Some(path.to_string_lossy().into_owned()),
            )
            .unwrap();
        cold.host.apply_workspace_fit(view.0, view.1);
        assert_eq!(document(&cold), expected);
        assert!(cold.host.editor_state().history.past.is_empty());
        let cold_pixels = sample(&mut cold, "r75-cold43");
        assert_eq!(cold_pixels, edited);
        select(&mut cold, CHILD);
        assert_eq!(node(&mut cold, NOTE).unwrap().value(), Some(TEXT));
        assert_eq!(node(&mut cold, OPACITY).unwrap().value(), Some("43"));
        r.capture("r75-final");
        cold.capture("r75-cold-expanded");
        fs::write(out.join(format!("{}-appearance.json",view.0)),serde_json::to_vec_pretty(&json!({
            "viewport":[view.0,view.1,2],"metrics":metrics,"pixels":{"initial":initial,"edited":edited,"hidden":invisible,"cold":cold_pixels},
            "nativeExactUndo":true,"coldNote":TEXT,"unchangedVariables":true,
        })).unwrap()).unwrap();
    }
    if provided.is_none() {
        fs::remove_dir_all(out).unwrap();
    }
}
