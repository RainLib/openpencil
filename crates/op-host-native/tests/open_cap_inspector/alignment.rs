//! Real Native WidgetHost presses and AccessKit focus on the measured Path slice.

use super::*;
use accesskit::Action;
use op_editor_core::editor_ui_state::FileAction;
use op_editor_ui::widgets::{file_menu::FILE_MENU_TRIGGER_ID, PropertyPanelAction};

const SOURCE: &str =
    include_str!("../../../../docs/testing/fixtures/editor-open-path-alignment.op");
const ROOT: &str = "Root Horizontal";
const PATH: &str = "Open Horizontal";
const LEFT: u64 = 2030;

impl RailCapture {
    fn select(&mut self, label: &str) {
        self.click(|_, n| n.role() == Role::TreeItem && n.label() == Some(label));
        self.wheel(1800.0);
    }

    fn alignment_controls(&mut self, disabled: bool) -> Vec<[f64; 4]> {
        let tree = self.tree();
        let labels = [
            "Align left",
            "Align center",
            "Align right",
            "Align top",
            "Align middle",
            "Align bottom",
        ];
        let mut boxes = Vec::new();
        for (i, label) in labels.into_iter().enumerate() {
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(id, _)| id.0 == LEFT + i as u64)
                .unwrap();
            assert_eq!(node.label(), Some(label));
            assert_eq!(node.role(), Role::Button);
            assert_eq!(node.is_disabled(), disabled);
            assert_eq!(node.supports_action(Action::Focus), !disabled);
            assert_eq!(node.supports_action(Action::Click), !disabled);
            let b = node.bounds().unwrap();
            assert_eq!((b.y0, b.y1), (193.0, 217.0));
            boxes.push([b.x0, b.y0, b.x1, b.y1]);
        }
        boxes
    }

    fn placement(&self, x: f64, original: &Value) {
        let mut expected = original.clone();
        expected[0]["children"][0]["children"][1]["x"] = json!(x);
        assert_eq!(
            serde_json::to_value(&self.host.editor_state().doc.pages).unwrap(),
            expected
        );
    }

    fn history(&self) -> (usize, usize) {
        let h = &self.host.editor_state().history;
        (h.past.len(), h.future.len())
    }

    fn save_aligned(&mut self) -> String {
        assert!(self.host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
        let id = self
            .tree()
            .nodes
            .into_iter()
            .find(|(_, n)| n.role() == Role::MenuItem && n.label() == Some("Save"))
            .unwrap()
            .0;
        assert!(self.host.apply_a11y_action(id.0, false));
        assert_eq!(
            self.host
                .editor_state_mut()
                .editor_ui
                .pending_file_action
                .take(),
            Some(FileAction::Save)
        );
        let state = self.host.editor_state();
        let mut bytes = Vec::new();
        op_pen_loader::write_source_with_current_schema(
            &mut bytes,
            &serde_json::to_string_pretty(&state.doc).unwrap(),
            op_pen_loader::EditorMeta::from_state(state),
        )
        .unwrap();
        fs::write(self.out.join(format!("{}-aligned.op", self.view.0)), &bytes).unwrap();
        String::from_utf8(bytes).unwrap()
    }

    fn click_content_at(&mut self, x: f32, y: f32) {
        self.host.apply_cursor_move(x, y);
        assert!(self.host.apply_press(x, y, self.view.0, self.view.1));
        self.host
            .apply_release_with_viewport(self.view.0, self.view.1);
    }
}

#[test]
fn horizontal_path_alignment_root_disabled_nested_moves_and_cold_reopens() {
    #[cfg(feature = "bundled-design-fonts")]
    op_host_native::bundled_design_fonts::register();
    let provided = std::env::var_os("OPENPENCIL_R71_SKIA_DIR");
    let out = provided.as_ref().map_or_else(
        || std::env::temp_dir().join(format!("op-r71-align-{}", std::process::id())),
        PathBuf::from,
    );
    fs::create_dir_all(&out).unwrap();
    for view in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut r = RailCapture::new(view, SOURCE, out.clone());
        r.host.apply_workspace_fit(view.0, view.1);
        let original = serde_json::to_value(&r.host.editor_state().doc.pages).unwrap();
        r.select(ROOT);
        let root = r.alignment_controls(true);
        r.capture("root-disabled");
        r.click(|id, _| id.0 == LEFT);
        assert!(!r.host.apply_a11y_action(LEFT, false));
        assert!(!r.host.apply_a11y_action(LEFT, true));
        r.placement(50.0, &original);
        assert_eq!(r.history(), (0, 0));

        r.select(PATH);
        let nested = r.alignment_controls(false);
        r.capture("nested-enabled");
        r.click(|id, _| id.0 == LEFT);
        assert_eq!(r.tree().focus, AccessId(LEFT));
        r.placement(0.0, &original);
        r.capture("pointer-left");
        r.click(|id, _| id.0 == LEFT);
        assert_eq!(
            r.history(),
            (1, 0),
            "clicking an already aligned path adds no undo"
        );
        assert!(r.host.apply_a11y_action(LEFT + 1, true));
        assert_eq!(r.tree().focus, AccessId(LEFT + 1));
        assert_eq!(
            r.host.apply_editor_navigation_key(
                "Enter",
                "Enter",
                None,
                (false, false, false),
                false
            ),
            Some(true)
        );
        r.placement(55.0, &original);
        r.capture("keyboard-center");
        assert_eq!(r.history(), (2, 0));
        for x in [0.0, 50.0] {
            assert!(r.host.apply_undo());
            r.placement(x, &original);
        }
        for x in [0.0, 55.0] {
            assert!(r.host.apply_redo());
            r.placement(x, &original);
        }
        let opened = r.save_aligned();

        // Only the new standalone strip has these IDs. The rectangle still
        // uses its pre-existing shape Alignment, and Line never inherits it.
        for label in ["Filled Rectangle", "Open Diagonal"] {
            r.select(label);
            assert!(!r.tree().nodes.iter().any(|(id, _)| id.0 == LEFT));
            assert!(!r.host.apply_a11y_action(LEFT, false));
        }
        r.select(PATH);
        r.host.set_modifier_shift(true);
        r.click(|_, n| n.role() == Role::TreeItem && n.label() == Some(ROOT));
        r.host.set_modifier_shift(false);
        let selection = &r.host.editor_state().selection.set;
        assert!(selection.len() > 1);
        assert!(selection.contains(&NodeId::new("r56-path")));
        assert!(selection.contains(&NodeId::new("r71-root")));
        assert!(!r.tree().nodes.iter().any(|(id, _)| id.0 == LEFT));
        r.select(ROOT);
        assert_ne!(r.tree().focus, AccessId(LEFT + 1));
        r.alignment_controls(true);

        r.select(PATH);
        let rail = host_canvas_geometry::property_panel_rect(r.host.editor_state(), view.0, view.1);
        r.click_content_at(rail.origin.x + 116.0, rail.origin.y + 18.0);
        assert_eq!(
            r.host.editor_state().editor_ui.effective_property_tab(),
            op_editor_core::PropertyTab::Code
        );
        r.capture("code");
        assert!(!r.tree().nodes.iter().any(|(id, _)| id.0 == LEFT));
        r.click_content_at(rail.origin.x + 47.0, rail.origin.y + 18.0);
        r.alignment_controls(false);

        for label in ["+ Add motion", "+ Add interaction"] {
            r.wheel(-1800.0);
            let painted = r.capture(if label.ends_with("motion") {
                "motion-entry"
            } else {
                "interaction-entry"
            });
            let text = painted["text"]
                .as_array()
                .unwrap()
                .iter()
                .find(|line| line[0] == label)
                .unwrap();
            let point = Point2D::new(
                text[1][0].as_f64().unwrap() as f32 + 20.0,
                text[1][1].as_f64().unwrap() as f32 - 5.0,
            );
            let panel = PropertyPanel::for_selection(r.host.editor_state()).unwrap();
            assert!(matches!(
                panel.hit_test_action(rail, point),
                Some(PropertyPanelAction::ToggleInteractionMenu(_))
            ));
            r.click_content_at(point.x, point.y);
            assert!(r.host.editor_state().editor_ui.interaction_menu_open);
            assert!(r.host.apply_escape());
        }
        r.placement(55.0, &original);

        let mut cold = RailCapture::new(view, SOURCE, out.clone());
        cold.host
            .install_open_document(
                op_pen_loader::load_canonical(&opened).unwrap().value,
                op_pen_loader::extract_editor_meta(&opened),
                Some("r71-cold.op".into()),
            )
            .unwrap();
        cold.host
            .editor_state_mut()
            .editor_ui
            .set_host_locale_override(Some(Locale::EnUs));
        cold.host
            .editor_state_mut()
            .editor_ui
            .set_host_theme_override(Some(ThemeMode::Dark));
        cold.host.apply_workspace_fit(view.0, view.1);
        cold.capture("cold-ready");
        cold.placement(55.0, &original);
        assert_eq!(cold.history(), (0, 0));
        cold.select(PATH);
        cold.alignment_controls(false);
        cold.capture("cold-nested");
        cold.select(ROOT);
        cold.alignment_controls(true);
        cold.capture("cold-root");
        fs::write(
            out.join(format!("{}-alignment.json", view.0)),
            serde_json::to_vec_pretty(&json!({
                "viewport":[view.0,view.1],"dpr":2,"root":root,"nested":nested,
                "x":[50,0,55],"exactUndoRedo":true,"codeMotionInteractions":true,"freshHost":true,
            }))
            .unwrap(),
        )
        .unwrap();
    }
    if provided.is_none() {
        fs::remove_dir_all(out).unwrap();
    }
}
