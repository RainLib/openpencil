//! Device-frame presentation for [`super::PreviewSession`]: framed-root
//! selection, bottom-nav detection, and the two-pass framed paint.
//!
//! Sibling of `input.rs` / `app_mode.rs` so `preview/mod.rs` stays under
//! the 800-line cap.

use std::rc::Rc;

use super::PreviewSession;
use crate::device_frame::{compute_frame_geometry, scroll_max, DeviceFrame};

use op_editor_core::{PenNodeExt, PreviewDeviceKind};
use op_editor_ui::layout_scene::{SceneNode, ScenePage};
use op_editor_ui::widgets::{
    paint_scene_page_with, paint_scene_subtree, PaintCx, PaintSceneOptions,
};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend};

/// Everything the pinned-nav pass needs, precomputed by the host's
/// `DeviceFrame` so paint and hit-testing share one set of numbers.
pub struct PinnedPaint {
    /// Schema id of the pinned nav node (excluded from pass 1).
    pub node_id: String,
    /// Screen-space clip rect of the strip (full inner frame width).
    pub strip_clip: Rect,
    /// Screen-space origin the nav subtree paints at.
    pub paint_origin: Point2D,
    /// The nav's scene origin (for the caret's page-origin math).
    pub nav_scene_origin: Point2D,
}

/// Borrowed paint layers whose pixels may be retained between host page
/// scrolls. The host still owns geometry, dynamic paint eligibility (e.g.
/// shaders) and the raster lifetime.
pub struct StaticFramedScene<'a> {
    pub page: &'a ScenePage,
    /// Compare with `Rc::ptr_eq`, not the unit value.
    pub revision: &'a Rc<()>,
}

impl StaticFramedScene<'_> {
    pub fn paint_content(
        &self,
        backend: &mut dyn RenderBackend,
        only_root: &str,
        clip: Rect,
        origin: Point2D,
        fit: f32,
        skip_node: Option<&str>,
    ) {
        paint_framed_content(backend, self.page, only_root, clip, origin, fit, skip_node);
    }

    pub fn paint_pin(&self, backend: &mut dyn RenderBackend, pin: &PinnedPaint, fit: f32) {
        paint_framed_pin(backend, self.page, pin, fit);
    }
}

impl PreviewSession {
    pub fn static_framed_scene(&self) -> Option<StaticFramedScene<'_>> {
        if self.active_screen_transition().is_some()
            || self.needs_scene_overlay()
            || self.focused_schema_id().is_some()
        {
            return None;
        }
        Some(StaticFramedScene {
            page: self.scene.active_page()?,
            revision: &self.framed_scene_revision,
        })
    }

    /// The root the device frame presents: schema id + scene-space rect.
    pub fn framed_root(&self) -> Option<(String, Rect)> {
        let page = self.scene.active_page()?;
        page.children
            .first()
            .map(|node| (node.id.clone(), node.bounds))
    }

    /// Scene-space rect of one top-level root by schema id.
    ///
    /// The slideshow presents a board the user picked with the arrow keys
    /// rather than whichever root happens to be first, so it needs to ask
    /// for a specific one. Only top-level children are searched: a board is
    /// a page root by definition, and matching a nested node would frame
    /// something inside a slide.
    pub fn root_scene_rect(&self, node_id: &str) -> Option<Rect> {
        self.scene
            .active_page()?
            .children
            .iter()
            .find(|node| node.id == node_id)
            .map(|node| node.bounds)
    }

    /// The framed root's own resolved background fill, if any. The
    /// device frame's fixed silhouette (`frame_size` in
    /// `widget_host::preview_frame`) doesn't always match the screen's
    /// authored width (an iPhone-SE-width design against the shared
    /// 390 px chrome, say), so the bezel shows a thin strip on each
    /// side of the centred content. Lining that strip with the
    /// screen's OWN background (falling back to the host's theme when
    /// the root has no fill at all — transparent artboards) makes the
    /// letterbox blend with the design instead of reading as a stray
    /// white seam against a dark theme.
    pub fn framed_root_fill(&self) -> Option<Color> {
        let page = self.scene.active_page()?;
        page.children.first()?.fill
    }

    /// Mirror the host's page scroll into the framed root's `$scroll`
    /// namespace (page-scroll contract: a root without its own
    /// `events.onScroll` scrolls as a whole, and its descendants read
    /// that motion as `$scroll`). Returns whether a bound value can
    /// have changed, so the host knows to repaint.
    pub fn set_page_scroll(&mut self, offset: f32, max_offset: f32, delta_y: f32) -> bool {
        let Some((root_id, _)) = self.framed_root() else {
            return false;
        };
        self.binding_overlay
            .set_page_scroll(&root_id, offset, max_offset, delta_y)
    }

    /// Mirror a device frame's scroll into the page-scroll contract.
    /// `scroll_y` is the frame's logical offset (`preview_scroll_y`) and
    /// the extent is the frame's own [`scroll_max`], so every host feeds
    /// `$scroll` the same numbers. Hosts call this whenever the frame is
    /// rebuilt (`delta_y = 0`, publishing `max_offset` before any scroll)
    /// and on every device scroll (the screen-pixel wheel delta).
    /// Returns whether a bound value can have changed (repaint).
    pub fn set_device_page_scroll(
        &mut self,
        frame: &DeviceFrame,
        scroll_y: f32,
        delta_y: f32,
    ) -> bool {
        self.set_page_scroll(scroll_y, scroll_max(frame), delta_y)
    }

    /// Fit `kind`'s device frame into `canvas` around `root_rect`, with
    /// this session's pinned bottom nav and top status bar resolved to
    /// their node ids. Both hosts build every frame through this (the
    /// settled rebuild and the canvas <-> frame merge animation's
    /// interpolated paint), so paint and hit-testing see one geometry.
    pub fn device_frame_geometry(
        &self,
        kind: PreviewDeviceKind,
        canvas: Rect,
        root_rect: Rect,
    ) -> DeviceFrame {
        let is_phone = kind == PreviewDeviceKind::Phone;
        let nav = self.pinned_nav_candidate(is_phone);
        let status = self.pinned_status_bar_candidate(is_phone);
        let mut frame = compute_frame_geometry(
            kind,
            canvas,
            root_rect,
            nav.as_ref().map(|(_, rect)| *rect),
            status.as_ref().map(|(_, rect)| *rect),
        );
        if let (Some(pinned), Some((node_id, _))) = (frame.pinned.as_mut(), nav) {
            pinned.node_id = node_id;
        }
        if let (Some(pinned_top), Some((node_id, _))) = (frame.pinned_top.as_mut(), status) {
            pinned_top.node_id = node_id;
        }
        frame
    }

    /// The framed root's mirrored page scroll as `(offset, max_offset)`
    /// in document pixels — `None` when the root is an explicit
    /// scroller, which owns its own `$scroll` namespace.
    pub fn page_scroll(&self) -> Option<(f32, f32)> {
        let (root_id, _) = self.framed_root()?;
        self.binding_overlay.page_scroll(&root_id)
    }

    /// Whether the framed root pins `id`: the child is authored
    /// `pin: true`, the pin sits on a node the child merely wraps (a
    /// single-child chain down from the child — generated sections
    /// routinely put the pin on the nav frame inside a fit-content
    /// section shell), or the root lists it in `stickyChildren`.
    fn root_pins_child(&self, root_id: &str, id: &str) -> bool {
        let mut cursor = self.schema_node(id);
        while let Some(node) = cursor {
            if node.base().pin == Some(true) {
                return true;
            }
            cursor = match node.children().map(Vec::as_slice) {
                Some([only]) => Some(only),
                _ => None,
            };
        }
        self.schema_node(root_id)
            .and_then(PenNodeExt::container_props)
            .and_then(|props| props.sticky_children.as_ref())
            .is_some_and(|list| list.iter().any(|item| item == id))
    }

    /// The authored pin nearest the given edge of the framed root, if
    /// any: a `pin: true` direct child flush with the root's top (or
    /// bottom) edge. Authored pins beat every heuristic below and apply
    /// to every device kind, since a landing page pins its nav just as
    /// deliberately as a phone screen pins its tab bar.
    fn authored_pin_at_edge(&self, bottom: bool) -> Option<(String, Rect)> {
        let page = self.scene.active_page()?;
        let root = page.children.first()?;
        let root_top = root.bounds.origin.y;
        let root_bottom = root_top + root.bounds.size.y;
        root.children
            .iter()
            .filter(|child| {
                let height = child.bounds.size.y;
                !child.hidden && height.is_finite() && height > 0.0 && height <= 200.0
            })
            .filter(|child| self.root_pins_child(&root.id, &child.id))
            .find(|child| {
                let gap = if bottom {
                    root_bottom - (child.bounds.origin.y + child.bounds.size.y)
                } else {
                    child.bounds.origin.y - root_top
                };
                (-1.0..=2.0).contains(&gap)
            })
            .map(|child| (child.id.clone(), child.bounds))
    }

    /// Detect a pinnable bottom nav among the framed root's direct
    /// children. An authored `pin: true` child flush with the bottom
    /// edge wins outright; otherwise (phone only) semantic candidates
    /// take precedence over the positional heuristic, and document
    /// order breaks ties within each pass.
    pub fn pinned_nav_candidate(&self, phone: bool) -> Option<(String, Rect)> {
        if let Some(pinned) = self.authored_pin_at_edge(true) {
            return Some(pinned);
        }
        if !phone {
            return None;
        }
        let page = self.scene.active_page()?;
        let root = page.children.first()?;
        let root_bottom = root.bounds.origin.y + root.bounds.size.y;
        let valid = |node: &SceneNode| {
            let height = node.bounds.size.y;
            !node.hidden && height.is_finite() && height > 0.0 && height <= 200.0
        };
        let bottom_gap =
            |node: &SceneNode| root_bottom - (node.bounds.origin.y + node.bounds.size.y);

        // `role="bottom-tab-bar"` is OpenPencil's canonical authored
        // contract. Once a direct child carries it, App Mode owns its
        // placement: pin it even when a short/overflowing flex layout left
        // the authored y away from the root's bottom edge.
        for child in &root.children {
            if valid(child) && self.node_has_bottom_tab_role(&child.id) {
                return Some((child.id.clone(), child.bounds));
            }
        }

        for child in &root.children {
            if !valid(child) {
                continue;
            }
            let gap = bottom_gap(child);
            if (-1.0..=40.0).contains(&gap) && self.node_has_nav_semantics(&child.id) {
                return Some((child.id.clone(), child.bounds));
            }
        }

        for child in &root.children {
            if !valid(child) {
                continue;
            }
            let gap = bottom_gap(child);
            if (-1.0..=2.0).contains(&gap)
                && child.bounds.size.x >= root.bounds.size.x * 0.9
                && child.bounds.size.y <= 120.0
            {
                return Some((child.id.clone(), child.bounds));
            }
        }
        None
    }

    /// Detect a pinnable top status-bar surface among the framed root's
    /// direct children — the symmetric counterpart of
    /// [`Self::pinned_nav_candidate`], mirroring its non-semantic (no
    /// established `SemanticRole` for a status bar) heuristic pass but
    /// anchored to the FIRST child + the top edge instead of the last
    /// candidate + the bottom edge: flush-to-top (small positive gap
    /// tolerated), full-width, and short (a status bar is 20-60 px on
    /// every real device profile — a materially tighter ceiling than
    /// the bottom nav's 120 px so an ordinary page header doesn't get
    /// mistaken for one).
    pub fn pinned_status_bar_candidate(&self, phone: bool) -> Option<(String, Rect)> {
        if let Some(pinned) = self.authored_pin_at_edge(false) {
            return Some(pinned);
        }
        if !phone {
            return None;
        }
        let page = self.scene.active_page()?;
        let root = page.children.first()?;
        let candidate = root.children.first()?;
        let height = candidate.bounds.size.y;
        if candidate.hidden || !height.is_finite() || height <= 0.0 || height > 60.0 {
            return None;
        }
        let top_gap = candidate.bounds.origin.y - root.bounds.origin.y;
        if (-1.0..=2.0).contains(&top_gap) && candidate.bounds.size.x >= root.bounds.size.x * 0.9 {
            return Some((candidate.id.clone(), candidate.bounds));
        }
        None
    }

    fn schema_node(&self, id: &str) -> Option<&jian_ops_schema::node::PenNode> {
        let document = self.runtime.document.as_ref()?;
        let key = document.tree.by_id.get(id).copied()?;
        let node = document.tree.nodes.get(key)?;
        Some(&node.schema)
    }

    fn node_has_bottom_tab_role(&self, id: &str) -> bool {
        self.schema_node(id).is_some_and(node_role_is_bottom_nav)
    }

    fn node_has_nav_semantics(&self, id: &str) -> bool {
        self.schema_node(id).is_some_and(node_semantics_role_is_nav)
    }

    /// Paint the framed root in a scrolled pass, then paint an optional
    /// pinned bottom nav AND an optional pinned top status bar in their
    /// own clipped passes. A focused caret is clipped in the pass that
    /// owns its node and is suppressed outside the root.
    ///
    /// `content_clip` is assumed to already exclude both strips (the
    /// caller — `widget_host::preview_frame::paint_device_frame` —
    /// insets it top and bottom before calling in), so the scrolled
    /// pass 1 never needs to `skip_node` the status bar the way it
    /// does the nav: the clip alone keeps it out of view regardless of
    /// scroll offset, since the clip rect itself never moves.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_framed(
        &self,
        backend: &mut dyn RenderBackend,
        only_root: &str,
        content_clip: Rect,
        content_origin: Point2D,
        fit: f32,
        pinned: Option<&PinnedPaint>,
        pinned_top: Option<&PinnedPaint>,
        now_ms: u64,
    ) {
        let now_ms = self.logical_frame_time(now_ms);
        let _sample = self.begin_shader_sample();
        let scene = self.live_paint_scene();
        let Some(page) = scene.active_page() else {
            return;
        };

        paint_framed_content(
            backend,
            page,
            only_root,
            content_clip,
            content_origin,
            fit,
            pinned.map(|paint| paint.node_id.as_str()),
        );
        for paint in [pinned, pinned_top].into_iter().flatten() {
            paint_framed_pin(backend, page, paint, fit);
        }

        let focused = self.focused_schema_id();
        let in_framed_root = focused.as_ref().is_some_and(|focused_id| {
            page.find(only_root)
                .is_some_and(|root| subtree_contains(root, focused_id))
        });
        if !in_framed_root {
            return;
        }

        let member_of = |paint: &PinnedPaint| {
            focused.as_ref().is_some_and(|focused_id| {
                page.find(&paint.node_id)
                    .is_some_and(|strip| subtree_contains(strip, focused_id))
            })
        };
        let pinned_member = pinned
            .filter(|paint| member_of(paint))
            .or_else(|| pinned_top.filter(|paint| member_of(paint)));
        backend.save();
        if let Some(paint) = pinned_member {
            backend.clip_rect(paint.strip_clip);
            let origin = Point2D::new(
                paint.paint_origin.x - paint.nav_scene_origin.x * fit,
                paint.paint_origin.y - paint.nav_scene_origin.y * fit,
            );
            self.paint_focus_caret(backend, &scene, origin, fit, now_ms);
        } else {
            backend.clip_rect(content_clip);
            self.paint_focus_caret(backend, &scene, content_origin, fit, now_ms);
        }
        backend.restore();
    }
}

fn paint_framed_content(
    backend: &mut dyn RenderBackend,
    page: &ScenePage,
    only_root: &str,
    clip: Rect,
    origin: Point2D,
    fit: f32,
    skip_node: Option<&str>,
) {
    const CULL_MARGIN: f32 = 64.0;
    let cull = Rect::xywh(
        clip.origin.x - CULL_MARGIN,
        clip.origin.y - CULL_MARGIN,
        clip.size.x + CULL_MARGIN * 2.0,
        clip.size.y + CULL_MARGIN * 2.0,
    );
    backend.save();
    backend.clip_rect(clip);
    paint_scene_page_with(
        &mut PaintCx { backend },
        page,
        origin,
        fit,
        cull,
        PaintSceneOptions {
            only_root: Some(only_root),
            skip_node,
        },
    );
    backend.restore();
}

fn paint_framed_pin(
    backend: &mut dyn RenderBackend,
    page: &ScenePage,
    pin: &PinnedPaint,
    fit: f32,
) {
    backend.save();
    backend.clip_rect(pin.strip_clip);
    paint_scene_subtree(
        &mut PaintCx { backend },
        page,
        &pin.node_id,
        pin.paint_origin,
        fit,
    );
    backend.restore();
}

fn subtree_contains(node: &SceneNode, id: &str) -> bool {
    node.id == id
        || node
            .children
            .iter()
            .any(|child| subtree_contains(child, id))
}

fn node_role_is_bottom_nav(node: &jian_ops_schema::node::PenNode) -> bool {
    node.base().role.as_deref() == Some("bottom-tab-bar")
}

fn node_semantics_role_is_nav(node: &jian_ops_schema::node::PenNode) -> bool {
    use jian_ops_schema::semantics::SemanticRole;

    node.gestures_and_semantics()
        .1
        .is_some_and(|semantics| semantics.role == Some(SemanticRole::Nav))
}
