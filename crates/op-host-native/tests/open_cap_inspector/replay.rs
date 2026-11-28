//! Real Skia pixels, AccessKit bounds and desktop host input, without an OS window.
use super::*;
use accesskit::{Node, NodeId as AccessId, Role, TreeUpdate};
use op_editor_core::{editor_ui_state::FileAction, PropertyFocus};
use op_editor_ui::widgets::{
    editor_navigation_host::NavigationHost, file_menu::FILE_MENU_TRIGGER_ID, host_canvas_geometry,
    PropertyPanel, PropertyPanelAction,
};

const PATH: &str = "Open Horizontal";
const LINE: &str = "Open Diagonal";

impl Replay {
    fn tree(&mut self) -> TreeUpdate {
        self.host
            .accessibility_tree_update(self.view.0, self.view.1)
    }

    fn a11y(&mut self, role: Role, label: &str) -> Option<(AccessId, Node)> {
        self.tree()
            .nodes
            .into_iter()
            .find(|(_, node)| node.role() == role && node.label() == Some(label))
    }

    fn focused(&mut self, role: Role, label: &str) -> Node {
        let (id, node) = self.a11y(role, label).expect(label);
        assert_eq!(self.tree().focus, id, "real host focus on {label}");
        assert!(!self.host.text_input_focus_active());
        node
    }

    fn click(&mut self, at: Point2D) {
        self.now += 370;
        self.host.set_now_ms(self.now);
        self.host.apply_cursor_move(at.x, at.y);
        assert!(self.host.apply_press(at.x, at.y, self.view.0, self.view.1));
        self.host
            .apply_release_with_viewport(self.view.0, self.view.1);
    }

    fn inspector_layer(&mut self, label: &str, shift: bool) {
        let node = self.a11y(Role::TreeItem, label).expect(label).1;
        self.host.set_modifier_shift(shift);
        self.click(center(&node));
        self.host.set_modifier_shift(false);
    }

    fn rail(&self) -> Rect {
        host_canvas_geometry::property_panel_rect(
            self.host.editor_state(),
            self.view.0,
            self.view.1,
        )
    }

    fn cap_trigger(&mut self, value: &str) -> Node {
        let rail = self.rail();
        let p = rail.origin + Point2D::new(120.0, 420.0);
        for _ in 0..4 {
            if let Some((_, node)) = self.a11y(Role::ComboBox, "Cap") {
                let b = node.bounds().unwrap();
                if b.y1 as f32 + 32.0 < rail.origin.y + rail.size.y {
                    assert_eq!(node.value(), Some(value));
                    assert!(!node.is_disabled());
                    assert!(self.a11y(Role::ComboBox, "Join").is_none());
                    return node;
                }
            }
            assert!(self
                .host
                .apply_wheel(p.x, p.y, -200.0, self.view.0, self.view.1));
            self.capture(None);
        }
        panic!("could not show Cap ({value})");
    }

    fn cap_key(&mut self, key: &str, shift: bool) {
        assert_eq!(
            self.host
                .apply_editor_navigation_key(key, "", None, (false, shift, false), false),
            Some(true),
            "{key} was handled by the real Stroke selector",
        );
    }

    fn choose_cap(&mut self, old: &str, new: &str) {
        let trigger = self.cap_trigger(old);
        self.click(center(&trigger));
        let option = self.a11y(Role::ListBoxOption, new).expect(new).1;
        self.click(center(&option));
        let selected = self.focused(Role::ComboBox, "Cap");
        assert_eq!(selected.value(), Some(new));
        assert_eq!(selected.is_expanded(), Some(false));
    }

    fn clear_selection(&mut self) {
        if self.host.editor_state().selection_count() == 0 {
            return;
        }
        assert_ne!(
            self.host
                .apply_editor_navigation_key("Escape", "", None, (false, false, false), false),
            Some(true),
            "closed Cap does not swallow Escape",
        );
        assert!(self.host.apply_escape());
        assert_eq!(self.host.editor_state().selection_count(), 0);
        assert!(self.a11y(Role::ComboBox, "Cap").is_none());
    }

    fn document(&self) -> Value {
        serde_json::to_value(&self.host.editor_state().doc).unwrap()
    }

    fn history_depths(&self) -> (usize, usize) {
        let history = &self.host.editor_state().history;
        (history.past.len(), history.future.len())
    }

    fn file_action(&mut self, label: &str, action: FileAction) {
        assert!(self.host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
        let (id, _) = self
            .tree()
            .nodes
            .into_iter()
            .find(|(_, node)| {
                node.role() == Role::MenuItem && node.label().is_some_and(|s| s.starts_with(label))
            })
            .expect(label);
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
}

fn center(node: &Node) -> Point2D {
    let b = node.bounds().unwrap();
    Point2D::new(((b.x0 + b.x1) * 0.5) as f32, ((b.y0 + b.y1) * 0.5) as f32)
}

fn assert_paint(paint: &Pixels, path: [u8; 2], line: [u8; 2]) {
    let [a, b] = [path, line].map(|cap| [cap[0], cap[1], 255, 0, 0]);
    assert_eq!(paint.probes, [a, a, b, b]);
}

#[test]
fn open_segment_cap_real_pointer_keys_transaction_and_reopened_skia() {
    #[cfg(feature = "bundled-design-fonts")]
    op_host_native::bundled_design_fonts::register();
    let provided = std::env::var_os("OPENPENCIL_R64_SKIA_DIR");
    let out = provided.as_ref().map_or_else(
        || std::env::temp_dir().join(format!("op-r64-skia-{}", std::process::id())),
        PathBuf::from,
    );
    fs::create_dir_all(&out).unwrap();
    for view in [(1298.0, 1029.0), (820.0, 700.0)] {
        let reduce = view.0 < 1000.0;
        let mut r = Replay::new(view, 2.0, &out);
        let ui = &mut r.host.editor_state_mut().editor_ui;
        ui.set_host_locale_override(Some(Locale::EnUs));
        ui.set_host_theme_override(Some(ThemeMode::Dark));
        ui.reduced_motion = reduce;
        let original = r.document();
        let before = r.capture(Some("r64-original")).unwrap();
        before.assert_cap([0, 0]);
        r.inspector_layer(PATH, false);
        let cap = r.cap_trigger("None");
        let b = cap.bounds().unwrap();
        let rail = r.rail();
        // The actual Width control has its own row, aligned with Cap.
        // Scene-aware paint and legacy pointer routes must agree.
        let width_top = b.y0 as f32 - 46.0;
        assert_eq!(b.x0, f64::from(rail.origin.x + 100.5));
        assert_eq!(b.x1 - b.x0, 78.5);
        let width = Point2D::new(center(&cap).x, width_top + 12.0);
        let effects_add = Point2D::new(rail.origin.x + rail.size.x - 24.0, b.y1 as f32 + 32.0);
        let panel = PropertyPanel::for_selection(r.host.editor_state()).unwrap();
        assert_eq!(
            panel.hit_test(rail, width),
            Some(PropertyFocus::StrokeWidth)
        );
        assert_ne!(
            panel.hit_test(rail, Point2D::new(width.x, width_top - 0.5)),
            Some(PropertyFocus::StrokeWidth)
        );
        assert_eq!(
            panel.hit_test(rail, Point2D::new(width.x, width_top + 0.5)),
            Some(PropertyFocus::StrokeWidth)
        );
        assert_eq!(
            panel.hit_test_action(rail, effects_add),
            Some(PropertyPanelAction::ToggleEffectAddPicker)
        );
        r.click(Point2D::new(center(&cap).x, width_top - 59.0));
        assert_eq!(
            r.cap_trigger("None").is_expanded(),
            Some(false),
            "old header is not a trigger"
        );
        r.click(width);
        assert_eq!(
            r.host.editor_state().ui.property_focus,
            Some(PropertyFocus::StrokeWidth)
        );
        assert!(r.host.apply_workspace_property_tab(false));
        r.focused(Role::ComboBox, "Cap");
        r.capture(Some("r64-width-to-cap"));
        r.cap_key(" ", false);
        assert_eq!(
            r.focused(Role::ListBoxOption, "None").is_selected(),
            Some(true)
        );
        r.cap_key("ArrowDown", false);
        r.focused(Role::ListBoxOption, "Round");
        r.capture(Some("r64-menu"));
        r.cap_key("Escape", false);
        r.focused(Role::ComboBox, "Cap");
        assert_eq!(r.document(), original);
        assert_eq!(r.history_depths(), (0, 0));
        r.cap_key(" ", false);
        r.focused(Role::ListBoxOption, "None");
        r.cap_key("Tab", true);
        assert_eq!(
            r.host.editor_state().ui.property_focus,
            Some(PropertyFocus::StrokeWidth)
        );
        assert!(r.host.text_input_focus_active());
        assert!(r.host.apply_workspace_property_tab(false));
        r.cap_key(" ", false);
        r.cap_key("ArrowDown", false);
        r.cap_key("Enter", false);
        assert_eq!(r.focused(Role::ComboBox, "Cap").value(), Some("Round"));
        let mut round_doc = original.clone();
        round_doc["pages"][0]["children"][0]["children"][0]["stroke"]["cap"] = json!("round");
        assert_eq!(r.document(), round_doc);
        assert_eq!(r.history_depths(), (1, 0));
        let selected_round = r.capture(Some("r64-round-selected")).unwrap();
        assert_eq!(selected_round.probes[0][..2], [255, 0]);
        r.clear_selection();
        let round = r.capture(Some("r64-round")).unwrap();
        assert_paint(&round, [255, 0], [0, 0]);
        assert_eq!(round.endpoints[2..], before.endpoints[2..]);

        r.inspector_layer(PATH, false);
        r.choose_cap("Round", "Square");
        let mut square_doc = round_doc.clone();
        square_doc["pages"][0]["children"][0]["children"][0]["stroke"]["cap"] = json!("square");
        assert_eq!(r.document(), square_doc);
        assert_eq!(r.history_depths(), (2, 0));
        r.choose_cap("Square", "Square");
        assert_eq!(r.history_depths(), (2, 0), "do not add a no-op transaction");
        r.clear_selection();
        let square = r.capture(Some("r64-square")).unwrap();
        assert_paint(&square, [255, 255], [0, 0]);
        assert!(r.host.apply_undo());
        assert_eq!(r.document(), round_doc);
        assert_eq!(r.history_depths(), (1, 1));
        r.clear_selection();
        assert_eq!(r.capture(Some("r64-undone")).unwrap(), round);
        assert!(r.host.apply_redo());
        assert_eq!(r.history_depths(), (2, 0));
        assert_eq!(r.document(), square_doc);
        r.clear_selection();
        assert_eq!(r.capture(Some("r64-redone")).unwrap(), square);

        r.inspector_layer(LINE, false);
        r.choose_cap("None", "Square");
        square_doc["pages"][0]["children"][0]["children"][1]["stroke"]["cap"] = json!("square");
        assert_eq!(r.document(), square_doc);
        assert_eq!(r.history_depths(), (3, 0));
        r.clear_selection();
        let both = r.capture(Some("r64-both")).unwrap();
        both.assert_cap([255, 255]);
        assert_eq!(both.controls, before.controls);
        assert_eq!(both.endpoints[..2], square.endpoints[..2]);

        r.inspector_layer("Unset Cap", false);
        r.choose_cap("Default", "None");
        assert_eq!(r.history_depths(), (4, 0));
        assert_eq!(
            r.document()["pages"][0]["children"][0]["children"][2]["stroke"]["cap"],
            "none"
        );
        assert!(r.host.apply_undo());
        assert_eq!(r.document(), square_doc, "Undo restores an absent cap key");
        assert_eq!(r.history_depths(), (3, 1));

        for label in ["Closed Control", "Multi Control", "Curve Control"] {
            r.inspector_layer(label, false);
            assert_eq!(r.host.editor_state().selection_count(), 1);
            assert!(r.a11y(Role::ComboBox, "Cap").is_none());
        }
        r.inspector_layer(PATH, false);
        r.inspector_layer(LINE, true);
        assert_eq!(r.host.editor_state().selection_count(), 2);
        assert!(r.a11y(Role::ComboBox, "Cap").is_none());
        r.capture(Some("r64-mixed"));
        r.clear_selection();
        r.file_action("Save", FileAction::Save);
        r.file_action("Open file", FileAction::Open);
        r.reopen();
        let source = fs::read_to_string(out.join(format!("{}-2x-saved.op", view.0))).unwrap();
        let mut cold = Replay::new(view, 2.0, &out);
        cold.host
            .install_open_document(
                op_pen_loader::load_canonical(&source).unwrap().value,
                op_pen_loader::extract_editor_meta(&source),
                Some("r64-cold.op".into()),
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
        cold.host.editor_state_mut().editor_ui.reduced_motion = reduce;
        cold.host.apply_workspace_fit(view.0, view.1);
        assert_eq!(cold.document(), r.document());
        assert_eq!(cold.capture(Some("r64-reopened")).unwrap(), both);
        assert_eq!(cold.history_depths(), (0, 0));
        cold.inspector_layer(PATH, false);
        cold.cap_trigger("Square");
        cold.capture(Some("r64-restored-inspector"));
        fs::write(
            out.join(format!("{}-r64.json", view.0)),
            serde_json::to_vec_pretty(&json!({
                "host":"Native Skia raster through real WidgetHostNative input, not an OS window",
                "logicalSize":view,"dpr":2,"reducedMotion":reduce,
                "capBox":[b.x0,b.y0,b.x1,b.y1],"widthPoint":[width.x,width.y],
                "widthTop":width_top,"effectsAddPoint":[effects_add.x,effects_add.y],
                "history":{"round":[1,0],"square":[2,0],"undo":[1,1],"redo":[2,0],
                    "both":[3,0],"undoUnset":[3,1],"reopen":[0,0]},
                "original":before.receipt(),"round":round.receipt(),"square":square.receipt(),
                "both":both.receipt(),"undoRedoExact":true,"freshHostReopenedExact":true,
                "selectedRound":selected_round.probes[0],
            }))
            .unwrap(),
        )
        .unwrap();
    }
    if provided.is_none() {
        fs::remove_dir_all(out).unwrap();
    }
}

#[test]
fn clipped_cap_row_can_scroll_into_view_by_tab_and_wheel() {
    #[cfg(feature = "bundled-design-fonts")]
    op_host_native::bundled_design_fonts::register();
    let provided = std::env::var_os("OPENPENCIL_R64_SKIA_DIR");
    let out = provided.as_ref().map_or_else(
        || std::env::temp_dir().join(format!("op-r67-fold-{}", std::process::id())),
        PathBuf::from,
    );
    fs::create_dir_all(&out).unwrap();
    let view = (820.0, 578.0);
    let mut r = Replay::new(view, 2.0, &out);
    let ui = &mut r.host.editor_state_mut().editor_ui;
    ui.set_host_locale_override(Some(Locale::EnUs));
    ui.set_host_theme_override(Some(ThemeMode::Dark));
    ui.reduced_motion = true;
    r.inspector_layer(PATH, false);
    r.capture(Some("r67-below-fold"));
    assert!(r.a11y(Role::ComboBox, "Cap").is_none());
    let rail = r.rail();
    let width = Point2D::new(rail.origin.x + 139.75, 546.0);
    // At this short height the new split Width row also starts below the
    // fold. Scroll Width into reach without exposing Cap yet.
    let width_scroll = 161.0;
    assert!(r
        .host
        .apply_wheel(width.x, 500.0, -width_scroll, view.0, view.1));
    assert!(r.a11y(Role::ComboBox, "Cap").is_none());
    let panel = PropertyPanel::for_selection(r.host.editor_state()).unwrap();
    assert_eq!(
        panel.hit_test(rail, width),
        Some(PropertyFocus::StrokeWidth)
    );
    r.click(width);
    assert!(r.host.apply_workspace_property_tab(false));
    let by_tab = r.focused(Role::ComboBox, "Cap").bounds().unwrap();
    let offset = |r: &Replay| r.host.editor_state().editor_ui.property_panel_scroll.offset;
    let tab_scroll = offset(&r);
    assert!(tab_scroll > 0.0);
    assert_eq!(by_tab.y0 + f64::from(tab_scroll), 741.0);
    r.capture(Some("r67-tab-into-view"));
    r.cap_key(" ", false);
    r.focused(Role::ListBoxOption, "None");
    r.cap_key("Escape", false);

    let wheel = |r: &mut Replay, d| {
        assert!(r.host.apply_wheel(width.x, 500.0, d, view.0, view.1));
    };
    wheel(&mut r, 1600.0);
    assert!(r.a11y(Role::ComboBox, "Cap").is_none());
    wheel(&mut r, -265.0);
    let by_wheel = r.cap_trigger("None").bounds().unwrap();
    let wheel_scroll = offset(&r);
    assert_eq!(by_wheel.y0 + f64::from(wheel_scroll), 741.0);
    r.capture(Some("r67-wheel-into-view"));

    // At the scroll cap, use the actual shifted Effects hit geometry as
    // a regression control for the section directly after Stroke.
    wheel(&mut r, -1600.0);
    let max_scroll = offset(&r);
    let effects = Point2D::new(rail.origin.x + rail.size.x - 24.0, 797.0 - max_scroll);
    r.click(effects);
    assert!(r.host.editor_state().editor_ui.effect_add_picker_open);
    assert!(r.host.apply_escape());
    assert!(!r.host.editor_state().editor_ui.effect_add_picker_open);
    r.choose_cap("None", "Round");
    assert_eq!(r.history_depths(), (1, 0));
    fs::write(
        out.join("820-short-r74-collapsed.json"),
        serde_json::to_vec_pretty(&json!({
            "viewport":[view.0,view.1],"dpr":2,"unscrolledTop":741,
            "hiddenAtStart":true,"wheelToWidth":width_scroll,"tabScroll":tab_scroll,
            "tabBox":[by_tab.x0,by_tab.y0,by_tab.x1,by_tab.y1],
            "wheelScroll":wheel_scroll,
            "wheelBox":[by_wheel.x0,by_wheel.y0,by_wheel.x1,by_wheel.y1],
            "maxScroll":max_scroll,"effectsPoint":[effects.x,effects.y],"effectsHit":true,
        }))
        .unwrap(),
    )
    .unwrap();
    if provided.is_none() {
        fs::remove_dir_all(out).unwrap();
    }
}

#[test]
fn split_rows_edit_real_colour_and_width_only_and_undo_each_field() {
    #[cfg(feature = "bundled-design-fonts")]
    op_host_native::bundled_design_fonts::register();
    let provided = std::env::var_os("OPENPENCIL_R64_SKIA_DIR");
    let out = provided.as_ref().map_or_else(
        || std::env::temp_dir().join(format!("op-r70-fields-{}", std::process::id())),
        PathBuf::from,
    );
    fs::create_dir_all(&out).unwrap();
    for view in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut r = Replay::new(view, 2.0, &out);
        r.host
            .editor_state_mut()
            .editor_ui
            .set_host_locale_override(Some(Locale::EnUs));
        let original = r.document();
        for (name, label, index) in [("path", PATH, 0), ("line", LINE, 1)] {
            r.inspector_layer(label, false);
            let cap = r.cap_trigger("None").bounds().unwrap();
            let at = Point2D::new(r.rail().origin.x + 56.0, cap.y0 as f32 - 92.0 + 12.0);
            r.click(at);
            assert_eq!(
                r.host.editor_state().ui.property_focus,
                Some(PropertyFocus::StrokeHex)
            );
            let draft = |r: &mut Replay, text: &str| {
                assert!(r.host.apply_select_all());
                for ch in text.chars() {
                    assert!(r.host.apply_text(ch));
                }
            };
            let paint_caret = r.host.ime_anchor_rect(view.0, view.1).unwrap();
            assert_eq!(paint_caret.origin.y, cap.y0 as f32 - 92.0);
            draft(&mut r, "A9234F");
            assert!(r.host.apply_workspace_property_tab(false));
            assert_eq!(
                r.host.editor_state().ui.property_focus,
                Some(PropertyFocus::StrokeWidth)
            );
            let width_caret = r.host.ime_anchor_rect(view.0, view.1).unwrap();
            assert_eq!(width_caret.origin.y, cap.y0 as f32 - 46.0);
            let mut tinted = original.clone();
            tinted["pages"][0]["children"][0]["children"][index]["stroke"]["fill"][0]["color"] =
                json!("#A9234F");
            assert_eq!(r.document(), tinted);
            assert_eq!(r.history_depths().0, 1);
            draft(&mut r, "18");
            assert!(r.host.apply_send());
            let mut narrowed = tinted.clone();
            narrowed["pages"][0]["children"][0]["children"][index]["stroke"]["thickness"] =
                json!(18.0);
            assert_eq!(r.document(), narrowed);
            assert_eq!(r.history_depths(), (2, 0));
            r.clear_selection();
            let painted = r
                .capture(Some(&format!("r70-colour-and-width-{name}")))
                .unwrap();
            assert_eq!(painted.probes[index * 2][2], 86);
            assert!(r.host.apply_undo());
            assert_eq!(r.document(), tinted);
            assert!(r.host.apply_undo());
            assert_eq!(r.document(), original);
        }
    }
    if provided.is_none() {
        fs::remove_dir_all(out).unwrap();
    }
}
