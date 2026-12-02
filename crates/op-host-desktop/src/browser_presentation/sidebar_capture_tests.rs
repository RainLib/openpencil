use jian_ops_schema::node::base::NumberOrExpression;
use jian_ops_schema::node::image::ImageFitMode;
use jian_ops_schema::node::TextContent;
use op_editor_core::{walkers::find_node, EditorCommand, Locale};
use op_editor_ui::widgets::LayerPanel;
use op_host_services::doc_io::{canonical_document_bytes, load_editor_state_from_source};

use super::*;
use crate::browser_presentation::sidebar_layout::{Partition, DEFAULT_WIDTH};

// Return-only Desktop WebKit extraction of the adjacent synthetic HTML
// at a 640x400 CSS viewport. The picked article is this exact subtree.
const SNAPSHOT: &str = include_str!("../../tests/fixtures/browser_editable_capture.json");

fn editable(snapshot: &str) -> PenNode {
    let Converted::Editable {
        frame, incomplete, ..
    } = convert_capture(capture(snapshot)).unwrap()
    else {
        panic!("an import must be a frame")
    };
    assert!(!incomplete, "all synthetic media and styles are supported");
    frame
}

fn capture(snapshot: &str) -> CaptureData {
    CaptureData::Editable {
        snapshot: snapshot.to_owned(),
        fonts: String::new(),
    }
}

fn child_named<'a>(node: &'a PenNode, name: &str) -> &'a PenNode {
    node.children()
        .unwrap()
        .iter()
        .find(|child| child.base().name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing child {name}"))
}

fn screen_point(state: &EditorState, x: f64, y: f64) -> Point2D {
    let (canvas_x, canvas_y) = host_canvas_geometry::canvas_origin(state);
    let viewport = state.viewport;
    Point2D::new(
        canvas_x + viewport.pan_x + x as f32 * viewport.zoom,
        canvas_y + viewport.pan_y + y as f32 * viewport.zoom,
    )
}

fn land(state: &mut EditorState, frame: PenNode) -> DocRect {
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(state);
    insert_editable(state, &scene, frame).unwrap()
}

#[test]
fn full_capture_selects_a_new_frame_and_reveals_its_layers_with_one_undo() {
    assert!(convert_capture(capture("not a snapshot")).is_err());
    let mut state = EditorState::starter();
    let original = state.doc.clone();
    let anchor = NodeId::new(state.active_children()[0].id_str());
    state.set_single_selection(anchor.clone());
    let previous_bounds = own_bounds(&state.active_children()[0]);

    // Reused IDs may have view-only collapse flags left by a deleted tree.
    let (next_root, next_main) = {
        let mut probe = state.clone();
        land(&mut probe, editable(SNAPSHOT));
        let root = &probe.active_children()[0];
        (
            NodeId::new(root.id_str()),
            NodeId::new(child_named(root, "main").id_str()),
        )
    };
    state
        .editor_ui
        .collapsed_layers
        .extend([anchor.clone(), next_root.clone(), next_main.clone()]);
    state.editor_ui.sidebar_open = false;
    state.editor_ui.slides_panel.tab = LeftPanelTab::Libraries;
    state.editor_ui.layer_layers_scroll.offset = 800.0;
    state.editor_ui.sample_editor_chrome(10);
    state.viewport.zoom = 0.06;
    state.viewport.pan_x = -5_000.0;

    let bounds = land(&mut state, editable(SNAPSHOT));
    let split = Partition::new(1440.0, DEFAULT_WIDTH);
    reveal_frame(&mut state, bounds, split.editor, 720.0);
    // The frame should still fit after the previously closed rail slides in.
    state.editor_ui.sample_editor_chrome(20);
    state.editor_ui.sample_editor_chrome(1_000);
    let canvas = missing_fonts_notice::fit_canvas_rect(&state, split.editor, 720.0);
    let top_left = screen_point(&state, bounds.x, bounds.y);
    assert!(canvas.contains(top_left));
    let toolbar = host_canvas_geometry::toolbar_rect_for(&state, split.editor, 720.0);
    assert!(top_left.x >= toolbar.origin.x + toolbar.size.x);
    assert!(canvas.contains(screen_point(
        &state,
        bounds.x + bounds.w,
        bounds.y + bounds.h,
    )));
    assert!(bounds.x > previous_bounds.x + previous_bounds.w);
    assert_eq!((bounds.w, bounds.h), (640.0, 400.0));
    assert!(state.editor_ui.sidebar_open);
    assert_eq!(state.editor_ui.slides_panel.tab, LeftPanelTab::Layers);
    assert_eq!(state.editor_ui.layer_layers_scroll.offset, 0.0);
    assert_eq!(state.selection.anchor, next_root);
    assert!(!state.is_node_collapsed(&next_root));
    assert!(!state.is_node_collapsed(&next_main));
    assert!(state.is_node_collapsed(&anchor));
    let layers = LayerPanel::from_editor(&state);
    assert_eq!(layers.items[0].label, "Weekend Field Notes");
    assert_eq!(layers.items[1].node_id, next_main);
    assert!(layers.items[1..=6]
        .iter()
        .any(|row| row.kind_label == "Text"));

    let imported = state.doc.clone();
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert_eq!(state.selection.anchor, anchor);
    assert!(!state.history.can_undo());
    assert!(state.redo());
    assert_eq!(state.doc, imported);
    assert_eq!(state.selection.anchor, next_root);
}

#[test]
fn tall_capture_frames_the_top_instead_of_shrinking_all_its_content() {
    let mut state = EditorState::starter();
    let split = Partition::new(1440.0, DEFAULT_WIDTH);
    let mut short = state.clone();
    let bounds = land(&mut short, editable(SNAPSHOT));
    reveal_frame(&mut short, bounds, split.editor, 720.0);
    let mut json: serde_json::Value = serde_json::from_str(SNAPSHOT).unwrap();
    json["root"]["rect"]["h"] = 9_000.into();
    let bounds = land(&mut state, editable(&json.to_string()));
    reveal_frame(&mut state, bounds, split.editor, 720.0);
    let canvas = missing_fonts_notice::fit_canvas_rect(&state, split.editor, 720.0);
    assert_eq!(state.viewport.zoom, short.viewport.zoom);
    assert!(state.viewport.zoom > 0.3);
    assert!(canvas.contains(screen_point(&state, bounds.x + 32.0, bounds.y + 32.0)));
    assert!(canvas.contains(screen_point(&state, bounds.x + 608.0, bounds.y + 277.0)));
    assert!(!canvas.contains(screen_point(&state, bounds.x, bounds.y + bounds.h)));
}

#[test]
fn repeated_captures_leave_a_gap_from_rotated_art_and_tall_obstacles() {
    let document = serde_json::from_str(
        r##"{"version":"1.0","children":[
            {"type":"frame","id":"far","x":25000,"y":-400,"width":400,"height":200},
            {"type":"frame","id":"anchor","x":-300,"y":50,"width":200,"height":240,
             "children":[{"type":"text","id":"active","content":"Current design","fontSize":16}]},
            {"type":"rectangle","id":"rotated","x":80,"y":90,"width":100,"height":300,
             "rotation":45,"fill":[{"type":"solid","color":"#eef2f1"}]},
            {"type":"rectangle","id":"lower","x":450,"y":1400,"width":200,"height":120}
        ]}"##,
    )
    .unwrap();
    let mut state = EditorState::from_document(document);
    state.set_single_selection(NodeId::new("active"));
    let original = state.doc.clone();
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    let page = scene.active_page().unwrap();
    let rotated = occupied_bounds(page.find("rotated").unwrap());
    let lower = occupied_bounds(page.find("lower").unwrap());
    let near = capture_origin(
        &scene,
        &state.selection.anchor,
        own_bounds(&editable(SNAPSHOT)),
    );
    assert_eq!(near.1, 50.0);
    assert_eq!(near.0, rotated.x + rotated.w + BOARD_GAP);
    assert!(near.0 < lower.x && near.0 + 640.0 > lower.x);

    let mut json: serde_json::Value = serde_json::from_str(SNAPSHOT).unwrap();
    json["root"]["rect"]["h"] = 9_000.into();
    let tall = json.to_string();
    let first = land(&mut state, editable(&tall));
    assert_eq!(first.x, lower.x + lower.w + BOARD_GAP);
    assert_eq!((first.y, first.h), (50.0, 9_000.0));
    let after_first = state.doc.clone();
    let first_id = state.selection.anchor.clone();
    let second = land(&mut state, editable(&tall));
    assert_eq!(second.x, first.x + first.w + BOARD_GAP);
    assert!(second.x < 25_000.0, "do not jump to an unrelated far board");
    assert_eq!(second.y, first.y);
    assert!(state.undo());
    assert_eq!(state.doc, after_first);
    assert_eq!(state.selection.anchor, first_id);
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert!(!state.history.can_undo());
}

#[test]
fn duplicate_capture_is_ignored_during_snapshot_and_conversion() {
    let (send, receive) = mpsc::channel();
    let mut job = CaptureJob {
        id: 11,
        mode: Mode::Sidebar,
        epoch: 7,
        page: PaintedPageIdentity {
            document_epoch: 3,
            page_id: "design".into(),
            duplicate_index: None,
        },
        phase: CapturePhase::Snapshot(receive),
        progress: CaptureProgress::default(),
    };
    assert!(job.matches(11, |epoch| epoch == 7));
    assert!(!job.matches(11, |epoch| epoch == 8));
    assert!(!job.matches(12, |_| panic!("a different session cannot match")));
    let CapturePhase::Snapshot(receive) = &job.phase else {
        panic!();
    };
    assert!(poll(receive, CaptureError::WebKit).is_none());
    send.send(Ok(capture(SNAPSHOT))).unwrap();
    assert!(matches!(
        poll(receive, CaptureError::WebKit),
        Some(Ok(CaptureData::Editable { .. }))
    ));
    let (send, receive) = mpsc::channel();
    job.phase = CapturePhase::Conversion(receive);
    assert!(job.matches(11, |epoch| epoch == 7));
    let CapturePhase::Conversion(receive) = &job.phase else {
        panic!();
    };
    assert!(poll(receive, CaptureError::NoLayers).is_none());
    drop(send);
    assert!(matches!(
        poll(receive, CaptureError::NoLayers),
        Some(Err(CaptureError::NoLayers))
    ));
}

#[test]
fn quick_capture_progress_stays_visible_without_rescheduling_an_existing_wake() {
    let start = Instant::now();
    let mut progress = CaptureProgress::default();
    assert!(!progress.waiting(start, |_| panic!("screenshots need no phase delay")));
    progress.start(start);
    assert!(progress.waiting(start, |duration| duration == MIN_PROGRESS_PHASE));
    assert!(progress.waiting(start, |_| panic!("only one wake per phase")));
    assert!(!progress.waiting(start + MIN_PROGRESS_PHASE, |_| panic!("already elapsed")));
    progress.start(start + MIN_PROGRESS_PHASE);
    assert!(progress.waiting(start + MIN_PROGRESS_PHASE, |_| true));
}

#[test]
fn picked_card_keeps_its_style_spacing_and_independent_layers_after_reopening() {
    let mut state = EditorState::starter();
    let mut json: serde_json::Value = serde_json::from_str(SNAPSHOT).unwrap();
    json["root"] = json["root"]["children"][0]["children"][1].take();
    let bounds = land(&mut state, editable(&json.to_string()));
    assert_eq!((bounds.w, bounds.h), (576.0, 149.0));
    let root_id = state.selection.anchor.clone();
    let frame = find_node(state.active_children(), &root_id).unwrap();
    let authored = serde_json::to_value(frame).unwrap();
    assert_eq!(authored["fill"][0]["color"], "#ffffff");
    assert_eq!(authored["cornerRadius"], 20.0);
    assert_eq!(authored["stroke"]["thickness"], 2.0);
    assert_eq!(authored["stroke"]["fill"][0]["color"], "#c4d9d7");
    assert_eq!(authored["effects"][0]["offsetY"], 4.0);

    let PenNode::Image(photo) = child_named(frame, "img") else {
        panic!("raster media remains its own image");
    };
    assert_eq!((photo.base.x, photo.base.y), (Some(26.0), Some(26.5)));
    assert_eq!(photo.base.opacity, Some(NumberOrExpression::Number(0.64)));
    assert_eq!(photo.object_fit, Some(ImageFitMode::Crop));
    assert!(photo.src.as_str().starts_with("data:image/png;base64,"));
    let section = child_named(frame, "section");
    assert_eq!(
        (section.base().x, section.base().y),
        (Some(162.0), Some(26.0))
    );
    assert!(matches!(
        child_named(child_named(section, "div"), "svg"),
        PenNode::Path(_)
    ));
    let text = child_named(child_named(section, "h2"), "Harbor trail");
    let text_id = NodeId::new(text.id_str());
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    let rendered_text = scene.active_page().unwrap().find(text.id_str()).unwrap();
    assert_eq!(
        rendered_text.bounds.origin,
        Point2D::new(bounds.x as f32 + 162.0, bounds.y as f32 + 27.0)
    );
    assert!(state.apply(EditorCommand::SetNodeText {
        node_id: text_id.clone(),
        text: "Harbor trail revised".into(),
    }));

    let bytes = canonical_document_bytes(&state.doc, op_pen_loader::EditorMeta::from_state(&state))
        .unwrap();
    let reopened =
        load_editor_state_from_source(std::str::from_utf8(&bytes).unwrap(), Locale::EnUs).unwrap();
    let frame = find_node(reopened.active_children(), &root_id).unwrap();
    assert!(matches!(child_named(frame, "img"), PenNode::Image(_)));
    let text = find_node(reopened.active_children(), &text_id).unwrap();
    assert!(matches!(text, PenNode::Text(t)
        if t.content == TextContent::Plain("Harbor trail revised".into())));
}

#[test]
fn camera_capture_adds_only_an_image_and_does_not_switch_to_the_layers_rail() {
    let mut state = EditorState::starter();
    let original = state.doc.clone();
    let viewport = state.viewport;
    let previous = NodeId::new(state.active_children()[0].id_str());
    state.set_single_selection(previous.clone());
    state.editor_ui.slides_panel.tab = LeftPanelTab::Libraries;

    let Converted::Screenshot(node) = convert_capture(CaptureData::Png {
        bytes: [137, 80, 78, 71, 13, 10, 26, 10].into(),
        width: 640,
        height: 400,
        name: "Website screenshot — visible",
    })
    .unwrap() else {
        panic!("a screenshot is only an image");
    };
    let id = insert(&mut state, node, (20.0, 120.0)).unwrap();
    let node = find_node(state.active_children(), &id).unwrap();
    assert!(matches!(node, PenNode::Image(image)
        if image.src.as_str().starts_with("data:image/png;base64,")));
    assert_eq!(
        own_bounds(node),
        DocRect {
            x: 20.0,
            y: 120.0,
            w: 640.0,
            h: 400.0
        }
    );
    assert_eq!(state.selection.anchor, previous);
    assert_eq!(state.editor_ui.slides_panel.tab, LeftPanelTab::Libraries);
    assert_eq!(state.viewport, viewport);
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert!(!state.history.can_undo());
}

#[test]
fn live_svg_capture_can_be_placed_twice_and_edited_after_saving() {
    const SVG_WITNESS: &str =
        include_str!("../../../../docs/testing/r288-browser-svg-fidelity/full.snapshot.json");
    let convert = || {
        let Converted::Editable {
            frame,
            svg_rasterized: true,
            incomplete: false,
            ..
        } = convert_capture(capture(SVG_WITNESS)).unwrap()
        else {
            panic!("the full WebKit sample contains distinct vector and raster SVG art");
        };
        frame
    };
    let mut state = EditorState::starter();
    let first = land(&mut state, convert());
    let root = state.selection.anchor.clone();
    let after_first = state.doc.clone();
    let second = land(&mut state, convert());
    assert_eq!(second.x - (first.x + first.w), BOARD_GAP);
    assert!(state.undo());
    assert_eq!(state.doc, after_first);

    let board = find_node(state.active_children(), &root).unwrap();
    let cards = child_named(board, "main").children().unwrap();
    let art = cards
        .iter()
        .flat_map(|card| card.children().into_iter().flatten());
    assert_eq!(
        art.clone()
            .filter(|node| node.base().name.as_deref() == Some("SVG (raster capture)"))
            .count(),
        3
    );
    let path = art
        .flat_map(|svg| svg.children().into_iter().flatten())
        .find(|leaf| matches!(leaf, PenNode::Path(path) if path.stroke.is_some()))
        .expect("the imported stroke is a distinct editable path");
    let path = NodeId::new(path.id_str());
    assert!(state.apply(EditorCommand::SetNodeStrokeWidth {
        node_id: path.clone(),
        width: 11.0,
    }));
    let bytes = canonical_document_bytes(&state.doc, op_pen_loader::EditorMeta::from_state(&state))
        .unwrap();
    let reopened =
        load_editor_state_from_source(std::str::from_utf8(&bytes).unwrap(), Locale::EnUs).unwrap();
    let Some(PenNode::Path(path)) = find_node(reopened.active_children(), &path) else {
        panic!("the saved path must reopen as an editable layer");
    };
    assert!(matches!(
        path.stroke.as_ref().map(|stroke| &stroke.thickness),
        Some(jian_ops_schema::style::StrokeThickness::Uniform(11.0))
    ));
}
