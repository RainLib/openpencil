//! The Featured feed uses the same template previews, design guides and shader
//! catalogue as their detail pages. Only its layout and scrolling are distinct.

use super::{
    goodies_catalog::poster_id, goodies_catalog_paint::paint_media, SceneTemplateHit,
    SceneTemplatePanel,
};
use crate::widgets::PaintCx;
use crate::{Color, ImageDrawMode, Point2D, Rect, TextLayout};
use op_editor_core::editor_ui_state::ShaderCatalogControl;
use op_editor_core::scene_template_catalog::{
    scene_template_catalogue, SceneTemplateDefinition, TemplateScene,
};
use op_editor_core::{pen_shader_catalog, AssetCenterTab, EditorState, Locale};

const MEDIA_Y: [f32; 3] = [108.0, 556.0, 822.0];
const TITLE_Y: [f32; 3] = [64.0, 522.0, 788.0];
const HEIGHT: [f32; 3] = [360.0, 148.0, 200.0];
const HOVER: usize = 0x150000;

pub(in crate::widgets) fn system_hover(i: usize) -> usize {
    HOVER + 32 + i
}

fn styles() -> impl Iterator<Item = &'static SceneTemplateDefinition> {
    let templates = scene_template_catalogue()
        .iter()
        .filter(|t| t.style_guide.is_some());
    templates
        .clone()
        .filter(|t| t.scene == TemplateScene::Web)
        .chain(templates.clone().filter(|t| t.scene == TemplateScene::App))
        .chain(templates.filter(|t| !matches!(t.scene, TemplateScene::Web | TemplateScene::App)))
        .take(12)
}

fn count(row: usize) -> usize {
    match row {
        0 => styles().count(),
        1 => pen_shader_catalog::families().map_or(0, |f| f.len().min(12)),
        _ => super::goodies_design_systems::cards().len(),
    }
}

fn width(row: usize, index: usize) -> f32 {
    match row {
        0 if index < 4 => 202.5,
        0 => 518.0,
        1 => 263.0,
        _ => 320.0,
    }
}

fn text(cx: &mut PaintCx<'_>, caption: &str, pos: Point2D, size: f32, color: Color) {
    cx.backend.draw_text(
        &TextLayout::single_run(caption, "system-ui", size, color.to_jian(), Point2D::ZERO)
            .with_font_weight(600),
        pos,
    );
}

impl SceneTemplatePanel<'_> {
    pub(in crate::widgets) fn featured(&self) -> bool {
        self.tab() == AssetCenterTab::Templates
            && self
                .state
                .editor_ui
                .scene_template_center
                .entrance_started_ms
                .is_some()
            && !self.state.editor_ui.touch_chrome()
    }

    pub(super) fn featured_clip(&self, panel: Rect) -> Rect {
        let y = panel.origin.y + self.header_height_for(panel) + self.tab_row_height_for(panel);
        Rect::xywh(
            panel.origin.x + 9.0,
            y,
            (panel.size.x - 28.0).max(0.0),
            (panel.origin.y + panel.size.y - y - 1.0).max(0.0),
        )
    }

    fn base_y(&self, panel: Rect) -> f32 {
        panel.origin.y + self.tab_row_height_for(panel)
            - self
                .state
                .editor_ui
                .scene_template_center
                .scroll
                .offset
                .clamp(0.0, self.featured_max_scroll(panel))
    }

    pub(super) fn featured_max_scroll(&self, panel: Rect) -> f32 {
        (1070.0 + self.tab_row_height_for(panel) - panel.size.y).max(0.0)
    }

    fn row_max(&self, panel: Rect, row: usize) -> f32 {
        let gap = if row == 0 { 16.0 } else { 24.0 };
        let extent = (0..count(row))
            .map(|index| width(row, index) + gap)
            .sum::<f32>()
            - gap;
        (extent - self.featured_clip(panel).size.x + 12.0).max(0.0)
    }

    fn tiles(&self, panel: Rect, row: usize) -> impl Iterator<Item = (usize, Rect)> {
        let center = &self.state.editor_ui.scene_template_center;
        let mut x = panel.origin.x + if row == 0 { 21.0 } else { 17.0 }
            - center.featured_scroll_x[row].clamp(0.0, self.row_max(panel, row));
        let y = self.base_y(panel) + MEDIA_Y[row];
        (0..count(row)).map(move |index| {
            let w = width(row, index);
            let rect = Rect::xywh(x, y, w, HEIGHT[row]);
            x += w + if row == 0 { 16.0 } else { 24.0 };
            (index, rect)
        })
    }

    fn featured_tile(&self, panel: Rect, point: Point2D) -> Option<(usize, usize)> {
        if !self.featured_clip(panel).contains(point) {
            return None;
        }
        (0..3).find_map(|row| {
            self.tiles(panel, row)
                .find(|(_, r)| r.contains(point))
                .map(|(index, _)| (row, index))
        })
    }

    pub(in crate::widgets) fn featured_hover(&self, panel: Rect, point: Point2D) -> Option<usize> {
        self.featured_tile(panel, point)
            .map(|(r, i)| HOVER + r * 16 + i)
    }

    pub(in crate::widgets) fn featured_hit(
        &self,
        panel: Rect,
        point: Point2D,
    ) -> Option<SceneTemplateHit> {
        let (row, index) = self.featured_tile(panel, point)?;
        match row {
            0 => Some(SceneTemplateHit::CopyFeaturedStyle(
                styles().nth(index)?.style_guide.clone()?,
            )),
            1 => Some(SceneTemplateHit::ExploreShader(ShaderCatalogControl {
                entry: index * 5,
                button: None,
            })),
            _ => Some(SceneTemplateHit::ApplyDesignSystem(index)),
        }
    }

    pub(super) fn featured_posters(&self, panel: Rect) -> Vec<(u64, String)> {
        if !self.featured() {
            return vec![];
        }
        let clip = self.featured_clip(panel);
        self.tiles(panel, 1)
            .filter(|(_, r)| intersects(*r, clip))
            .filter_map(|(i, _)| {
                let url = pen_shader_catalog::families()?.get(i)?.tiles[0].still_url();
                Some((poster_id(&url), url))
            })
            .collect()
    }

    pub(in crate::widgets) fn paint_featured(&self, cx: &mut PaintCx<'_>, panel: Rect) {
        let clip = self.featured_clip(panel);
        let center = &self.state.editor_ui.scene_template_center;
        let zh = self.locale == Locale::ZhCn;
        let headings = if zh {
            ["样式", "着色器", "设计系统"]
        } else {
            ["Styles", "Shaders", "Design Systems"]
        };
        cx.backend.save();
        cx.backend.clip_rect(clip);
        for (row, heading) in headings.into_iter().enumerate() {
            let top = self.base_y(panel);
            text(
                cx,
                heading,
                Point2D::new(panel.origin.x + 17.0, top + TITLE_Y[row] + 15.0),
                14.0,
                self.theme.foreground,
            );
            for (i, rect) in self.tiles(panel, row).filter(|(_, r)| intersects(clip, *r)) {
                if row == 1 {
                    if let Some(family) = pen_shader_catalog::families().and_then(|f| f.get(i)) {
                        paint_media(cx, rect, &family.tiles[0], i * 5);
                        text(
                            cx,
                            &family.family,
                            Point2D::new(rect.origin.x, rect.origin.y + rect.size.y + 28.0),
                            12.0,
                            self.theme.foreground,
                        );
                    }
                } else if row == 2 {
                    self.paint_system_card(cx, rect, i);
                } else if let Some(template) = styles().nth(i) {
                    cx.backend.save();
                    cx.backend.clip_round_rect(rect, 6.0);
                    if let Some(page) =
                        crate::widgets::scene_template_previews::featured_style_preview(
                            &template.id,
                        )
                    {
                        cx.backend.fill_rect(rect, self.theme.card);
                        self.paint_preview_image(cx, rect, Some(page), ImageDrawMode::Fit);
                    } else {
                        self.paint_card_picture(cx, rect, template);
                    }
                    cx.backend.restore();
                }
                if center.hover == Some(HOVER + row * 16 + i) {
                    cx.backend
                        .stroke_round_rect(rect, 6.0, self.theme.primary, 2.0);
                    let title = if row == 0 {
                        if zh {
                            "复制给 Agent"
                        } else {
                            "Copy to Agent"
                        }
                    } else if row == 1 {
                        if zh {
                            "查看着色器"
                        } else {
                            "View shader"
                        }
                    } else if zh {
                        "应用变量"
                    } else {
                        "Apply variables"
                    };
                    let width = cx.backend.measure_text_family(title, 12.0, "system-ui") + 18.0;
                    let badge = Rect::xywh(
                        rect.origin.x + (rect.size.x - width) / 2.0,
                        rect.origin.y + rect.size.y / 2.0 - 12.0,
                        width,
                        24.0,
                    );
                    cx.backend.fill_round_rect(badge, 5.0, Color::WHITE);
                    text(
                        cx,
                        title,
                        badge.origin + Point2D::new(9.0, 16.0),
                        12.0,
                        Color::BLACK,
                    );
                }
            }
        }
        cx.backend.restore();
    }
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.origin.x < b.origin.x + b.size.x
        && a.origin.x + a.size.x > b.origin.x
        && a.origin.y < b.origin.y + b.size.y
        && a.origin.y + a.size.y > b.origin.y
}

/// A horizontal trackpad gesture scrolls its row independently of the page.
pub fn scroll_featured_row(
    state: &mut EditorState,
    panel: Rect,
    point: Point2D,
    dx: f32,
) -> Option<bool> {
    let view = SceneTemplatePanel::for_editor(state)?;
    if !view.featured()
        || !dx.is_finite()
        || dx == 0.0
        || !view.featured_clip(panel).contains(point)
    {
        return None;
    }
    let y = point.y - view.base_y(panel);
    let row = (0..3).find(|&r| y >= TITLE_Y[r] && y <= MEDIA_Y[r] + HEIGHT[r] + 32.0)?;
    let max = view.row_max(panel, row);
    let center = &mut state.editor_ui.scene_template_center;
    let old = center.featured_scroll_x[row];
    center.featured_scroll_x[row] = (old - dx).clamp(0.0, max);
    center.hover = None;
    Some(old != center.featured_scroll_x[row])
}
