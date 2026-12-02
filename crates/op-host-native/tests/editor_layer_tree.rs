//! Native widget host + Skia evidence. This is not a system window test.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use accesskit::{Rect, Role};
use op_editor_core::{EditorState, Locale, NodeId, PenNodeExt};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::json;

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-layer-tree.op");
type Size = (f32, f32);

fn frame(host: &mut WidgetHostNative, (w, h): Size, now: u64) -> skia_safe::Image {
    host.set_now_ms(now);
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        w,
        h,
    );
    surface.image_snapshot()
}

fn artifact(image: &skia_safe::Image, width: f32, name: &str) {
    if let Some(dir) = std::env::var_os("OPENPENCIL_R12_SKIA_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = image
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{width}-{name}.png")), png.as_bytes()).unwrap();
    }
}

fn bounds(host: &mut WidgetHostNative, size: Size, name: &str) -> Option<Rect> {
    host.accessibility_tree_update(size.0, size.1)
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::TreeItem && node.label() == Some(name))
        .and_then(|(_, node)| node.bounds())
}

fn middle(row: Rect, fraction: f64) -> (f32, f32) {
    (
        ((row.x0 + row.x1) * 0.5) as f32,
        (row.y0 + (row.y1 - row.y0) * fraction) as f32,
    )
}

fn press(host: &mut WidgetHostNative, size: Size, now: u64, at: (f32, f32)) {
    host.set_now_ms(now);
    host.apply_cursor_move(at.0, at.1);
    assert!(host.apply_press(at.0, at.1, size.0, size.1));
}

fn click(host: &mut WidgetHostNative, size: Size, now: u64, at: (f32, f32)) {
    press(host, size, now, at);
    host.apply_release_with_viewport(size.0, size.1);
}

fn children(host: &WidgetHostNative, parent: &str) -> Vec<String> {
    op_editor_core::walkers::find_node(host.editor_state().active_children(), &NodeId::new(parent))
        .unwrap()
        .children()
        .unwrap()
        .iter()
        .map(|child| child.id_str().to_owned())
        .collect()
}

#[test]
fn expanded_tree_range_and_stable_sibling_drop_keep_shared_history_exact() {
    for size in [(1298.0, 1029.0), (820.0, 760.0)] {
        let doc = jian_ops_schema::load_str(FIXTURE).unwrap().value;
        let mut state = EditorState::from_document(doc);
        state.editor_ui.home.hide();
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        host.editor_state_mut()
            .editor_ui
            .set_host_locale_override(Some(Locale::EnUs));
        frame(&mut host, size, 1000);
        let parent = bounds(&mut host, size, "Stack A").unwrap();
        let chevron = (parent.x0 as f32 + 26.0, middle(parent, 0.5).1);
        if bounds(&mut host, size, "Amber").is_some() {
            click(&mut host, size, 1200, chevron);
            frame(&mut host, size, 1217);
            assert!(bounds(&mut host, size, "Amber").is_none());
        }
        click(&mut host, size, 1600, chevron);
        frame(&mut host, size, 1617);

        let amber = bounds(&mut host, size, "Amber").unwrap();
        let mint = bounds(&mut host, size, "Mint").unwrap();
        let violet = bounds(&mut host, size, "Violet").unwrap();
        // AccessKit projects the inset row card on the 28 px row pitch.
        assert_eq!((amber.y1 - amber.y0, mint.y0 - amber.y0), (24.0, 28.0));
        click(&mut host, size, 2000, middle(amber, 0.5));
        host.set_modifier_shift(true);
        click(&mut host, size, 2080, middle(violet, 0.5));
        // A Shift click on an already selected row does not rename or toggle it.
        click(&mut host, size, 2160, middle(violet, 0.5));
        host.set_modifier_shift(false);
        artifact(&frame(&mut host, size, 2200), size.0, "range");
        let ids = || ["leaf-a", "leaf-b", "leaf-c"];
        let selected = host.editor_state().selection.set.clone();
        assert_eq!(
            selected.iter().map(NodeId::as_str).collect::<Vec<_>>(),
            ids()
        );
        assert!(host.editor_state().ui.layer_rename.is_none());
        let inspector = host.accessibility_tree_update(size.0, size.1);
        assert!(inspector
            .nodes
            .iter()
            .any(|(id, node)| id.0 == 2000 && node.label() == Some("3 items")));
        assert_eq!(host.editor_state().ui.active_page_index, 0);
        assert!(host.editor_state().editor_ui.entered_container.is_none());
        let before = host.editor_state().history.past.len();
        assert_eq!(before, 0);

        press(&mut host, size, 2600, middle(amber, 0.5));
        let to = middle(violet, 0.84);
        host.apply_cursor_move(to.0, to.1);
        let mid = frame(&mut host, size, 2625);
        assert_eq!(bounds(&mut host, size, "Violet"), Some(violet));
        assert_eq!(
            children(&host, "stack-a"),
            ids(),
            "do not mutate during a drag"
        );
        let color = mid.peek_pixels().unwrap().get_color((
            ((violet.x1 - 50.0) * 2.0) as i32,
            ((violet.y1 + 2.0) * 2.0) as i32,
        ));
        assert_eq!((color.r(), color.g(), color.b()), (64, 115, 229));
        let outline = mid.peek_pixels().unwrap().get_color((
            ((parent.x1 - 50.0) * 2.0) as i32,
            ((parent.y0 - 2.0) * 2.0) as i32,
        ));
        assert_eq!((outline.r(), outline.g(), outline.b()), (64, 115, 229));
        artifact(&mid, size.0, "drop-guide");
        assert!(host.apply_release_with_viewport(size.0, size.1));
        assert_eq!(children(&host, "stack-a"), ["leaf-b", "leaf-c", "leaf-a"]);
        let applied = host.editor_state().history.past.len();
        assert_eq!(applied, 1);
        assert!(host.apply_undo());
        assert_eq!(children(&host, "stack-a"), ids());
        let undone = host.editor_state().history.past.len();
        assert_eq!(undone, 0);

        // An adjacent no-op and an attempted cycle preserve order and the redo.
        frame(&mut host, size, 2900);
        press(&mut host, size, 3100, middle(violet, 0.5));
        let to = middle(mint, 0.83);
        host.apply_cursor_move(to.0, to.1);
        assert!(host.apply_release_with_viewport(size.0, size.1));
        press(&mut host, size, 3600, middle(parent, 0.5));
        let to = middle(mint, 0.5);
        host.apply_cursor_move(to.0, to.1);
        let blocked = frame(&mut host, size, 3625);
        artifact(&blocked, size.0, "cycle-blocked");
        assert!(host.apply_release_with_viewport(size.0, size.1));
        assert_eq!(children(&host, "stack-a"), ids());
        assert!(children(&host, "stack-b").is_empty());
        assert_eq!(host.editor_state().history.past.len(), 0);
        assert_eq!(host.editor_state().history.future.len(), 1);
        assert_eq!(
            host.editor_state().doc.pages.as_ref().unwrap()[1].id,
            "unrelated"
        );
        println!(
            "{}",
            json!({
                "view":[size.0,size.1],"dpr":2,"selected":selected.iter().map(NodeId::as_str).collect::<Vec<_>>(),"scope":{"page":"layers","entered":null},
                "sameParent":"stack-a","initial":["leaf-a","leaf-b","leaf-c"],
                "moved":["leaf-b","leaf-c","leaf-a"],"afterUndo":children(&host,"stack-a"),
                "undoCounts":[before,applied,undone],"cycleRejected":true,"redoStillAvailable":true
            })
        );
    }
}
