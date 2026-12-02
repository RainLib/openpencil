//! Skip the layout-scene rebuild when its inputs are unchanged.
//!
//! [`editor_state_to_active_page_layout_scene`](crate::editor_state_to_active_page_layout_scene)
//! is a pure function of just the document, the authored-geometry latch, the
//! active page index, normal table reading posture, and the resolved variable table (which folds the active
//! theme and the transient fill / stroke ref caches). The interactive cache also
//! projects a held Shader control draft onto detached paint roots. It drops every other piece
//! of editor state — selection, hover, chat, viewport, history. Yet the host
//! marks the scene dirty on nearly every interaction: hover (each mouse-move),
//! scroll / zoom, selection / marquee, caret + uncommitted-text drafts (each
//! keystroke), UI toggles, and streamed chat / codegen deltas.
//!
//! This cache holds compact identities for those inputs and skips the rebuild
//! when they still match. Document identity is the editor's
//! `(document_generation, document_revision)` pair, so a UI-only refresh is
//! `O(variables)` rather than cloning and comparing the entire node tree.

use jian_scene::layout_scene::LayoutScene;
use op_editor_core::canvas_line_box::CanvasLineBoxes;
use op_editor_core::scene_vars::VariableTable;
use std::rc::Rc;

use crate::payload::linked_pen::LinkedPenProjection;
use crate::{CanvasStrokeGeometry, CanvasTextMeasure};

mod component_previews;
mod root_drop;
pub use component_previews::ComponentPreviews;

/// The inputs of the last layout-scene build, retained so an unchanged refresh
/// can skip the (taffy + reshape) rebuild.
#[derive(Default)]
pub struct SceneBuildCache {
    last: Option<BuiltInputs>,
    canvas_text_measure: Option<Rc<CanvasTextMeasure>>,
    #[cfg(target_os = "macos")]
    browser_font_measure: BrowserFontMeasure,
    canvas_line_boxes: CanvasLineBoxes,
    canvas_stroke_geometry: CanvasStrokeGeometry,
    component_previews: ComponentPreviews,
}

#[cfg(target_os = "macos")]
#[derive(Default)]
struct BrowserFontMeasure {
    #[cfg(feature = "skia-measure")]
    fonts: op_editor_core::browser_fonts::BrowserFonts,
    canvas: Option<Rc<CanvasTextMeasure>>,
    layout: Option<Rc<dyn jian_core::layout::measure::MeasureBackend>>,
}

/// Every value `editor_state_to_active_page_layout_scene` reads off the
/// `EditorState`:
/// the document, the authored-geometry latch (preview toggles it, changing the
/// layout mode), the active page index, normal table posture, and the resolved variable table — which
/// folds the active theme plus the transient fill / stroke ref caches, i.e. all
/// the non-doc resolution inputs. Everything else on the state (selection /
/// chat / hover / viewport) is dropped by the builder.
struct BuiltInputs {
    document_generation: u64,
    document_revision: u64,
    preserve_authored_geometry: bool,
    normal_table_view: bool,
    normal_presentation: bool,
    professional_canvas: bool,
    active_page_index: usize,
    var_table: VariableTable,
    /// Font-registry generation the scene was laid out against. A runtime
    /// font import/removal advances it without touching the document, so it
    /// must gate the rebuild — otherwise an already-open document keeps its
    /// stale (fallback-font) layout after an import.
    font_generation: u64,
    project_images: op_editor_core::project_images::ProjectImages,
    shader_draft: Option<op_editor_core::inner_shadow::ShaderParameterPreview>,
}

impl SceneBuildCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Supply the professional canvas's own paint measurement. Read-only,
    /// preview, authored geometry, and export keep their existing layout.
    pub fn set_canvas_text_measure(&mut self, measure: Rc<CanvasTextMeasure>) {
        self.canvas_text_measure = Some(measure);
        self.invalidate();
    }

    #[cfg(all(target_os = "macos", feature = "skia-measure"))]
    pub fn set_browser_font_measurers(
        &mut self,
        fonts: &op_editor_core::browser_fonts::BrowserFonts,
        build: impl FnOnce() -> Option<(Rc<CanvasTextMeasure>, jian_skia::SkiaMeasure)>,
    ) -> bool {
        if self.browser_font_measure.fonts.same_snapshot(fonts) {
            return false;
        }
        let (canvas, layout) = match build() {
            Some((canvas, layout)) => (
                Some(canvas),
                Some(
                    Rc::new(crate::measure_cache::CachingMeasureBackend::new(Rc::new(
                        layout,
                    ))) as Rc<dyn jian_core::layout::measure::MeasureBackend>,
                ),
            ),
            None => (None, None),
        };
        self.browser_font_measure = BrowserFontMeasure {
            fonts: fonts.clone(),
            canvas,
            layout,
        };
        self.invalidate();
        true
    }

    /// Resolved Auto metrics for the same active scene the cache last built.
    pub fn canvas_line_boxes(&self) -> &CanvasLineBoxes {
        &self.canvas_line_boxes
    }

    pub fn canvas_stroke_geometry(&self) -> &CanvasStrokeGeometry {
        &self.canvas_stroke_geometry
    }

    /// Build a fresh [`LayoutScene`] only if the scene-relevant inputs (doc,
    /// active theme, active page) changed since the last build.
    ///
    /// Returns `Some(scene)` when a rebuild happened (the caller installs it),
    /// or `None` when the inputs are identical (the caller keeps its current
    /// scene).
    pub fn maybe_rebuild(&mut self, state: &op_editor_core::EditorState) -> Option<LayoutScene> {
        self.maybe_rebuild_with_linked_projection(state, || None)
    }

    /// Use detached linked Pen roots for this build while keeping all authoring,
    /// page and layout policy on the real editor state. The caller invalidates
    /// the cache when it mounts or detaches a set of source bindings.
    pub fn maybe_rebuild_with_linked_projection(
        &mut self,
        state: &op_editor_core::EditorState,
        project: impl FnOnce() -> Option<LinkedPenProjection>,
    ) -> Option<LayoutScene> {
        let document_generation = state.document_generation();
        let document_revision = state.document_revision();
        let preserve_authored_geometry = state.editor_ui.preserve_authored_geometry;
        let active_page_index = state.ui.active_page_index;
        let normal_table_view = state.editor_ui.workspace.visible;
        let normal_presentation = crate::editor_scene::normal_presentation(state);
        let professional_canvas =
            !normal_table_view && !state.editor_ui.preview.mode && !preserve_authored_geometry;
        let canvas_measure = self.canvas_text_measure.as_deref();
        #[cfg(target_os = "macos")]
        let canvas_measure = self
            .browser_font_measure
            .canvas
            .as_deref()
            .or(canvas_measure);
        let canvas_text_measure = canvas_measure.filter(|_| professional_canvas);
        // Resolves the active theme + transient fill/stroke ref caches + the
        // doc-defined variables — every non-doc input the builder consumes.
        // Proportional to variable count, not node count, so cheap to rebuild
        // per refresh purely for the comparison.
        let var_table = crate::editor_state_var_table(state);
        let font_generation = crate::current_font_generation();
        let shader_draft = op_editor_core::inner_shadow::shader_control_preview(state);
        if !state.editor_ui.sidebar_open
            || state.editor_ui.slides_panel.tab != op_editor_core::LeftPanelTab::Components
        {
            self.component_previews.clear();
        }
        if let Some(last) = &self.last {
            if last.document_generation == document_generation
                && last.document_revision == document_revision
                && last.active_page_index == active_page_index
                && last.preserve_authored_geometry == preserve_authored_geometry
                && last.normal_table_view == normal_table_view
                && last.normal_presentation == normal_presentation
                && last.professional_canvas == professional_canvas
                && last.font_generation == font_generation
                && last.project_images.same_snapshot(&state.project_images)
                && last.var_table == var_table
                && last.shader_draft == shader_draft
            {
                return None;
            }
        }
        self.component_previews.clear();
        self.canvas_line_boxes.clear();
        let projection = project();
        let paint_roots = projection.as_ref().map(|projection| {
            let doc = projection.paint_document();
            match &doc.pages {
                Some(pages) => pages
                    .get(active_page_index.min(pages.len().saturating_sub(1)))
                    .map_or(&[][..], |page| page.children.as_slice()),
                None => doc.children.as_slice(),
            }
        });
        let draft_roots = shader_draft.as_ref().and_then(|draft| {
            let mut roots = paint_roots
                .unwrap_or_else(|| state.active_children())
                .to_vec();
            draft.apply(state, &mut roots).then_some(roots)
        });
        let paint_roots = draft_roots.as_deref().or(paint_roots);
        let scene = crate::editor_scene::active_canvas_scene(
            state,
            canvas_text_measure,
            &mut self.canvas_line_boxes,
            paint_roots,
            #[cfg(target_os = "macos")]
            self.browser_font_measure.layout.as_ref(),
        );
        self.canvas_stroke_geometry = if professional_canvas {
            CanvasStrokeGeometry::compile(
                paint_roots.unwrap_or_else(|| state.active_children()),
                scene.active_page(),
            )
        } else {
            CanvasStrokeGeometry::default()
        };
        self.last = Some(BuiltInputs {
            document_generation,
            document_revision,
            preserve_authored_geometry,
            normal_table_view,
            normal_presentation,
            professional_canvas,
            active_page_index,
            var_table,
            font_generation,
            project_images: state.project_images.clone(),
            shader_draft,
        });
        Some(scene)
    }

    /// Reuse normal canvas layout and paint metrics for a detached Scale edit,
    /// without changing the cached live scene's inputs or document identity.
    pub fn scale_preview(
        &self,
        state: &op_editor_core::EditorState,
        edit: &op_editor_core::selection_scale::ScaleEdit,
    ) -> Option<(LayoutScene, Self)> {
        let roots = edit.preview_roots(state)?;
        Some(self.preview_roots(state, &roots))
    }

    /// Lay out transient active-page roots with the live text metrics and
    /// stroke geometry, without changing the document or live cache.
    pub fn preview_roots(
        &self,
        state: &op_editor_core::EditorState,
        roots: &[jian_ops_schema::node::PenNode],
    ) -> (LayoutScene, Self) {
        let mut details = Self::default();
        let professional_canvas = !state.editor_ui.workspace.visible
            && !state.editor_ui.preview.mode
            && !state.editor_ui.preserve_authored_geometry;
        let canvas_measure = self.canvas_text_measure.as_deref();
        #[cfg(target_os = "macos")]
        let canvas_measure = self
            .browser_font_measure
            .canvas
            .as_deref()
            .or(canvas_measure);
        let scene = crate::editor_scene::active_canvas_scene(
            state,
            canvas_measure.filter(|_| professional_canvas),
            &mut details.canvas_line_boxes,
            Some(roots),
            #[cfg(target_os = "macos")]
            self.browser_font_measure.layout.as_ref(),
        );
        if professional_canvas {
            details.canvas_stroke_geometry =
                CanvasStrokeGeometry::compile(roots, scene.active_page());
        }
        (scene, details)
    }

    /// Forget the cached inputs so the next [`maybe_rebuild`](Self::maybe_rebuild)
    /// always rebuilds. Call when the host installs a scene through a path that
    /// bypasses this cache. Whole-state replacement paths must also call this:
    /// a fresh state may restart at the same generation/revision pair as the
    /// document it replaced even though its contents differ.
    pub fn invalidate(&mut self) {
        self.last = None;
        self.component_previews.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::EditorState;

    fn state_with_rect(x: f64) -> EditorState {
        let doc = jian_ops_schema::load_str(&format!(
            r#"{{"version":"1.0.0","children":[
              {{"type":"rectangle","id":"r","name":"r","x":{x},"y":0,"width":40,"height":20}}
            ]}}"#
        ))
        .expect("fixture parses")
        .value;
        EditorState::from_document(doc)
    }

    #[test]
    fn first_build_returns_a_scene_then_unchanged_refreshes_are_skipped() {
        let mut cache = SceneBuildCache::new();
        let state = state_with_rect(0.0);

        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "first build must produce a scene"
        );
        assert!(
            cache.maybe_rebuild(&state).is_none(),
            "an identical refresh must skip the rebuild"
        );
        assert!(
            cache.maybe_rebuild(&state).is_none(),
            "still skipped on repeat"
        );
    }

    #[test]
    fn paint_height_is_only_an_input_to_the_professional_freeform_layout() {
        let doc = jian_ops_schema::load_str(
            r#"{"version":"1.0","children":[
              {"type":"frame","id":"board","layout":"none","width":180,"height":120,"children":[
                {"type":"text","id":"measured","width":72,"fontSize":16,"textGrowth":"fixed-width","content":"Studio notes"},
                {"type":"text","id":"fixed","width":72,"height":60,"fontSize":16,"textGrowth":"fixed-width-height","content":"Studio notes"},
                {"type":"text","id":"explicit","width":72,"lineHeight":1.5,"fontSize":16,"textGrowth":"fixed-width","content":"Studio notes"},
                {"type":"text","id":"cjk","width":72,"fontSize":16,"textGrowth":"fixed-width","content":"Studio 笔记"},
                {"type":"text","id":"fraction","width":72.5,"fontSize":16,"textGrowth":"fixed-width","content":"Studio notes"},
                {"type":"text","id":"styled","width":72,"fontSize":16,"textGrowth":"fixed-width","content":[{"text":"Studio notes"}]}
              ]},
              {"type":"frame","id":"flex","layout":"vertical","width":180,"height":120,"children":[
                {"type":"text","id":"flex-label","width":72,"fontSize":16,"textGrowth":"fixed-width","content":"Studio notes"}
              ]}
            ]}"#,
        )
        .unwrap()
        .value;
        let original = doc.clone();
        let mut state = EditorState::from_document(doc);
        state.editor_ui.workspace.visible = false;
        let mut cache = SceneBuildCache::new();
        let plain = cache.maybe_rebuild(&state).unwrap();
        let calls = Rc::new(std::cell::Cell::new(0));
        let observed = Rc::clone(&calls);
        cache.set_canvas_text_measure(Rc::new(move |request| {
            observed.set(observed.get() + 1);
            assert_eq!(
                (request.text, request.family, request.size, request.width),
                ("Studio notes", "", 16.0, crate::CanvasTextWidth::Wrap(72.0))
            );
            Some(crate::CanvasTextMeasurement {
                width: None,
                height: 57.0,
                line_box: op_editor_core::canvas_line_box::CanvasLineBox::from_face_metrics(
                    15.5, 19.359375,
                ),
            })
        }));

        let measured = cache.maybe_rebuild(&state).unwrap();
        let plain = plain.active_page().unwrap();
        let measured = measured.active_page().unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(measured.find("measured").unwrap().bounds.size.y, 57.0);
        assert_eq!(
            cache.canvas_line_boxes().get("measured").unwrap().pitch,
            19.0
        );
        for id in [
            "fixed",
            "explicit",
            "cjk",
            "fraction",
            "styled",
            "flex-label",
        ] {
            assert_eq!(
                measured.find(id).unwrap().bounds,
                plain.find(id).unwrap().bounds
            );
        }
        assert_eq!(state.doc, original);
        assert!(cache.maybe_rebuild(&state).is_none());
        state.editor_ui.preview.mode = true;
        let preview = cache.maybe_rebuild(&state).unwrap();
        assert_eq!(
            preview
                .active_page()
                .unwrap()
                .find("measured")
                .unwrap()
                .bounds,
            plain.find("measured").unwrap().bounds
        );
        assert_eq!(calls.get(), 1);
        assert!(cache.canvas_line_boxes().is_empty());
    }

    #[test]
    fn prepared_emergency_lines_and_scene_use_the_same_fractional_width() {
        use crate::{CanvasTextMeasurement, CanvasTextWidth};
        use op_editor_core::canvas_line_box::{CanvasEmergencyWrap, CanvasLineBox};
        use op_editor_core::PenNodeExt;

        let doc = jian_ops_schema::load_str(
            r#"{"version":"1.0","children":[
              {"type":"text","id":"below","x":24,"y":40,"width":67.99,"fontSize":16,
               "fontFamily":"Inter","textGrowth":"fixed-width","content":"alignment"},
              {"type":"text","id":"above","width":68.000001,"fontSize":16,
               "fontFamily":"Inter","textGrowth":"fixed-width","content":"alignment"}
            ]}"#,
        )
        .unwrap()
        .value;
        let mut state = EditorState::from_document(doc);
        state.editor_ui.workspace.visible = false;
        let mut cache = SceneBuildCache::new();
        cache.set_canvas_text_measure(Rc::new(|request| {
            let CanvasTextWidth::Wrap(width) = request.width else {
                panic!("fixed-width text measurement expected");
            };
            assert!(request.emergency_wrap);
            let end = if width > 68.0 { 8 } else { 7 };
            let plan =
                CanvasEmergencyWrap::from_ranges(request.text, width as f32, vec![0..end, end..9])
                    .unwrap();
            Some(CanvasTextMeasurement {
                width: None,
                height: 38.0,
                line_box: CanvasLineBox::from_face_metrics(16.0, 19.0)
                    .map(|line_box| line_box.with_emergency_wrap(plan)),
            })
        }));
        let scene = cache.maybe_rebuild(&state).unwrap();
        let page = scene.active_page().unwrap();
        for (i, (id, width, end)) in [("below", 67.99_f64, 7), ("above", 68.000_001_f64, 8)]
            .into_iter()
            .enumerate()
        {
            let bounds = page.find(id).unwrap().bounds;
            assert_eq!((bounds.size.x, bounds.size.y), (width as f32, 38.0));
            assert_eq!(
                cache.canvas_line_boxes()[id].emergency_ranges("alignment", bounds.size.x),
                Some(&[0..end, end..9][..])
            );
            assert_eq!(state.active_children()[i].width_px(), Some(width));
            assert_eq!(state.active_children()[i].height_px(), None);
        }
        assert_eq!(page.find("below").unwrap().bounds.origin.x, 24.0);
    }

    #[test]
    fn intrinsic_canvas_dimensions_follow_paint_without_writing_the_document() {
        use crate::{CanvasTextMeasurement, CanvasTextWidth};
        use op_editor_core::{EditorCommand, NodeId};

        let doc = jian_ops_schema::load_str(
            r#"{"version":"1.0","children":[
              {"type":"text","id":"single","x":23,"y":-76,"textGrowth":"auto","fontSize":16,"content":"Text for alignment"},
              {"type":"frame","id":"board","x":50,"y":60,"layout":"none","width":400,"height":200,"children":[
                {"type":"text","id":"hard","x":12,"y":5,"textGrowth":"auto","fontFamily":"Inter","fontWeight":"700","fontStyle":"italic","lineHeight":1.5,"content":"Short\n\nLonger line"},
                {"type":"text","id":"stored","textGrowth":"auto","width":150,"height":44,"content":"Keep stored box"},
                {"type":"text","id":"limit","textGrowth":"auto","maxWidth":70,"content":"Keep max W"},
                {"type":"text","id":"constraint","textGrowth":"auto","constraints":{"h":"right","v":"top"},"content":"Keep constraints"},
                {"type":"text","id":"styled","textGrowth":"auto","content":[{"text":"Keep rich"}]},
                {"type":"text","id":"cjk","textGrowth":"auto","content":"Studio 笔记"},
                {"type":"text","id":"tracking","textGrowth":"auto","letterSpacing":2,"content":"Keep tracking"},
                {"type":"text","id":"justify","textGrowth":"auto","textAlign":"justify","content":"Keep justify\nSecond"},
                {"type":"text","id":"content-token","textGrowth":"auto","content":"$label"},
                {"type":"text","id":"weight-token","textGrowth":"auto","fontWeight":"$weight","content":"Keep token"},
                {"type":"text","id":"legacy","content":"Keep omitted mode"}
              ]},
              {"type":"frame","id":"flow","layout":"vertical","width":400,"height":200,"children":[
                {"type":"text","id":"flow-label","textGrowth":"auto","content":"Keep flow"}
              ]}
            ]}"#,
        )
        .unwrap()
        .value;
        let original = doc.clone();
        let mut state = EditorState::from_document(doc);
        state.editor_ui.workspace.visible = false;
        let mut cache = SceneBuildCache::new();
        let before = cache.maybe_rebuild(&state).unwrap();
        let face_width = Rc::new(std::cell::Cell::new(130.09375));
        let ready = Rc::clone(&face_width);
        cache.set_canvas_text_measure(Rc::new(move |r| {
            assert_eq!(r.width, CanvasTextWidth::Intrinsic);
            let (width, height) = match r.text {
                "Text for alignment" => {
                    assert_eq!((r.family, r.size), ("", 16.0));
                    (ready.get(), 19.2_f32)
                }
                "Short\n\nLonger line" => {
                    assert_eq!(
                        (r.family, r.size, r.weight, r.italic),
                        ("Inter", 0.0, 700, true)
                    );
                    assert_eq!(r.line_height, 1.5);
                    (75.25, 58.5)
                }
                "Edit using a wider run" => (174.75, 19.2_f32),
                _ => panic!("unexpected paint request: {}", r.text),
            };
            Some(CanvasTextMeasurement {
                width: Some(width),
                height,
                line_box: None,
            })
        }));

        let scene = cache.maybe_rebuild(&state).unwrap();
        let page = scene.active_page().unwrap();
        let single = page.find("single").unwrap();
        assert_eq!(
            (single.bounds.origin.x, single.bounds.origin.y),
            (23.0, -76.0)
        );
        assert_eq!(
            (single.bounds.size.x, single.bounds.size.y),
            (130.09375, 19.2)
        );
        assert!(!single.text_wrap);
        let hard = page.find("hard").unwrap();
        assert_eq!((hard.bounds.origin.x, hard.bounds.origin.y), (62.0, 65.0));
        assert_eq!((hard.bounds.size.x, hard.bounds.size.y), (75.25, 58.5));
        for id in [
            "stored",
            "limit",
            "constraint",
            "styled",
            "cjk",
            "tracking",
            "justify",
            "content-token",
            "weight-token",
            "legacy",
            "flow-label",
        ] {
            assert_eq!(
                page.find(id).unwrap().bounds,
                before.active_page().unwrap().find(id).unwrap().bounds,
                "{id}"
            );
        }
        assert!(cache.maybe_rebuild(&state).is_none());
        assert_eq!(state.doc, original);

        // The web font-ready path invalidates the same cache without a doc edit.
        face_width.set(138.25);
        cache.invalidate();
        let ready = cache.maybe_rebuild(&state).unwrap();
        assert_eq!(
            ready
                .active_page()
                .unwrap()
                .find("single")
                .unwrap()
                .bounds
                .size
                .x,
            138.25
        );
        assert_eq!(state.doc, original);

        assert!(state.apply(EditorCommand::SetNodeText {
            node_id: NodeId::new("single"),
            text: "Edit using a wider run".to_owned(),
        }));
        let edited = cache.maybe_rebuild(&state).unwrap();
        assert_eq!(
            edited
                .active_page()
                .unwrap()
                .find("single")
                .unwrap()
                .bounds
                .size
                .x,
            174.75
        );
        let jian_ops_schema::node::PenNode::Text(text) = &state.active_children()[0] else {
            panic!("expected Text");
        };
        assert!(text.width.is_none() && text.height.is_none() && text.font_family.is_none());
    }

    #[test]
    fn a_document_change_forces_a_rebuild() {
        let mut cache = SceneBuildCache::new();
        let a = state_with_rect(0.0);
        let mut b = state_with_rect(100.0); // node moved → different doc
        b.mark_document_changed();

        assert!(cache.maybe_rebuild(&a).is_some());
        assert!(cache.maybe_rebuild(&a).is_none());
        assert!(
            cache.maybe_rebuild(&b).is_some(),
            "a moved node must rebuild the scene"
        );
        assert!(cache.maybe_rebuild(&b).is_none());
    }

    #[test]
    fn binding_a_project_image_rebuilds_without_a_document_edit() {
        let mut cache = SceneBuildCache::new();
        let doc = jian_ops_schema::load_str(
            r#"{"version":"1.0","children":[
                {"type":"image","id":"photo","width":8,"height":8,"src":"assets/photo.png"}
            ]}"#,
        )
        .unwrap()
        .value;
        let mut state = EditorState::from_document(doc);
        let before = cache.maybe_rebuild(&state).unwrap();
        state.project_images = op_editor_core::project_images::ProjectImages::from_wire(
            serde_json::json!({ "assets/photo.png": "data:image/png;base64,AA==" }),
        );
        assert_eq!(state.document_revision(), 0);
        let after = cache.maybe_rebuild(&state).unwrap();
        let photo = |scene: &LayoutScene| {
            scene
                .active_page()
                .unwrap()
                .find("photo")
                .unwrap()
                .image_src_id
        };
        assert_ne!(photo(&before), photo(&after));
        assert!(cache.maybe_rebuild(&state).is_none());
    }

    #[test]
    fn active_page_and_theme_changes_force_a_rebuild() {
        let mut cache = SceneBuildCache::new();
        let mut state = state_with_rect(0.0);
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.maybe_rebuild(&state).is_none());

        state.ui.active_page_index = state.ui.active_page_index.wrapping_add(1);
        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "an active-page switch must rebuild"
        );

        state.ui.active_page_index = state.ui.active_page_index.wrapping_sub(1);
        let _ = cache.maybe_rebuild(&state);
        state
            .ui
            .variables
            .active_theme
            .insert("mode".to_string(), "dark".to_string());
        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "an active-theme change must rebuild (it re-resolves token fills)"
        );
    }

    #[test]
    fn toggling_preserve_authored_geometry_forces_a_rebuild() {
        // Preview mode flips `preserve_authored_geometry`, which switches the
        // layout-resolution path — so it must rebuild even though the document,
        // theme, and page are unchanged.
        let mut cache = SceneBuildCache::new();
        let mut state = state_with_rect(0.0);
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.maybe_rebuild(&state).is_none());

        state.editor_ui.preserve_authored_geometry = !state.editor_ui.preserve_authored_geometry;
        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "toggling preserve_authored_geometry must rebuild the scene"
        );
    }

    #[test]
    fn invalidate_forces_the_next_build() {
        let mut cache = SceneBuildCache::new();
        let state = state_with_rect(0.0);
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.maybe_rebuild(&state).is_none());
        cache.invalidate();
        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "invalidate must force the next rebuild"
        );
    }
}
