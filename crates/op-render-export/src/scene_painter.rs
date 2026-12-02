//! Shared-painter bridge for raster export + `debug_screenshot`.
//!
//! Historically `export.rs` carried its own skia `paint_node` mirror
//! which diverged from the live canvas renderer (image nodes painted
//! as plain rects, `clip_content` ignored, text painted with a default
//! typeface and no styled runs). This module retires the mirror:
//! raster painting routes through the SAME scene painter the editor
//! canvas uses ([`op_editor_ui::widgets::canvas_viewport_paint`]),
//! driven by [`op_host_native::NativeFrameBackend`] on the export's own
//! Skia surface. Only the actual still-raster target installs the native
//! Pen ports, not the image discovery probe or a caller's bare Canvas.
//!
//! The caller's canvas matrix already carries the export scale and the
//! margin translation (`render_raster_bytes`), so the shared painter
//! runs at `zoom = 1` with a zero viewport origin — exactly the
//! editor-canvas math at zoom 1 with the pan baked into the matrix.
//!
//! Vector writers stay on their own paths: `svg.rs` is a
//! hand-rolled SVG serializer (divergence documented there), while
//! `pdf.rs` uses the same shared painter but its canvas has no native
//! color surface to bind.

#[cfg(target_os = "macos")]
use op_editor_core::browser_fonts::BrowserFonts;
use op_editor_ui::layout_scene::SceneNode;
use op_editor_ui::widgets::{canvas_viewport_paint, PaintCx};
use op_editor_ui::{Point2D, Rect};
use op_host_native::{NativeBackend, NativeFrameBackend, NativeFrameResources};
use skia_safe::{Canvas, Surface};
use std::rc::Rc;

thread_local! {
    /// Per-thread renderer so repeated exports / screenshots
    /// don't re-pay the constructor's CJK font prewarm and keep the
    /// decoded-image and typeface caches warm across captures. The Pen
    /// compile caches are also retained, but not the frame surfaces.
    static EXPORT_BACKEND: Rc<NativeFrameResources> =
        NativeFrameResources::new(NativeBackend::with_dpi(1.0));
}

/// Use the document's browser font assets for one synchronous export scope.
/// The previous renderer-local faces are restored even if rendering fails.
#[cfg(target_os = "macos")]
pub fn with_browser_font_assets<R>(fonts: &BrowserFonts, render: impl FnOnce() -> R) -> R {
    struct Restore<'a> {
        backend: &'a NativeFrameResources,
        previous: BrowserFonts,
    }

    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            self.backend
                .backend_mut()
                .replace_browser_fonts(&self.previous);
        }
    }

    EXPORT_BACKEND.with(|backend| {
        let previous = backend.backend_mut().replace_browser_fonts(fonts);
        let _restore = Restore { backend, previous };
        render()
    })
}

/// Scope export to the document's fonts on platforms that load them.
pub fn with_editor_fonts<R>(state: &op_editor_core::EditorState, render: impl FnOnce() -> R) -> R {
    #[cfg(target_os = "macos")]
    {
        with_browser_font_assets(&state.browser_fonts, render)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        render()
    }
}

/// Cull rect covering all finite doc-space geometry. Export never
/// culls — the offscreen surface is already cropped to the painted
/// bounds, so every node the surface can show must paint.
fn no_cull() -> Rect {
    Rect {
        origin: Point2D::new(-1.0e15, -1.0e15),
        size: Point2D::new(2.0e15, 2.0e15),
    }
}

/// Paint one resolved scene node + subtree onto `canvas` through the
/// shared canvas painter (images, `clip_content`, styled text runs,
/// gradients, effects — full live-canvas semantics).
pub fn paint_node(canvas: &Canvas, node: &SceneNode) {
    paint_with_images(canvas, ScenePaint::Node(node));
}

/// A File SVG patch admitted with an already decoded PNG. Do not depend on
/// the global discovery queue or reuse a reduced-resolution preview raster.
pub(super) fn paint_svg_bitmap(
    canvas: &Canvas,
    node: &SceneNode,
    id: u64,
    image: skia_safe::Image,
) {
    EXPORT_BACKEND.with(|resources| {
        let mut backend = resources.backend_mut();
        backend.install_raster_image(id, image, u32::MAX);
        let mut frame = NativeFrameBackend::new(&mut backend, canvas);
        ScenePaint::Node(node).draw(&mut frame);
    });
}

/// Paint top-level page nodes as siblings, preserving the live canvas's
/// draw order and mask scope.
pub fn paint_nodes(canvas: &Canvas, nodes: &[SceneNode]) {
    paint_with_images(canvas, ScenePaint::Siblings(nodes));
}

#[derive(Clone, Copy)]
pub(super) enum ScenePaint<'a> {
    Node(&'a SceneNode),
    Siblings(&'a [SceneNode]),
    AuthoredPage(&'a [SceneNode], &'a op_pen_loader::CanvasStrokeGeometry),
}

impl ScenePaint<'_> {
    fn draw(self, frame: &mut NativeFrameBackend<'_>) {
        let cx = &mut PaintCx { backend: frame };
        match self {
            Self::Node(node) => {
                canvas_viewport_paint::paint_node(cx, node, Point2D::ZERO, 1.0, no_cull());
            }
            Self::Siblings(nodes) => {
                canvas_viewport_paint::paint_scene_nodes(cx, nodes, Point2D::ZERO, 1.0, no_cull());
            }
            Self::AuthoredPage(nodes, stroke_geometry) => {
                canvas_viewport_paint::paint_scene_nodes_with_stroke_geometry(
                    cx,
                    nodes,
                    Point2D::ZERO,
                    1.0,
                    no_cull(),
                    stroke_geometry,
                    true,
                );
            }
        }
    }
}

pub(super) fn paint_raster(surface: &mut Surface, scale: f32, paint: ScenePaint<'_>) {
    EXPORT_BACKEND.with(|resources| {
        ensure_images_decoded(&mut resources.backend_mut(), paint);
        // The decode lease has ended. Calls from detached replay may now
        // enter the same renderer again on their own compatible surfaces.
        let mut frame = NativeFrameBackend::from_surface(resources, surface);
        frame.with_raster_scene_painters(scale, |frame| paint.draw(frame));
    });
}

fn paint_with_images(canvas: &Canvas, paint: ScenePaint<'_>) {
    EXPORT_BACKEND.with(|resources| {
        let mut backend = resources.backend_mut();
        ensure_images_decoded(&mut backend, paint);
        let mut frame = NativeFrameBackend::new(&mut backend, canvas);
        paint.draw(&mut frame);
    });
}

/// Serializes concurrent exports through the decode pump. The pending-decode
/// queue is process-global, and `take_pending_decodes` moves entries into a
/// global in-flight set: a concurrent consumer can TAKE an id this export's
/// discovery pass just recorded, install the raster into ITS backend, and
/// leave this export's thread-local backend without the bitmap while the
/// queue reads empty. Two parallel `export_node_raster` calls did exactly
/// that on the macos-aarch64 CI leg (2026-08-28): the export shipped the
/// placeholder glyph where the decoded bitmap belonged. Exports are rare and
/// short; serializing them is free.
static DECODE_PUMP: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Headless paints have no event loop to pump the async image-decode
/// seam, so a single pass would export the editor's placeholder art for
/// every not-yet-rasterized image. Run discovery passes on a throwaway
/// 1×1 surface (paint records pending decode ids + fills the byte
/// cache), decode them synchronously into the backend's raster cache,
/// and repeat until the scene stops producing work.
///
/// Exit discipline: an empty take alone does NOT mean the scene is fully
/// decoded. An id taken by an external pump (an editor frame loop in the
/// same process) sits in the global in-flight set, where it suppresses
/// re-recording, until that pump marks it done — only then does the next
/// discovery pass re-record the miss so this export can decode it into its
/// own backend. So a pass is conclusive only when NOTHING was in flight
/// before its paint ran (so the paint could record every miss) AND the take
/// after the paint found nothing AND nothing is in flight after the take.
/// The pre-paint sample matters: an external `mark_decode_done` landing
/// between the discovery paint and a post-only in-flight check made an
/// empty take look conclusive even though that paint had still been
/// suppressed from re-recording the released id — the export returned
/// without the bitmap and shipped placeholder art (windows-x86_64 CI,
/// 2026-08-29, the stolen-decode regression test).
fn ensure_images_decoded(backend: &mut NativeBackend, paint: ScenePaint<'_>) {
    use op_editor_ui::widgets::canvas_viewport_image::{
        cached_bytes_for, has_in_flight_decodes, mark_decode_done, take_pending_decodes,
    };
    let _pump = DECODE_PUMP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // The scene is static, but the pending queue is bounded (one discovery
    // pass may not capture every miss) and an external consumer can hold an
    // id in flight across passes — iterate, with a bounded budget.
    for _ in 0..64 {
        // Sampled BEFORE the paint — see "Exit discipline" above.
        let in_flight_before_paint = has_in_flight_decodes();
        let Some(mut surface) = skia_safe::surfaces::raster_n32_premul((1, 1)) else {
            return;
        };
        {
            let mut frame = NativeFrameBackend::new(backend, surface.canvas());
            paint.draw(&mut frame);
        }
        let pending = take_pending_decodes(usize::MAX);
        if pending.is_empty() {
            if !in_flight_before_paint && !has_in_flight_decodes() {
                return;
            }
            // Someone else is — or was, while this pass painted — decoding
            // an id this scene may need; give them a moment to mark it done
            // so a pass that starts clean can re-record it.
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        }
        for entry in pending {
            if let Some(bytes) = cached_bytes_for(entry.id) {
                // Always full size here. The export scale lives in the
                // caller's canvas matrix, not in this backend's DPI, so
                // the size paint asks for understates what a 2x/4x
                // export needs — rastering full keeps exports sharp.
                if let Some(image) = op_host_native::decode_raster(&bytes) {
                    backend.install_raster_image(entry.id, image, u32::MAX);
                }
            }
            mark_decode_done(entry.id);
        }
    }
}
