//! Native Skia for the existing-field Path note, not an OS window or picker.

use super::*;
use op_editor_core::{editor_ui_state::FileAction, PropertyFocus};
use op_editor_ui::widgets::file_menu::FILE_MENU_TRIGGER_ID;

const SOURCE: &str =
    include_str!("../../../../docs/testing/fixtures/editor-open-path-alignment.op");
const ROOT: &str = "Root Horizontal";
const PATH: &str = "Open Horizontal";
const TRIGGER: u64 = 2036;
const NOTE: u64 = 2037;
const ROOT_NOTE: &str = "Root note\n第二行";
const CHILD_NOTE: &str = ">Nested note\nFrame context";

struct Scenario {
    r: RailCapture,
    original: Value,
}

impl Scenario {
    fn new(view: (f32, f32), out: PathBuf) -> Self {
        let mut r = RailCapture::new(view, SOURCE, out);
        r.host.apply_workspace_fit(view.0, view.1);
        let original = serde_json::to_value(&r.host.editor_state().doc.pages).unwrap();
        Self { r, original }
    }

    fn node(&mut self, id: u64) -> Option<accesskit::Node> {
        self.r
            .tree()
            .nodes
            .into_iter()
            .find_map(|(key, node)| (key.0 == id).then_some(node))
    }

    fn select(&mut self, label: &str) {
        self.r
            .click(|_, n| n.role() == Role::TreeItem && n.label() == Some(label));
        self.r.wheel(1800.0);
    }

    fn click(&mut self, id: u64) {
        self.r.click(|key, _| key.0 == id);
    }

    fn key(&mut self, key: &str, mods: (bool, bool, bool)) {
        assert_eq!(
            self.r
                .host
                .apply_editor_navigation_key(key, key, None, mods, false),
            Some(true),
            "{key}"
        );
    }

    fn disclosure(&mut self, open: bool) -> accesskit::Node {
        let button = self.node(TRIGGER).unwrap();
        assert_eq!(button.role(), Role::Button);
        assert_eq!(button.label(), Some("Context"));
        assert_eq!(button.is_expanded(), Some(open));
        let b = button.bounds().unwrap();
        assert_eq!((b.y0, b.y1), (127.0, 149.0));
        assert_eq!(
            self.node(2030).unwrap().bounds().unwrap().y0,
            if open { 262.0 } else { 193.0 }
        );
        if !open {
            assert!(self.node(NOTE).is_none());
        }
        button
    }

    fn note(&mut self, text: &str) -> accesskit::Node {
        let field = self.node(NOTE).expect("the expanded, painted note");
        assert_eq!(field.role(), Role::MultilineTextInput);
        assert_eq!(field.label(), Some("Context information"));
        assert_eq!(field.value().unwrap_or(""), text);
        let b = field.bounds().unwrap();
        assert_eq!((b.y0, b.y1), (155.0, 211.0));
        field
    }

    fn focus(&mut self, id: u64) {
        assert_eq!(self.r.tree().focus, AccessId(id));
        assert_eq!(
            self.r.host.editor_state().ui.property_focus,
            (id == NOTE).then_some(PropertyFocus::NodeContext)
        );
    }

    fn types(&mut self, first: &str, next: &str) {
        assert!(self.r.host.apply_ime_commit(first));
        self.key("Enter", (false, false, false));
        assert!(self.r.host.apply_ime_commit(next));
    }

    fn pages(&self, root: Option<&str>, child: Option<&str>) {
        let mut want = self.original.clone();
        if let Some(text) = root {
            want[0]["children"][1]["explain"] = json!(text);
        }
        if let Some(text) = child {
            want[0]["children"][0]["children"][1]["explain"] = json!(text);
        }
        assert_eq!(
            serde_json::to_value(&self.r.host.editor_state().doc.pages).unwrap(),
            want
        );
    }

    fn depth(&self) -> (usize, usize) {
        let h = &self.r.host.editor_state().history;
        (h.past.len(), h.future.len())
    }

    fn save(&mut self) -> String {
        let host = &mut self.r.host;
        assert!(host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
        let id = self
            .r
            .tree()
            .nodes
            .into_iter()
            .find(|(_, n)| n.role() == Role::MenuItem && n.label() == Some("Save"))
            .unwrap()
            .0;
        assert!(self.r.host.apply_a11y_action(id.0, false));
        assert_eq!(
            self.r
                .host
                .editor_state_mut()
                .editor_ui
                .pending_file_action
                .take(),
            Some(FileAction::Save)
        );
        let state = self.r.host.editor_state();
        let mut bytes = Vec::new();
        op_pen_loader::write_source_with_current_schema(
            &mut bytes,
            &serde_json::to_string_pretty(&state.doc).unwrap(),
            op_pen_loader::EditorMeta::from_state(state),
        )
        .unwrap();
        fs::write(
            self.r.out.join(format!("{}-context.op", self.r.view.0)),
            &bytes,
        )
        .unwrap();
        String::from_utf8(bytes).unwrap()
    }

    fn short_expanded_cap(&mut self) -> Value {
        self.r.view = (820.0, 578.0);
        self.r.capture("short-expanded-top");
        self.r.wheel(1800.0);
        assert!(self.node(2025).is_none());
        self.r.wheel(-230.0);
        assert!(self.node(TRIGGER).is_none());
        assert!(self.node(2025).is_none());
        assert!(self.r.host.apply_press(730.75, 546.0, 820.0, 578.0));
        self.r.host.apply_release_with_viewport(820.0, 578.0);
        assert_eq!(
            self.r.host.editor_state().ui.property_focus,
            Some(PropertyFocus::StrokeWidth)
        );
        assert!(self.r.host.apply_workspace_property_tab(false));
        assert_eq!(self.r.tree().focus, AccessId(2025));
        let cap = self.node(2025).unwrap();
        assert_eq!(cap.value(), Some("None"));
        let b = cap.bounds().unwrap();
        assert_eq!([b.x0, b.y0, b.x1, b.y1], [691.5, 542.0, 770.0, 566.0]);
        self.r.capture("short-expanded-tab");
        self.r.view = (820.0, 700.0);
        self.r.capture("regular-size-again");
        self.r.wheel(1800.0);
        json!({"viewport":[820,578],"cap":[b.x0,b.y0,b.x1,b.y1]})
    }
}

#[test]
fn horizontal_path_context_text_draft_cancel_single_undo_and_cold_reopen_skia() {
    #[cfg(feature = "bundled-design-fonts")]
    op_host_native::bundled_design_fonts::register();
    let provided = std::env::var_os("OPENPENCIL_R74_SKIA_DIR");
    let out = provided.as_ref().map_or_else(
        || std::env::temp_dir().join(format!("op-r74-context-{}", std::process::id())),
        PathBuf::from,
    );
    fs::create_dir_all(&out).unwrap();
    for view in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut s = Scenario::new(view, out.clone());
        s.select(ROOT);
        s.disclosure(false);
        s.r.capture("root-closed");
        s.click(TRIGGER);
        s.focus(TRIGGER);
        s.disclosure(true);
        assert!(s.node(2030).unwrap().is_disabled());
        s.key("Tab", (false, false, false));
        s.focus(NOTE);
        let ime = s.r.host.ime_anchor_rect(view.0, view.1).unwrap();
        assert_eq!((ime.origin.y, ime.size.y), (155.0, 56.0));
        s.types("Discard", "不要");
        s.note("Discard\n不要");
        s.r.capture("root-draft");
        s.key("Escape", (false, false, false));
        s.focus(TRIGGER);
        s.note("");
        s.pages(None, None);
        assert_eq!(s.depth(), (0, 0));

        s.click(NOTE);
        s.focus(NOTE);
        s.types("Root note", "第二行");
        s.note(ROOT_NOTE);
        s.key("Enter", (true, false, false));
        s.focus(TRIGGER);
        s.pages(Some(ROOT_NOTE), None);
        s.r.capture("root-saved");
        assert_eq!(s.depth(), (1, 0));
        assert!(s.r.host.apply_undo());
        s.pages(None, None);
        assert_eq!(s.depth(), (0, 1));
        assert!(s.r.host.apply_redo());
        s.pages(Some(ROOT_NOTE), None);

        s.select(PATH);
        s.disclosure(false);
        s.click(TRIGGER);
        assert!(!s.node(2030).unwrap().is_disabled());
        s.key("Tab", (false, false, false));
        s.types("Nested note", "Frame context");
        let b = s.note("Nested note\nFrame context").bounds().unwrap();
        let (x, y) = (b.x0 as f32 + 8.0, b.y0 as f32 + 8.0);
        assert!(s.r.host.apply_press(x, y, view.0, view.1));
        s.r.host.apply_release_with_viewport(view.0, view.1);
        assert!(s.r.host.apply_text('>'));
        s.note(CHILD_NOTE);
        assert_eq!(s.depth(), (1, 0));
        s.select(ROOT);
        s.disclosure(true);
        s.note(ROOT_NOTE);
        s.pages(Some(ROOT_NOTE), Some(CHILD_NOTE));
        assert_eq!(s.depth(), (2, 0));
        assert!(s.r.host.apply_undo());
        s.pages(Some(ROOT_NOTE), None);
        assert!(s.r.host.apply_redo());
        s.pages(Some(ROOT_NOTE), Some(CHILD_NOTE));
        s.select(PATH);
        s.disclosure(true);
        s.note(CHILD_NOTE);
        s.r.capture("nested-saved");
        s.click(TRIGGER);
        s.disclosure(false);
        s.r.capture("nested-collapsed");
        s.key("Enter", (false, false, false));
        s.note(CHILD_NOTE);
        assert!(s.r.host.apply_a11y_action(NOTE, true));
        s.focus(NOTE);
        s.key("Tab", (false, true, false));
        s.focus(TRIGGER);
        assert_eq!(s.depth(), (2, 0));
        let short = (view.0 == 820.0).then(|| s.short_expanded_cap());

        for label in ["Filled Rectangle", "Open Diagonal"] {
            s.select(label);
            assert!(s.node(TRIGGER).is_none());
            assert!(s.node(NOTE).is_none());
        }
        s.select(PATH);
        s.r.host.set_modifier_shift(true);
        s.r.click(|_, n| n.role() == Role::TreeItem && n.label() == Some(ROOT));
        s.r.host.set_modifier_shift(false);
        assert!(s.r.host.editor_state().selection_count() > 1);
        assert!(s.node(TRIGGER).is_none());
        let saved = s.save();
        let mut cold = Scenario::new(view, out.clone());
        cold.r
            .host
            .install_open_document(
                op_pen_loader::load_canonical(&saved).unwrap().value,
                op_pen_loader::extract_editor_meta(&saved),
                Some("r74-cold.op".into()),
            )
            .unwrap();
        cold.r
            .host
            .editor_state_mut()
            .editor_ui
            .set_host_locale_override(Some(Locale::EnUs));
        cold.r
            .host
            .editor_state_mut()
            .editor_ui
            .set_host_theme_override(Some(ThemeMode::Dark));
        cold.r.host.apply_workspace_fit(view.0, view.1);
        cold.r.capture("cold-ready");
        assert_eq!(cold.depth(), (0, 0));
        cold.pages(Some(ROOT_NOTE), Some(CHILD_NOTE));
        for (label, text, stage) in [
            (ROOT, ROOT_NOTE, "cold-root"),
            (PATH, CHILD_NOTE, "cold-nested"),
        ] {
            cold.select(label);
            cold.disclosure(true);
            cold.note(text);
            cold.r.capture(stage);
        }
        fs::write(out.join(format!("{}-context.json",view.0)),serde_json::to_vec_pretty(&json!({"viewport":[view.0,view.1],"dpr":2,"notes":[ROOT_NOTE,CHILD_NOTE],"alignmentY":[193,262],"short":short,"exactUndoRedo":true,"nativeHostCold":true})).unwrap()).unwrap();
    }
    if provided.is_none() {
        fs::remove_dir_all(out).unwrap();
    }
}
