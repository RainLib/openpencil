//! Exercises the real Native Skia host routes used by the desktop shell.
//! It does not drive an OS window, screen reader or native IME.
use super::*;
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;

const B: &str = "studio-outline-b";
const P: &str = "studio-plain";

fn center(node: &Node) -> Point2D {
    let b = node.bounds().unwrap();
    Point2D::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
}

impl Replay {
    fn focused_node(&mut self, role: Role, label: &str) -> Node {
        let (id, node) = self.a11y(role, label);
        assert_eq!(
            self.host
                .accessibility_tree_update(self.size.0, self.size.1)
                .focus
                .0,
            id,
            "actual AccessKit focus on {label}",
        );
        assert!(self.host.editor_state().ui.property_focus.is_none());
        assert!(!self.host.text_input_focus_active());
        node
    }

    fn edge_key(&mut self, key: &str, shift: bool) {
        assert_eq!(
            self.host
                .apply_editor_navigation_key(key, "", None, (false, shift, false), false),
            Some(true),
            "the shared route consumed {key}",
        );
    }

    pub(super) fn tab_after_weight(&mut self) -> Rect {
        assert!(self.host.apply_workspace_property_tab(false));
        self.focused_node(Role::ComboBox, "Join");
        self.edge_key("Tab", false);
        self.focused_node(Role::ComboBox, "Cap");
        self.edge_key("Tab", false);
        self.anchor(F::FontSize)
    }

    fn choose_edge(&mut self, edge: &str, value: &str) {
        let n = self.a11y(Role::ComboBox, edge).1;
        self.click(center(&n));
        let n = self.a11y(Role::ListBoxOption, value).1;
        self.click(center(&n));
        assert_eq!(
            self.focused_node(Role::ComboBox, edge).is_expanded(),
            Some(false)
        );
    }

    fn assert_edge(&mut self, edge: &str, value: &str) {
        assert_eq!(self.a11y(Role::ComboBox, edge).1.value(), Some(value));
    }
}

#[test]
fn real_mixed_stroke_edges_keyboard_pointer_and_save_across_skia_widths() {
    op_host_native::bundled_design_fonts::register();
    for size in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut r = Replay::from_source(size, STROKE_FIXTURE, "OPENPENCIL_R44_SKIA_DIR");
        r.capture("ready");
        r.host.apply_workspace_fit(size.0, size.1);
        r.layer("Text", false);
        r.layer("Outline A", true);
        r.capture("one-stroke");
        let orig = r.host.editor_state().doc.pages.clone();
        let first_a = r.node(RECT);
        let original_b = r.node(B);
        let protected = [TEXT, P, SPARE].map(|id| r.node(id));
        let width = hit_stroke_width(&mut r, false);
        assert!(r.host.apply_workspace_property_tab(false));
        let join = r.focused_node(Role::ComboBox, "Join");
        assert_eq!(join.value(), Some("Miter"));
        assert_eq!(join.is_expanded(), Some(false));
        r.capture("weight-to-join");
        r.edge_key(" ", false);
        assert_eq!(
            r.focused_node(Role::ListBoxOption, "Miter").is_selected(),
            Some(true)
        );
        r.edge_key("ArrowDown", false);
        assert_eq!(
            r.focused_node(Role::ListBoxOption, "Round").is_selected(),
            Some(false)
        );
        r.capture("join-open");
        r.edge_key("Escape", false);
        assert_eq!(
            r.focused_node(Role::ComboBox, "Join").is_expanded(),
            Some(false)
        );
        assert_eq!(r.selection(), [TEXT, RECT]);
        assert_eq!(r.host.editor_state().doc.pages, orig);
        assert_eq!(r.depths(), 0);

        r.edge_key(" ", false);
        r.edge_key("Tab", false);
        r.focused_node(Role::ComboBox, "Cap");
        r.edge_key("Tab", true);
        r.focused_node(Role::ComboBox, "Join");
        r.edge_key("Tab", false);
        r.focused_node(Role::ComboBox, "Cap");
        r.edge_key("Tab", true);
        r.focused_node(Role::ComboBox, "Join");
        r.edge_key("Tab", true);
        let back = r.anchor(F::StrokeWidth);
        assert_eq!(back.origin.x, width.origin.x);
        assert!(r.host.apply_workspace_property_tab(false));
        r.edge_key(" ", false);
        r.edge_key("ArrowDown", false);
        r.edge_key("Enter", false);
        assert_eq!(
            r.focused_node(Role::ComboBox, "Join").value(),
            Some("Round")
        );
        let mut changed = first_a.clone();
        changed["stroke"]["join"] = json!("round");
        assert_eq!(r.node(RECT), changed);
        assert_eq!(r.node(B), original_b);
        assert_eq!([TEXT, P, SPARE].map(|id| r.node(id)), protected);
        assert_eq!(r.depths(), 1);
        r.choose_edge("Join", "Round");
        assert_eq!(r.depths(), 1, "same choice does not add a transaction");
        assert!(r.host.apply_undo());
        assert_eq!(r.host.editor_state().doc.pages, orig);

        r.layer("Text", false);
        r.layer("Outline B", true);
        hit_stroke_width(&mut r, false);
        assert!(r.host.apply_workspace_property_tab(false));
        r.edge_key("Tab", false);
        r.choose_edge("Cap", "Square");
        r.capture("cap-committed");
        let mut a_square = first_a.clone();
        let mut b_square = original_b.clone();
        a_square["stroke"]["cap"] = json!("square");
        b_square["stroke"]["cap"] = json!("square");
        assert_eq!(r.node(RECT), a_square);
        assert_eq!(r.node(B), b_square);
        assert_eq!([TEXT, P, SPARE].map(|id| r.node(id)), protected);
        assert_eq!(r.depths(), 1);
        assert!(r.host.apply_undo());
        assert_eq!(r.host.editor_state().doc.pages, orig);

        r.layer("Text", false);
        r.layer("Plain", true);
        hit_stroke_width(&mut r, true);
        assert!(r.host.apply_workspace_property_tab(false));
        r.assert_edge("Join", "Mixed");
        r.assert_edge("Cap", "Mixed");
        r.choose_edge("Join", "Bevel");
        r.capture("partial-join");
        for (id, initial) in [(RECT, &first_a), (B, &original_b)] {
            let mut expected = initial.clone();
            expected["stroke"]["join"] = json!("bevel");
            assert_eq!(r.node(id), expected);
        }
        assert_eq!(r.selection(), [TEXT, RECT, B, P]);
        assert_eq!([TEXT, P, SPARE].map(|id| r.node(id)), protected);
        assert_eq!(r.depths(), 1);
        assert!(r.host.apply_undo());
        assert_eq!(r.host.editor_state().doc.pages, orig);

        r.layer("Text", false);
        r.layer("Outline A", true);
        hit_stroke_width(&mut r, false);
        r.draft("0");
        assert!(r.host.apply_workspace_property_tab(false));
        r.choose_edge("Join", "Round");
        r.edge_key("Tab", false);
        r.choose_edge("Cap", "Square");
        r.edge_key("Tab", false);
        let font = r.anchor(F::FontSize);
        assert_eq!(r.seeded(), "16");
        r.draft("24");
        r.tab(F::LineHeight);
        r.draft("150%");
        assert!(r.host.apply_send());
        let mut expected_a = first_a.clone();
        expected_a["stroke"]["thickness"] = json!(0.0);
        expected_a["stroke"]["join"] = json!("round");
        expected_a["stroke"]["cap"] = json!("square");
        assert_eq!(r.node(RECT), expected_a);
        assert_eq!(r.node(TEXT)["fontSize"], 24.0);
        assert_eq!(r.node(TEXT)["lineHeight"], 1.5);
        assert_eq!(r.depths(), 5);

        let expected = r.host.editor_state().doc.pages.clone();
        let source = r.save("edges-saved");
        r.menu("open file", FileAction::Open);
        r.host
            .install_open_document(
                jian_ops_schema::load_str(&source).unwrap().value,
                op_pen_loader::extract_editor_meta(&source),
                Some("mixed-stroke-edges.op".into()),
            )
            .unwrap();
        assert!(r.selection().is_empty());
        assert_eq!(r.depths(), 0);
        assert_eq!(r.host.editor_state().doc.pages, expected);
        r.capture("opened");
        r.layer("Text", false);
        r.layer("Outline A", true);
        hit_stroke_width(&mut r, false);
        assert_eq!(r.seeded(), "0");
        assert!(r.host.apply_workspace_property_tab(false));
        r.assert_edge("Join", "Round");
        r.edge_key("Tab", false);
        r.assert_edge("Cap", "Square");
        r.capture("reopened");
        let receipt = json!({
            "viewport": [size.0,size.1], "dpr": 2, "host": "Native Skia raster",
            "weight": xy(width), "join": join.bounds().map(|b| [b.x0,b.y0,b.x1,b.y1]), "font": xy(font),
            "selected":r.selection(), "historyAfterReopen":r.depths(), "authoredStroke":r.node(RECT)["stroke"],
            "text":{"fontSize":r.node(TEXT)["fontSize"],"leading":r.node(TEXT)["lineHeight"]},
        });
        if let Some(dir) = &r.out {
            fs::write(
                dir.join(format!("{}-receipt.json", size.0)),
                serde_json::to_vec_pretty(&receipt).unwrap(),
            )
            .unwrap();
        }
        println!("{receipt}");
    }
}
