//! R66 shares the R60 fixture, real input routes, and raster Skia host.
use super::*;
use op_editor_core::{PenNodeExt, PropertyFocus};
use serde_json::{json, Value};

fn observe(host: &mut WidgetHostNative, view: (f32, f32)) -> Value {
    let tree = tree(host, view);
    let state = host.editor_state();
    let v = state.viewport;
    let inspector = tree.nodes.iter().find(|(id, _)| id.0 == 2000);
    json!({
        "viewport": {"pan": [v.pan_x, v.pan_y], "zoom": v.zoom},
        "selectedIds": state.selection.set.iter().map(|id| id.as_str()).collect::<Vec<_>>(),
        "anchor": state.selection.anchor.as_str(),
        "focus": active(&tree),
        "inspector": inspector.and_then(|(_, n)| n.label()),
        "inspectorProperty": state.ui.property_focus.map(|field| format!("{field:?}")),
        "order": op_editor_core::preview_slideshow::active_page_boards(state),
        "history": state.history.past.len(),
    })
}

fn selected(host: &WidgetHostNative, ids: &[&str]) {
    assert_eq!(
        host.editor_state()
            .selection
            .set
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ids
    );
}

#[test]
fn r66_only_completed_plain_clicks_change_the_document_selection() {
    for view in VIEWS {
        let mut host = new_host(false);
        host.editor_state_mut().clear_selection();
        paint(&mut host, view, "r66-none");
        let old = host.editor_state().doc.clone();
        let mut trace = serde_json::Map::new();
        let initial_tree = tree(&mut host, view);
        let a = center(named(&initial_tree, "R48 A").1);
        let c = center(named(&initial_tree, "R48 C").1);
        let empty = host.editor_state().viewport;
        assert!(host.apply_cursor_move(a.x, a.y));
        selected(&host, &[]);
        assert!(host.apply_press(a.x, a.y, view.0, view.1));
        selected(&host, &[]);
        assert_eq!(host.editor_state().viewport, empty);
        trace.insert("downA".into(), observe(&mut host, view));
        assert!(host.apply_release_with_viewport(view.0, view.1));
        selected(&host, &["r48-a"]);
        assert_ne!(host.editor_state().viewport, empty);
        trace.insert("releaseA".into(), observe(&mut host, view));
        let a_pose = host.editor_state().viewport;
        let mut a_frame = paint(&mut host, view, "r66-press-a");
        let a_center =
            Point2D::new(1285.0, 265.0) * a_pose.zoom + Point2D::new(a_pose.pan_x, a_pose.pan_y);
        assert_eq!(pixel(&mut a_frame, a_center.x, a_center.y), [242, 114, 100]);
        pointer(&mut host, view, a);
        selected(&host, &["r48-a"]);
        assert_eq!(host.editor_state().viewport, a_pose);
        trace.insert("sameA".into(), observe(&mut host, view));

        assert!(host.apply_press(c.x, c.y, view.0, view.1));
        selected(&host, &["r48-a"]);
        assert!(host.apply_cursor_move(407.0, c.y));
        assert!(host.apply_release_with_viewport(view.0, view.1));
        selected(&host, &["r48-a"]);
        assert_eq!(host.editor_state().viewport, a_pose);
        trace.insert("cancel".into(), observe(&mut host, view));
        pointer(&mut host, view, c);
        selected(&host, &["r48-c"]);
        assert_eq!(
            host.editor_state()
                .selected_node()
                .unwrap()
                .base()
                .name
                .as_deref(),
            Some("R48 C")
        );
        let c_pose = host.editor_state().viewport;
        let mut c_frame = paint(&mut host, view, "r66-switch-c");
        let c_center =
            Point2D::new(320.0, 1125.0) * c_pose.zoom + Point2D::new(c_pose.pan_x, c_pose.pan_y);
        assert_eq!(pixel(&mut c_frame, c_center.x, c_center.y), [112, 169, 248]);
        assert_eq!(active(&tree(&mut host, view)), Some("R48 C"));
        assert_eq!(host.editor_state().doc, old);
        assert!(host.editor_state().history.past.is_empty());
        trace.insert("clickC".into(), observe(&mut host, view));

        assert!(host.apply_slides_key("Tab", false));
        assert_eq!(active(&tree(&mut host, view)), Some("Present"));
        assert!(host.apply_slides_key("Tab", false));
        assert_eq!(active(&tree(&mut host, view)), Some("Export PDF"));
        selected(&host, &["r48-c"]);
        assert_eq!(host.editor_state().viewport, c_pose);
        trace.insert("tab".into(), observe(&mut host, view));

        assert!(host.apply_slides_key("Enter", false));
        assert!(host.apply_slides_key("Escape", false));
        assert_eq!(active(&tree(&mut host, view)), Some("Export PDF"));
        selected(&host, &["r48-c"]);
        trace.insert("escPdf".into(), observe(&mut host, view));
        assert!(host.apply_slides_key("Enter", false));
        let menu = tree(&mut host, view);
        pointer(
            &mut host,
            view,
            center(named(&menu, "Export selected slides (1)").1),
        );
        assert_eq!(
            host.editor_state_mut().editor_ui.pending_file_action.take(),
            Some(FileAction::ExportDeckPdfSelection)
        );
        assert_eq!(
            op_editor_core::preview_slideshow::selected_page_boards(host.editor_state()),
            ["r48-c"]
        );

        let editor = tree(&mut host, view);
        pointer(&mut host, view, center(named(&editor, "Present").1));
        assert_eq!(
            host.editor_state()
                .preview_slideshow()
                .unwrap()
                .current_board(),
            Some("r48-c")
        );
        let mut stage = paint(&mut host, view, "r66-present-c");
        assert_eq!(
            pixel(&mut stage, view.0 * 0.5, view.1 * 0.5),
            [112, 169, 248]
        );
        trace.insert(
            "stage".into(),
            json!({"board":"r48-c","center":[112,169,248]}),
        );
        assert!(host.apply_escape());
        selected(&host, &["r48-c"]);
        assert_eq!(host.editor_state().viewport, c_pose);
        paint(&mut host, view, "r66-return-c");
        trace.insert("return".into(), observe(&mut host, view));

        let props = tree(&mut host, view)
            .nodes
            .into_iter()
            .find(|(id, _)| id.0 == 2000)
            .unwrap()
            .1;
        assert_eq!(props.label(), Some("Frame"));
        let r = props.bounds().unwrap();
        assert!(host.apply_press(r.x0 as f32 + 74.0, r.y0 as f32 + 20.0, view.0, view.1));
        // A text input takes focus on press, but has no drag to consume on release.
        host.apply_release_with_viewport(view.0, view.1);
        assert_eq!(
            host.editor_state().ui.property_focus,
            Some(PropertyFocus::NodeName)
        );
        trace.insert("inspector".into(), observe(&mut host, view));
        assert!(host.apply_escape());
        selected(&host, &["r48-c"]);

        pointer(&mut host, view, c);
        // Modified arrows keep the old roving focus without selection.
        assert!(host.apply_slides_key("ArrowUp", true));
        assert_eq!(active(&tree(&mut host, view)), Some("R48 A"));
        assert!(host.apply_slides_key("Enter", false));
        selected(&host, &["r48-c"]);
        assert_ne!(
            host.editor_state().viewport,
            c_pose,
            "old keyboard framing remains"
        );
        trace.insert("keys".into(), observe(&mut host, view));
        host.set_modifier_shift(true);
        pointer(&mut host, view, a);
        host.set_modifier_shift(false);
        selected(&host, &["r48-c"]);

        pointer(&mut host, view, c);
        let c_pose = host.editor_state().viewport;
        assert!(host.apply_press(a.x, a.y, view.0, view.1));
        assert!(host.apply_cursor_move(c.x, c.y + 37.0));
        selected(&host, &["r48-c"]);
        assert!(host.apply_release_with_viewport(view.0, view.1));
        selected(&host, &["r48-c"]);
        assert_eq!(host.editor_state().viewport, c_pose);
        assert_eq!(
            op_editor_core::preview_slideshow::active_page_boards(host.editor_state()),
            ["r48-c", "r48-a", "r48-b"]
        );
        assert_eq!(host.editor_state().history.past.len(), 1);
        trace.insert("reorder".into(), observe(&mut host, view));
        assert!(host.apply_undo());
        assert_eq!(host.editor_state().doc, old);
        assert!(host.apply_escape());
        selected(&host, &[]);
        trace.insert("escRow".into(), observe(&mut host, view));
        if let Some(out) = std::env::var_os("OPENPENCIL_R60_NATIVE_OUT") {
            std::fs::write(
                std::path::PathBuf::from(out).join(format!("{}-r66.json", view.0)),
                serde_json::to_string_pretty(&trace).unwrap(),
            )
            .unwrap();
        }
    }
}
