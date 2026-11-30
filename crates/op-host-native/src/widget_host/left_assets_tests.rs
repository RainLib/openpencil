use super::WidgetHostNative;
use op_editor_core::{EditorState, Locale, NodeId, PenNodeExt, Viewport};
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
use op_editor_ui::widgets::host_canvas_geometry as geometry;
use op_editor_ui::workspace_accessibility::{COMPONENTS_TAB_ID, LIBRARIES_TAB_ID};
use op_editor_ui::Point2D;

const FIXTURE: &str = include_str!("../../../../docs/testing/fixtures/editor-left-assets.op");
const W: f32 = 820.0;
const H: f32 = 760.0;

fn host() -> WidgetHostNative {
    let document = jian_ops_schema::load_str(FIXTURE).unwrap().value;
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(document));
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.home.hide();
    ui.locale = Locale::EnUs;
    ui.sidebar_open = true;
    host
}

fn target(host: &mut WidgetHostNative, label: &str) -> (u64, Point2D) {
    host.accessibility_tree_update(W, H)
        .nodes
        .into_iter()
        .find_map(|(id, node)| {
            let bounds = node.bounds()?;
            (node.label() == Some(label)).then_some((
                id.0,
                Point2D::new(
                    ((bounds.x0 + bounds.x1) * 0.5) as f32,
                    ((bounds.y0 + bounds.y1) * 0.5) as f32,
                ),
            ))
        })
        .unwrap_or_else(|| panic!("missing accessible {label}"))
}

fn click(host: &mut WidgetHostNative, point: Point2D) {
    assert!(host.apply_press(point.x, point.y, W, H));
    host.apply_release_with_viewport(W, H);
}

#[test]
fn native_components_paint_the_same_variant_before_and_after_visiting_the_source() {
    use crate::backend::{
        decode_raster_capped, NativeBackend, NativeFrameBackend, NativeFrameResources,
    };
    use op_editor_ui::widgets::canvas_viewport_image::{
        cached_bytes_for, mark_decode_done, take_pending_decodes,
    };

    let doc = jian_ops_schema::load_str(include_str!(
        "../../../../docs/testing/r272-cross-page-components/cross-page.op"
    ))
    .unwrap()
    .value;
    let mut host = WidgetHostNative::new();
    assert!(host.install_imported_state(EditorState::from_document(doc)));
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.home.hide();
    ui.locale = Locale::EnUs;
    ui.sidebar_open = true;
    ui.reduced_motion = true;
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    assert_eq!(
        host.editor_state().editor_ui.slides_panel.tab,
        op_editor_core::LeftPanelTab::Components
    );
    assert!(!host.editor_state().editor_ui.missing_fonts_modal_open);
    let (_, search) = target(&mut host, "Search components");
    click(&mut host, search);
    assert!(host.apply_ime_commit("Variants"));
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(1.0));
    let crop = |host: &mut WidgetHostNative| {
        let (_, middle) = target(host, "Insert instance: Variants");
        let mut surface = skia_safe::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
        host.paint(
            &mut NativeFrameBackend::from_surface(&resources, &mut surface),
            W,
            H,
        );
        let pixels = surface.peek_pixels().unwrap();
        let mut colors = Vec::new();
        for dy in -50..28 {
            for dx in -70..71 {
                let c = pixels.get_color((middle.x as i32 + dx, middle.y as i32 + dy));
                colors.push([c.r(), c.g(), c.b()]);
            }
        }
        colors
    };
    assert!(host.editor_state().active_children().is_empty());
    // Consume the same decode requests the desktop event loop services,
    // without allowing a visit to the source page to warm the image cache.
    let before_decode = crop(&mut host);
    let jobs = take_pending_decodes(16);
    assert!(
        !jobs.is_empty(),
        "the off-page paint requested its source image"
    );
    for job in jobs {
        if let Some((image, edge)) =
            cached_bytes_for(job.id).and_then(|bytes| decode_raster_capped(&bytes, job.max_edge_px))
        {
            resources
                .backend_mut()
                .install_raster_image(job.id, image, edge);
        }
        mark_decode_done(job.id);
    }
    let off_page = crop(&mut host);
    assert!(off_page != before_decode);
    assert!(host.editor_state_mut().set_active_page(1));
    let active = crop(&mut host);
    assert!(
        active == off_page,
        "the native preview must be pixel-identical on both pages"
    );
    assert!(off_page.contains(&[22, 95, 206]));
    let closest = off_page.iter().min_by_key(|c| {
        c[0].abs_diff(255) as u16 + c[1].abs_diff(132) as u16 + c[2].abs_diff(42) as u16
    });
    assert!(
        off_page.contains(&[255, 132, 42]),
        "the image is not a generic fallback icon, closest {closest:?}"
    );
    assert!(
        off_page.contains(&[52, 213, 141]),
        "the referenced badge is painted"
    );
}

#[test]
fn linked_library_picker_routes_click_tab_space_and_ax_without_committing_a_draft() {
    use op_editor_core::editor_ui_state::left_assets::{
        LinkedLibraryPickRequest::Add, LinkedLibraryPickScope,
    };

    let mut host = host();
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(LIBRARIES_TAB_ID, false));
    let scope = LinkedLibraryPickScope {
        document_epoch: host.document_epoch(),
        generation: host.editor_state().document_generation(),
        ticket: 7,
    };
    host.editor_state_mut()
        .editor_ui
        .left_assets
        .set_link_picker(Some(scope));
    let (button, point) = target(&mut host, "Add linked Pen library");
    assert_ne!(button, target(&mut host, "Import UI kit").0);
    let take = |host: &mut WidgetHostNative| {
        host.editor_state_mut()
            .editor_ui
            .left_assets
            .take_link_pick_request()
    };
    assert!(host.apply_a11y_action(LIBRARIES_TAB_ID, true));
    let key = |host: &mut WidgetHostNative, key| {
        host.apply_editor_navigation_key(key, "", None, (false, false, false), false)
    };
    assert_eq!(key(&mut host, "Tab"), Some(true));
    assert_eq!(host.accessibility_tree_update(W, H).focus.0, button);
    assert_eq!(take(&mut host), None);
    assert_eq!(key(&mut host, " "), Some(true));
    assert_eq!(take(&mut host), Some(Add(scope)));

    let state = host.editor_state_mut();
    assert!(state.start_rename_layer(NodeId::new("board")));
    state
        .ui
        .layer_rename
        .as_mut()
        .unwrap()
        .input
        .set_text("Uncommitted rename");
    let revision = state.document_revision();
    click(&mut host, point);
    assert_eq!(take(&mut host), Some(Add(scope)));
    assert_eq!(host.editor_state().document_revision(), revision);
    assert_eq!(
        host.editor_state()
            .ui
            .layer_rename
            .as_ref()
            .unwrap()
            .input
            .text(),
        "Uncommitted rename"
    );
    assert!(host.apply_a11y_action(button, true));
    assert_eq!(take(&mut host), None);
    assert!(host.apply_a11y_action(button, false));
    assert_eq!(take(&mut host), Some(Add(scope)));
    assert_eq!(host.editor_state().document_revision(), revision);
    assert!(host
        .editor_state()
        .editor_ui
        .component_browser_kit_request
        .is_none());

    host.editor_state_mut()
        .editor_ui
        .left_assets
        .set_link_picker(Some(LinkedLibraryPickScope { ticket: 8, ..scope }));
    assert!(
        !host.apply_a11y_action(button, false),
        "a stale AX ID cannot reopen the picker"
    );
    assert_eq!(take(&mut host), None);
}

#[test]
fn linked_libraries_are_distinct_from_kits_and_support_search_tap_and_drag() {
    use jian_ops_schema::node::PenNode;
    use op_editor_core::editor_ui_state::left_assets::{LinkedAssetComponent, LinkedAssetLibrary};

    let mut host = host();
    let library = |alias: &str, available: bool| LinkedAssetLibrary {
        alias: alias.into(),
        relative_uri: format!("{alias}.lib.pen"),
        available,
        components: if available {
            vec![LinkedAssetComponent {
                target: format!("{alias}:card"),
                name: "Card / Announce".into(),
                width: 160.0,
                height: 80.0,
            }]
        } else {
            vec![]
        },
    };
    host.bind_linked_pen_projection(
        |_| (None, false),
        vec![
            library("brand", true),
            library("other", true),
            library("gone", false),
        ],
    );
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(LIBRARIES_TAB_ID, false));
    let (status, _) = target(&mut host, "gone.lib.pen (gone) · Unavailable");
    assert!(!host.apply_a11y_action(status, false));
    target(&mut host, "brand.lib.pen (brand) · 1");
    target(&mut host, "Import UI kit");
    let before = host.editor_state().doc.clone();
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    let (_, search) = target(&mut host, "Search components");
    click(&mut host, search);
    assert!(host.apply_ime_commit("BRAND announce"));
    let matching = host.accessibility_tree_update(W, H);
    assert!(matching
        .nodes
        .iter()
        .any(|(_, n)| n.description() == Some("brand:card")));
    assert!(!matching
        .nodes
        .iter()
        .any(|(_, n)| n.description() == Some("other:card")));

    let (row, point) = target(&mut host, "Insert instance: Card / Announce");
    let center = geometry::canvas_centre_doc_point(host.editor_state(), W, H);
    assert!(host.apply_a11y_action(row, false));
    let assert_ref = |host: &WidgetHostNative, center: Point2D| {
        let PenNode::Ref(reference) = host.editor_state().selected_node().unwrap() else {
            panic!("the active layer must stay a reference");
        };
        assert_eq!(reference.target, "brand:card");
        assert_eq!(reference.base.name.as_deref(), Some("Card / Announce"));
        assert_eq!(reference.base.x, Some(f64::from(center.x) - 80.0));
        assert_eq!(reference.base.y, Some(f64::from(center.y) - 40.0));
        assert!(reference.children.is_none());
    };
    assert_ref(&host, center);
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, before);
    assert!(!host.apply_undo());

    let drop = Point2D::new(510.0, 321.5);
    let center = geometry::canvas_doc_point(host.editor_state(), drop.x, drop.y, W, H).unwrap();
    assert!(host.apply_press(point.x, point.y, W, H));
    assert!(host.apply_cursor_move(drop.x, drop.y));
    assert_eq!(host.editor_state().doc, before);
    assert!(host.apply_release_with_viewport(W, H));
    assert_ref(&host, center);
    let placed = host.editor_state().doc.clone();
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, before);
    assert!(host.apply_redo());
    assert_eq!(host.editor_state().doc, placed);

    // Replacing the document is not allowed to mount the old provider rows,
    // regardless of reused authored IDs or retained app-level kits.
    let fixture = jian_ops_schema::load_str(FIXTURE).unwrap().value;
    host.install_open_document(fixture, None, None).unwrap();
    assert!(!host.has_linked_pen_projection());
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    assert!(!host
        .accessibility_tree_update(W, H)
        .nodes
        .iter()
        .any(|(_, n)| {
            n.description() == Some("brand:card")
                || n.label() == Some("Insert instance: Card / Announce")
        }));
}

#[test]
fn a_variant_grid_card_inserts_the_default_link_and_keeps_the_new_origin_selected() {
    use jian_ops_schema::node::PenNode;
    let mut host = host();
    let state = host.editor_state_mut();
    assert!(state.set_active_page(1));
    state.set_single_selection(NodeId::new("primary-cta"));
    let group = state.create_component_variant_set().unwrap();
    let focus = state.selection.anchor.clone();
    let before = state.doc.clone();
    let update = host.accessibility_tree_update(W, H);
    assert!(!update.nodes.is_empty());
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    let (card, point) = target(&mut host, "Insert instance: Variants");
    assert!(!host
        .accessibility_tree_update(W, H)
        .nodes
        .iter()
        .any(|(_, node)| node
            .label()
            .is_some_and(|label| label.starts_with("Insert instance: Button / Primary"))));
    click(&mut host, point);
    let state = host.editor_state();
    assert_eq!(state.selection.anchor, focus);
    assert!(matches!(&state.active_children()[0], PenNode::Ref(r) if r.target == "primary-cta"));
    assert!(state
        .active_children()
        .iter()
        .any(|node| node.id_str() == group.as_str()));
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, before);
    assert!(host.apply_a11y_action(card, false));
    assert!(
        matches!(&host.editor_state().active_children()[0], PenNode::Ref(r) if r.target == "primary-cta")
    );
}

#[test]
fn asset_pointer_and_keyboard_routes_insert_only_the_explicit_linked_origin() {
    let mut host = host();
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    let (_, search) = target(&mut host, "Search components");
    click(&mut host, search);
    assert!(host.apply_ime_commit("pRiMaRy"));
    let (origin, point) = target(&mut host, "Insert instance: Button / Primary");
    let update = host.accessibility_tree_update(W, H);
    assert!(!update
        .nodes
        .iter()
        .any(|(id, node)| id.0 == 1000
            || node.label() == Some("Insert instance: Button / Secondary")));
    let old_doc = host.editor_state().doc.clone();
    assert!(host.apply_press(point.x, point.y, W, H));
    assert_eq!(host.editor_state().doc, old_doc);
    host.apply_cursor_move(point.x, point.y + 70.0);
    host.apply_release_with_viewport(W, H);
    assert_eq!(host.editor_state().doc, old_doc);

    assert!(host.apply_a11y_action(origin, true));
    assert_eq!(host.editor_state().doc, old_doc);
    assert_eq!(
        NavigationHost::apply_editor_navigation_key(
            &mut host,
            "Enter",
            "Enter",
            None,
            (false, false, false),
            false
        ),
        Some(true)
    );
    let selected = host.editor_state().selected_node().unwrap();
    assert_eq!(selected.base().name.as_deref(), Some("Button / Primary"));
    assert!(
        matches!(selected, jian_ops_schema::node::PenNode::Ref(reference) if reference.target == "primary-cta")
    );
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, old_doc);
    assert!(!host.apply_undo());

    assert!(host.apply_a11y_action(LIBRARIES_TAB_ID, false));
    assert!(
        !host.apply_a11y_action(origin, false),
        "stale origin id cannot act in Libraries"
    );
    let (_, kit) = target(&mut host, "Browse kit: OpenPencil Starter");
    assert!(host.apply_press(kit.x, kit.y, W, H));
    assert!(!host.component_placement_captured(), "kit rows remain taps");
    host.apply_cursor_move(510.0, 321.5);
    host.apply_release_with_viewport(W, H);
    assert!(!host.editor_state().editor_ui.component_browser_open);
    assert_eq!(host.editor_state().doc, old_doc);
    click(&mut host, kit);
    assert!(host.editor_state().editor_ui.component_browser_open);
    assert_eq!(
        host.editor_state()
            .editor_ui
            .component_browser_kit_id
            .as_deref(),
        Some("openpencil-starter")
    );
    assert_eq!(host.editor_state().doc, old_doc);
}

#[test]
fn preview_never_routes_a_prior_asset_control_to_the_document() {
    let mut host = host();
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    let (origin, point) = target(&mut host, "Insert instance: Button / Primary");
    let before = host.editor_state().doc.clone();
    host.editor_state_mut()
        .set_single_selection(NodeId::new("board"));
    assert!(host.toggle_preview_with_cached_viewport());
    let update = host.accessibility_tree_update(W, H);
    assert!(!update
        .nodes
        .iter()
        .any(|(id, _)| matches!(id.0, COMPONENTS_TAB_ID | LIBRARIES_TAB_ID) || id.0 == origin));
    assert!(!host.apply_a11y_action(origin, false));
    host.apply_press(point.x, point.y, W, H);
    host.apply_release_with_viewport(W, H);
    assert_eq!(host.editor_state().doc, before);
}

fn primary_origin(host: &mut WidgetHostNative) -> Point2D {
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    target(host, "Insert instance: Button / Primary").1
}

fn assert_instance_center(host: &WidgetHostNative, center: Point2D) {
    use jian_ops_schema::node::PenNode;
    let state = host.editor_state();
    let PenNode::Ref(reference) = state.selected_node().expect("select the placed instance") else {
        panic!("must select an authored Ref");
    };
    assert_eq!(reference.target, "primary-cta");
    assert_eq!(reference.base.x, Some(f64::from(center.x) - 63.0));
    assert_eq!(reference.base.y, Some(f64::from(center.y) - 21.0));
    assert!(reference.children.is_none());
    assert_eq!(
        state
            .active_children()
            .iter()
            .filter(|node| matches!(node, PenNode::Ref(_)))
            .count(),
        1
    );
}

#[test]
fn component_drag_places_at_the_pointer_with_pan_and_zoom_but_tap_stays_centered() {
    let mut host = host();
    let origin = primary_origin(&mut host);
    let viewport = Viewport {
        pan_x: -113.5,
        pan_y: 73.5,
        zoom: 2.0,
    };
    host.editor_state_mut().viewport = viewport;
    let before = host.editor_state().doc.clone();
    let drop = Point2D::new(510.0, 321.5);
    assert!(geometry::over_canvas(
        host.editor_state(),
        drop.x,
        drop.y,
        W,
        H
    ));
    assert!(host.apply_press(origin.x, origin.y, W, H));
    assert!(host.apply_cursor_move(drop.x, drop.y));
    assert_eq!(host.editor_state().doc, before);
    assert_eq!(host.editor_state().viewport, viewport);

    assert!(host.apply_release_with_viewport(W, H));
    assert_instance_center(&host, Point2D::new(311.75, 124.0));
    assert_eq!(host.editor_state().viewport, viewport);
    assert_eq!(
        host.editor_state().doc.pages.as_ref().unwrap()[1],
        before.pages.as_ref().unwrap()[1]
    );
    let save = serde_json::to_string(&host.editor_state().doc).unwrap();
    let reopened = jian_ops_schema::load_str(&save).unwrap().value;
    assert_eq!(
        reopened.pages.as_ref().unwrap()[0].children.as_slice(),
        host.editor_state().active_children()
    );
    assert!(
        !host.apply_release_with_viewport(W, H),
        "release cannot insert twice"
    );
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, before);
    assert!(!host.apply_undo());

    let center = geometry::canvas_centre_doc_point(host.editor_state(), W, H);
    assert!(host.apply_press(origin.x, origin.y, W, H));
    host.apply_cursor_move(origin.x + 2.0, origin.y + 1.0);
    assert!(host.apply_release_with_viewport(W, H));
    assert_instance_center(&host, center);
}

#[test]
fn component_drag_cancellation_preserves_document_history_selection_and_camera() {
    let mut host = host();
    let origin = primary_origin(&mut host);
    let state = host.editor_state_mut();
    state.set_single_selection(NodeId::new("board"));
    let before = state.doc.clone();
    let selection = state.selection.clone();
    let camera = state.viewport;
    let canvas = Point2D::new(510.0, 321.5);
    let toolbar = geometry::toolbar_rect_for(state, W, H);
    let commands = op_editor_ui::widgets::Toolbar::for_editor(state);
    let tool = (0..toolbar.size.y.ceil() as usize)
        .map(|y| {
            Point2D::new(
                toolbar.origin.x + toolbar.size.x / 2.0,
                toolbar.origin.y + y as f32,
            )
        })
        .find(|point| commands.owns_surface(toolbar, *point))
        .expect("visible toolbar, excluding its transparent spacer");
    let inspector = geometry::property_panel_rect(state, W, H);
    let status = geometry::status_bar_rect(state, W, H).map(|r| r.origin + r.size * 0.5);
    for point in [
        origin,
        Point2D::new(W * 0.5, 5.0),
        tool,
        inspector.origin + Point2D::splat(14.0),
        Point2D::new(W + 25.0, canvas.y),
    ]
    .into_iter()
    .chain(status)
    {
        assert!(!geometry::over_canvas(
            host.editor_state(),
            point.x,
            point.y,
            W,
            H
        ));
        assert!(host.apply_press(origin.x, origin.y, W, H));
        assert!(host.apply_cursor_move(canvas.x, canvas.y));
        assert!(host.apply_cursor_move(point.x, point.y));
        assert!(host.apply_release_with_viewport(W, H));
        assert_eq!(host.editor_state().doc, before);
    }

    for escape in [true, false] {
        assert!(host.apply_press(origin.x, origin.y, W, H));
        assert!(host.apply_cursor_move(canvas.x, canvas.y));
        if escape {
            assert_eq!(
                host.apply_editor_navigation_key(
                    "Escape",
                    "Escape",
                    None,
                    (false, false, false),
                    false
                ),
                Some(true)
            );
        } else {
            assert!(host.cancel_native_touch_gestures());
        }
        host.apply_release_with_viewport(W, H);
        assert_eq!(host.editor_state().doc, before);
        assert_eq!(host.editor_state().selection, selection);
        assert_eq!(host.editor_state().viewport, camera);
        assert!(!host.apply_undo());
    }
}

#[test]
fn component_drag_cannot_survive_sidebar_tab_page_or_document_replacement() {
    let mut host = host();
    let before = host.editor_state().doc.clone();
    let drop = Point2D::new(510.0, 321.5);
    for loss in 0..3 {
        let origin = primary_origin(&mut host);
        assert!(host.apply_press(origin.x, origin.y, W, H));
        assert!(host.apply_cursor_move(drop.x, drop.y));
        match loss {
            0 => {
                assert!(host.apply_a11y_action(LIBRARIES_TAB_ID, false));
                assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
            }
            1 => {
                assert!(host.editor_state_mut().set_active_page(1));
                assert!(host.editor_state_mut().set_active_page(0));
            }
            _ => {
                // The import keeps shell UI and reuses page index and revision 0.
                let replacement = EditorState::from_document(before.clone());
                assert!(host.install_imported_state(replacement));
            }
        }
        host.apply_release_with_viewport(W, H);
        assert_eq!(host.editor_state().doc, before);
        assert!(!host.component_placement_captured());
        assert!(!host.apply_undo());
    }
}
