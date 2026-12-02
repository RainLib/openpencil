//! Paint just the measured families and media that intersect the scroller.

use op_editor_core::{
    editor_ui_state::{
        AssetCenterFocus as Focus, ShaderCatalogAction as Action, ShaderCatalogControl,
    },
    pen_shader_catalog,
};

use super::goodies_catalog::{action_label, control, enabled, hover_token, media_rects, poster_id};
use super::goodies_pen_catalog_layout::CatalogLayout;
use super::SceneTemplatePanel;
use crate::image_runtime::{cached_bytes_for, note_pending_decode};
use crate::widgets::canvas_viewport_image::required_raster_edge;
use crate::widgets::PaintCx;
use crate::{Color, ImageDrawMode, Point2D, Rect, TextLayout};

const TILE_RADIUS: f32 = 6.0;

impl SceneTemplatePanel<'_> {
    pub(in crate::widgets) fn paint_shader_gallery(&self, cx: &mut PaintCx<'_>, panel: Rect) {
        let Some(families) = pen_shader_catalog::families() else {
            paint_catalog_wait(self, cx, panel);
            return;
        };
        let layout = self.shader_layout(panel);
        let active = self.active_shader_tile();
        let center = &self.state.editor_ui.scene_template_center;
        cx.backend.save();
        cx.backend.clip_rect(layout.clip);
        for i in layout.visible_families() {
            let Some(family) = layout.family(i) else {
                continue;
            };
            let recipe = &families[i];
            if layout.clipped(family.title).is_some() {
                let fs = family.title.size.y;
                text(
                    cx,
                    &recipe.family,
                    family.title.origin.x,
                    baseline(family.title, fs),
                    fs,
                    self.theme.foreground,
                );
            }
            let [hero, a, b, c, d] = media_rects(family);
            let [ca, cb, cc, cd] = family.variant_captions;
            for (j, (media, caption)) in [hero, a, b, c, d]
                .into_iter()
                .zip([family.hero_caption, ca, cb, cc, cd])
                .enumerate()
            {
                let tile = &recipe.tiles[j];
                let entry = i * recipe.tiles.len() + j;
                if layout.clipped(media).is_some() {
                    paint_media(cx, media, tile, entry);
                    let tile_focus = Focus::ShaderCatalog(control(entry, None));
                    if center.chrome_focus == tile_focus {
                        cx.backend
                            .stroke_round_rect(media, TILE_RADIUS, self.theme.ring, 1.0);
                    }
                    if active == Some(entry) {
                        self.paint_catalog_menu(cx, layout, entry);
                    }
                }
                if layout.clipped(caption).is_some() {
                    let label = if j == 0 && !recipe.caption.is_empty() {
                        &recipe.caption
                    } else {
                        &tile.label
                    };
                    let size = (media.size.x * 0.0085).clamp(11.0, 18.0);
                    self.paint_text(
                        cx,
                        label,
                        caption.origin + Point2D::new(0.0, 8.0 + size),
                        size,
                        self.theme.foreground.with_alpha(0.85),
                    );
                    if let Some(credit) = recipe.credit.as_deref().filter(|_| j == 0) {
                        let credit_size = (media.size.x * 0.0075).clamp(10.0, 16.0);
                        self.paint_text(
                            cx,
                            credit,
                            caption.origin + Point2D::new(0.0, 12.0 + 1.375 * size + credit_size),
                            credit_size,
                            self.theme.muted_foreground,
                        );
                    }
                }
            }
        }
        cx.backend.restore();

        if layout.max_scroll > 0.0 {
            let view = layout.viewport;
            let track_h = (view.size.y - 4.0).max(0.0);
            let thumb = (track_h * view.size.y / layout.scroll_height)
                .max(22.0)
                .min(track_h);
            let top = view.origin.y + 2.0 + (track_h - thumb) * layout.scroll / layout.max_scroll;
            cx.backend.fill_round_rect(
                Rect::xywh(view.origin.x + view.size.x - 8.0, top, 6.0, thumb),
                3.0,
                self.theme.muted_foreground.with_alpha(0.42),
            );
        }
    }

    fn paint_catalog_menu(&self, cx: &mut PaintCx<'_>, layout: CatalogLayout, entry: usize) {
        use super::goodies_pen_catalog_layout::Tile;
        let Some(menu) =
            layout.actions(entry / Tile::ALL.len(), Tile::ALL[entry % Tile::ALL.len()])
        else {
            return;
        };
        let center = &self.state.editor_ui.scene_template_center;
        cx.backend
            .fill_round_rect(menu.bounds, TILE_RADIUS, Color::BLACK.with_alpha(0.80));
        for (action, rect) in Action::ALL.into_iter().zip(menu.buttons) {
            if layout.clipped(rect).is_none() {
                continue;
            }
            let command = control(entry, Some(action));
            let focus = center.chrome_focus == Focus::ShaderCatalog(command);
            let active = enabled(self.state, command);
            self.paint_catalog_command(cx, rect, command, active, focus);
        }
    }

    fn paint_catalog_command(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        command: ShaderCatalogControl,
        active: bool,
        focus: bool,
    ) {
        let token = hover_token(command);
        if active {
            let wash = if self.is_pressed(token) {
                0.22
            } else if self.state.editor_ui.scene_template_center.hover == Some(token) {
                0.12
            } else {
                0.0
            };
            if wash > 0.0 {
                cx.backend
                    .fill_round_rect(rect, 4.0, Color::WHITE.with_alpha(wash));
            }
        }
        if focus {
            cx.backend
                .stroke_round_rect(rect, 4.0, self.theme.ring, 1.0);
        }
        let Some(action) = command.button else { return };
        let size = if rect.size.y >= 20.0 { 11.0 } else { 10.0 };
        let fg = Color::WHITE.with_alpha(if active { 1.0 } else { 0.46 });
        cx.backend.save();
        cx.backend.clip_rect(rect);
        text(
            cx,
            action_label(action),
            rect.origin.x + 6.0,
            baseline(rect, size),
            size,
            fg,
        );
        cx.backend.restore();
    }
}

fn baseline(rect: Rect, size: f32) -> f32 {
    jian_widgets::centered_text_baseline_y(rect, size)
}

fn text(cx: &mut PaintCx<'_>, text: &str, x: f32, y: f32, size: f32, color: Color) {
    let layout = TextLayout::single_run(text, "system-ui", size, color.to_jian(), Point2D::ZERO)
        .with_font_weight(600);
    cx.backend.draw_text(&layout, Point2D::new(x, y));
}

fn paint_catalog_wait(view: &SceneTemplatePanel<'_>, cx: &mut PaintCx<'_>, panel: Rect) {
    use op_editor_core::web_assets::{self, WebAssetState};
    let status = web_assets::state(pen_shader_catalog::ROUTE);
    if status == WebAssetState::Absent {
        pen_shader_catalog::request();
    }
    let label = match status {
        WebAssetState::Failed | WebAssetState::Ready => "Shader catalogue unavailable",
        _ => "Loading Shaders…",
    };
    let body = view.shader_layout(panel).clip;
    view.paint_text(
        cx,
        label,
        body.origin + Point2D::new(24.0, 34.0),
        13.0,
        view.theme.muted_foreground,
    );
}

pub(super) fn paint_media(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    tile: &pen_shader_catalog::Tile,
    entry: usize,
) {
    cx.backend.fill_round_rect(rect, TILE_RADIUS, Color::BLACK);
    let url = tile.still_url();
    let id = poster_id(&url);
    let bytes = cached_bytes_for(id);
    if let Some(encoded) = &bytes {
        let edge = required_raster_edge(rect, cx.backend.dpi_scale());
        if !cx.backend.image_decoded(id, encoded, edge) {
            note_pending_decode(id, edge);
        }
    }
    cx.backend.save();
    cx.backend.clip_round_rect(rect, TILE_RADIUS);
    if cx.backend.image_resident(id) {
        cx.backend.draw_image_with_mode(
            rect,
            id,
            bytes.as_deref().unwrap_or(&[]),
            ImageDrawMode::Fill,
        );
    } else if bytes.is_none() {
        // Web fetches directly from the currently-painted iterator instead
        // of placing poster requests in an ordinary document-image queue.
        #[cfg(all(
            not(target_arch = "wasm32"),
            not(any(target_os = "ios", target_os = "android")),
            not(test)
        ))]
        if pen_shader_catalog::is_still_url(&url) {
            crate::widgets::canvas_viewport_image::note_remote_image_miss(id, &url);
        }
    }
    crate::goodies_video::paint_tile(entry, tile, rect);
    cx.backend.restore();
}
