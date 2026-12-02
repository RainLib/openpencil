//! Shared input and presentation state for the measured Shader catalogue.

use op_editor_core::{
    editor_ui_state::{
        AssetCenterFocus as Focus, ShaderCatalogAction as Action, ShaderCatalogControl as Control,
    },
    inner_shadow,
    pen_shader_catalog::{self, CatalogAction},
    AssetCenterTab, EditorState,
};

use super::goodies_pen_catalog_layout::{Action as LayoutAction, CatalogLayout, FamilyRects, Tile};
use super::SceneTemplatePanel;
use crate::widgets::{editor_workspace, host_canvas_geometry as geometry, TOOLBAR_WIDTH};
use crate::{Point2D, Rect};

const HOVER_BASE: usize = 100_000;
const CONTROLS_PER_TILE: usize = 1 + Action::ALL.len();
pub(super) const TILES_PER_FAMILY: usize = Tile::ALL.len();
const MEASURED_HEADER: f32 = 56.0;

pub(super) fn action_label(action: Action) -> &'static str {
    match action {
        Action::Example => "Use Shader Example",
        Action::AddFill => "Add Shader Fill",
        Action::Effect => "Apply Shader Effect",
        Action::CopyFill => "Copy Fill",
    }
}

pub(super) fn control(entry: usize, button: Option<Action>) -> Control {
    Control { entry, button }
}

pub(super) fn slot(c: Control) -> usize {
    c.entry * CONTROLS_PER_TILE + c.button.map_or(0, |button| 1 + button as usize)
}

pub(super) fn from_slot(slot: usize) -> Control {
    control(
        slot / CONTROLS_PER_TILE,
        Action::ALL
            .get((slot % CONTROLS_PER_TILE).wrapping_sub(1))
            .copied(),
    )
}

pub(super) fn hover_token(c: Control) -> usize {
    HOVER_BASE + slot(c)
}

fn split_entry(entry: usize) -> (usize, Tile) {
    (
        entry / TILES_PER_FAMILY,
        Tile::ALL[entry % TILES_PER_FAMILY],
    )
}

pub(super) fn media_rects(rects: FamilyRects) -> [Rect; TILES_PER_FAMILY] {
    let [a, b, c, d] = rects.variants;
    [rects.hero, a, b, c, d]
}

pub(super) fn resolved_action(state: &EditorState, c: Control) -> Action {
    c.resolve(state.selection_count() != 0)
}

fn model_action(state: &EditorState, c: Control) -> CatalogAction {
    match resolved_action(state, c) {
        Action::Example => CatalogAction::UseExample,
        Action::AddFill => CatalogAction::AddFill,
        Action::Effect => CatalogAction::ApplyEffect,
        Action::CopyFill => CatalogAction::CopyFill,
    }
}

pub(super) fn enabled(state: &EditorState, c: Control) -> bool {
    pen_shader_catalog::can_activate(state, c.entry, model_action(state, c))
}

/// The only catalogue dispatch point. Pointer, keyboard, and accessibility
/// pass the same control; the host source broker owns the validated write.
pub(in crate::widgets) fn activate(
    state: &mut EditorState,
    c: Control,
    viewport: (f32, f32),
) -> bool {
    let action = model_action(state, c);
    let centre = (state.selection_count() == 0)
        .then(|| example_center(state, viewport))
        .flatten();
    pen_shader_catalog::activate(state, c.entry, action, centre)
}

fn example_center(state: &EditorState, (w, h): (f32, f32)) -> Option<Point2D> {
    let canvas = geometry::usable_canvas_rect(state, w, h);
    if canvas.size.x <= 0.0 || canvas.size.y <= 0.0 {
        return None;
    }
    Some(if editor_workspace::active(state) {
        let tools = if geometry::toolbar_fits(canvas.size.x) {
            TOOLBAR_WIDTH + 2.0 * geometry::TOOLBAR_INSET_X
        } else {
            0.0
        };
        let stage = geometry::canvas_rect(state, w, h);
        geometry::canvas_doc_point_unclamped(
            state,
            canvas.origin.x + (canvas.size.x + tools) * 0.5,
            stage.origin.y + stage.size.y * 0.5,
        )
    } else {
        geometry::canvas_centre_doc_point(state, w, h)
    })
}

pub(in crate::widgets) fn open_goodies_from_trigger(state: &mut EditorState, now_ms: u64) {
    let scope = inner_shadow::ShaderGalleryScope::capture(state);
    state.editor_ui.open_goodies(now_ms);
    state.editor_ui.scene_template_center.shader_effect_scope = scope;
}

impl SceneTemplatePanel<'_> {
    pub(super) fn shader_layout(&self, panel: Rect) -> CatalogLayout {
        // The two measured desktop sizes have inline tabs in a 56 px header.
        // Below that range, keep the existing stacked/touch tabs out of the clip.
        let shift =
            self.header_height_for(panel) + self.tab_row_height_for(panel) - MEASURED_HEADER;
        let body_panel = Rect::xywh(
            panel.origin.x,
            panel.origin.y + shift,
            panel.size.x,
            panel.size.y - shift,
        );
        CatalogLayout::new(
            body_panel,
            pen_shader_catalog::families().map_or(0, <[_]>::len),
            self.state.editor_ui.scene_template_center.scroll.offset,
        )
    }

    pub(super) fn active_shader_tile(&self) -> Option<usize> {
        let center = &self.state.editor_ui.scene_template_center;
        let hover = center.hover.and_then(|token| {
            let entry = from_slot(token.checked_sub(HOVER_BASE)?).entry;
            pen_shader_catalog::tile(entry).map(|_| entry)
        });
        hover.or(match center.chrome_focus {
            Focus::ShaderCatalog(c) => Some(c.entry),
            _ => None,
        })
    }

    pub(in crate::widgets) fn shader_control_at(
        &self,
        panel: Rect,
        point: Point2D,
        hover_probe: bool,
    ) -> Option<Control> {
        let layout = self.shader_layout(panel);
        let (family, tile) = layout.tile_at(point)?;
        let entry = family * TILES_PER_FAMILY
            + match tile {
                Tile::Hero => 0,
                Tile::Variant(n) => n + 1,
            };
        if hover_probe || self.active_shader_tile() == Some(entry) {
            if let Some(button) = layout.action_at(family, tile, point) {
                return Some(control(entry, Some(Action::ALL[button as usize])));
            }
            // A click between buttons belongs to the revealed frame, not to
            // the underlying body. A hover in that gap keeps the frame open.
            if !hover_probe
                && layout
                    .actions(family, tile)
                    .is_some_and(|menu| menu.bounds.contains(point))
            {
                return None;
            }
        }
        Some(control(entry, None))
    }

    pub(in crate::widgets) fn shader_hover_at(&self, panel: Rect, point: Point2D) -> Option<usize> {
        self.shader_control_at(panel, point, true).map(hover_token)
    }

    /// Only intersecting media images, with no prefetch beyond the clip.
    /// Web drains this iterator immediately from the paint pass; it never
    /// queues a request for a tile that has moved out of view.
    pub fn visible_shader_posters(&self, panel: Rect) -> impl Iterator<Item = (u64, String)> {
        let layout = self.shader_layout(panel);
        let families = (self.tab() == AssetCenterTab::Shaders)
            .then(pen_shader_catalog::families)
            .flatten();
        self.featured_posters(panel)
            .into_iter()
            .chain(layout.visible_families().flat_map(move |i| {
                let rects = layout.family(i).map(media_rects).into_iter().flatten();
                rects.enumerate().filter_map(move |(tile, rect)| {
                    layout.clipped(rect)?;
                    let url = families?.get(i)?.tiles[tile].still_url();
                    Some((poster_id(&url), url))
                })
            }))
    }
}

pub(super) fn control_rect(layout: CatalogLayout, c: Control) -> Option<Rect> {
    let (family, tile) = split_entry(c.entry);
    if let Some(button) = c.button {
        Some(
            layout
                .actions(family, tile)?
                .button(LayoutAction::ALL[button as usize]),
        )
    } else {
        layout.family(family)?.tile(tile)
    }
}

pub(super) fn poster_id(url: &str) -> u64 {
    // Catalogue paths contain a validated 20-character lowercase content ID.
    // Keep a separate renderer cache namespace from authored image sources.
    let prefix = url
        .rsplit('/')
        .next()
        .and_then(|name| name.get(..12))
        .and_then(|prefix| u64::from_str_radix(prefix, 16).ok());
    0x706e_0000_0000_0000 | prefix.unwrap_or_default()
}

/// Persist viewport reclamping so shrinking and expanding again cannot
/// resurrect an offset that was already beyond the end in the smaller grid.
pub fn reconcile_shader_catalog_viewport(
    state: &mut EditorState,
    (width, height): (f32, f32),
    resized: bool,
) {
    if !state.editor_ui.scene_template_center.open
        || state.editor_ui.scene_template_center.tab != AssetCenterTab::Shaders
    {
        return;
    }
    let Some(panel) =
        crate::widgets::host_overlay_geometry::scene_template_panel_rect(state, width, height)
    else {
        return;
    };
    let Some(view) = SceneTemplatePanel::for_editor(state) else {
        return;
    };
    let offset = view.shader_layout(panel).scroll;
    let center = &mut state.editor_ui.scene_template_center;
    if resized || offset != center.scroll.offset {
        center.scroll.offset = offset;
        center.hover = None;
    }
}
