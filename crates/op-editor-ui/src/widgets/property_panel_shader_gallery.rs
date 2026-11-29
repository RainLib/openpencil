//! Compact Fill-only shader gallery. The cards show fixed samples rendered
//! with the built-in SkSL, so opening the gallery doesn't animate extra nodes.

use super::canvas_viewport_image::{
    has_cached_image_bytes, note_pending_decode, required_raster_edge, store_remote_image_bytes,
};
use super::property_panel_fill::SelectHit;
use super::property_panel_shader_body::label;
use super::property_panel_shader_model::ShaderSourceChoice;
use super::PaintCx;
use crate::{ImageDrawMode, Rect, Theme};

const PAD: f32 = 8.0;
const GAP: f32 = 6.0;
const HEADER: f32 = 31.0;
const FOOTER: f32 = 28.0;
const DESIRED_CARD: f32 = 89.0;
const GALLERY_H: f32 = HEADER + DESIRED_CARD * 2.0 + GAP * 2.0 + FOOTER + PAD;

pub(crate) fn popup_rect(anchor: Rect, viewport: Rect) -> Rect {
    let width = viewport.size.x.min(300.0);
    let height = GALLERY_H.min(viewport.size.y);
    let bottom = viewport.origin.y + viewport.size.y;
    let below = anchor.origin.y + anchor.size.y + 4.0;
    let above = anchor.origin.y - height - 4.0;
    let y = if below + height <= bottom {
        below
    } else if above >= viewport.origin.y {
        above
    } else {
        bottom - height
    };
    Rect::xywh(
        viewport.origin.x + viewport.size.x - width,
        y,
        width,
        height,
    )
}

pub(crate) fn card_rect(gallery: Rect, row: usize) -> Rect {
    let x = gallery.origin.x + PAD;
    let y = gallery.origin.y + HEADER;
    let width = (gallery.size.x - PAD * 2.0).max(0.0);
    let height = ((gallery.size.y - HEADER - FOOTER - PAD - GAP * 2.0) / 2.0).max(0.0);
    if row == 4 {
        Rect::xywh(x, y + 2.0 * (height + GAP), width, FOOTER)
    } else {
        let width = ((width - GAP) / 2.0).max(0.0);
        Rect::xywh(
            x + (row % 2) as f32 * (width + GAP),
            y + (row / 2) as f32 * (height + GAP),
            width,
            height,
        )
    }
}

pub(crate) fn hit(gallery: Rect, point: crate::Point2D) -> SelectHit {
    if !gallery.contains(point) {
        return SelectHit::Outside;
    }
    (0..ShaderSourceChoice::ALL.len())
        .find(|row| card_rect(gallery, *row).contains(point))
        .map_or(SelectHit::Inside, SelectHit::Row)
}

pub(crate) fn paint(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    hover: Option<usize>,
    active: Option<ShaderSourceChoice>,
) {
    cx.backend.fill_round_rect(rect, 8.0, theme.popover);
    cx.backend.stroke_round_rect(rect, 8.0, theme.border, 1.0);
    cx.backend.save();
    cx.backend.clip_rect(rect);
    let heading = Rect::xywh(
        rect.origin.x + PAD,
        rect.origin.y,
        rect.size.x - PAD * 2.0,
        HEADER,
    );
    label(
        cx,
        heading,
        "Shader Gallery",
        heading.origin.y + 20.0,
        13.0,
        theme.foreground,
    );
    for (row, choice) in ShaderSourceChoice::ALL.iter().copied().enumerate() {
        let card = card_rect(rect, row);
        let hovered = hover == Some(row);
        let selected = active == Some(choice);
        cx.backend.fill_round_rect(card, 5.0, theme.muted);
        if choice != ShaderSourceChoice::Custom && card.size.y > 24.0 {
            let picture = Rect::xywh(
                card.origin.x + 1.0,
                card.origin.y + 1.0,
                card.size.x - 2.0,
                card.size.y - 21.0,
            );
            paint_thumbnail(cx, picture, row, choice);
            if hovered {
                let action = Rect::xywh(
                    picture.origin.x + 3.0,
                    picture.origin.y + (picture.size.y - 20.0) * 0.5,
                    picture.size.x - 6.0,
                    20.0,
                );
                cx.backend.fill_round_rect(action, 4.0, theme.popover);
                let action_label = Rect::xywh(
                    action.origin.x + 6.0,
                    action.origin.y,
                    action.size.x - 12.0,
                    action.size.y,
                );
                label(
                    cx,
                    action_label,
                    "Apply Fill",
                    action.origin.y + 14.0,
                    11.0,
                    theme.foreground,
                );
            }
        }
        let name = Rect::xywh(
            card.origin.x + 6.0,
            card.origin.y,
            (card.size.x - 12.0).max(0.0),
            card.size.y,
        );
        label(
            cx,
            name,
            choice.label(),
            card.origin.y + card.size.y - 6.0,
            11.0,
            theme.foreground,
        );
        cx.backend.stroke_round_rect(
            card,
            5.0,
            if selected || hovered {
                theme.primary
            } else {
                theme.border
            },
            1.0,
        );
    }
    cx.backend.restore();
}

fn paint_thumbnail(cx: &mut PaintCx<'_>, rect: Rect, row: usize, choice: ShaderSourceChoice) {
    let Some(encoded) = thumbnail(choice) else {
        return;
    };
    paint_encoded_thumbnail(cx, rect, 0x388f_d617_9ab7_10d2 + row as u64, encoded, 4.0);
}

fn paint_encoded_thumbnail(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    image_id: u64,
    encoded: &'static [u8],
    radius: f32,
) {
    if !has_cached_image_bytes(image_id) {
        store_remote_image_bytes(image_id, encoded.to_vec());
    }
    let edge = required_raster_edge(rect, cx.backend.dpi_scale());
    let ready = cx.backend.image_decoded(image_id, encoded, edge);
    if !ready {
        note_pending_decode(image_id, edge);
    }
    if ready || cx.backend.image_resident(image_id) {
        cx.backend.save();
        cx.backend.clip_round_rect(rect, radius);
        cx.backend
            .draw_image_with_mode(rect, image_id, encoded, ImageDrawMode::Fill);
        cx.backend.restore();
    }
}

// The initial Web bootstrap does not need the raster cards. Request them
// through the same single-flight cache as the other shipped galleries.
macro_rules! thumbnail_asset {
    ($name:literal) => {{
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = Some(include_bytes!(concat!("../../assets/shader_gallery/", $name)).as_slice());
        #[cfg(target_arch = "wasm32")]
        let bytes = {
            use op_editor_core::web_assets::{installed_bytes, request};
            const ROUTE: &str = concat!("/pkg/assets/shader_gallery/", $name);
            let result = installed_bytes(ROUTE);
            if result.is_none() {
                request(ROUTE);
            }
            result
        };
        bytes
    }};
}

fn thumbnail(choice: ShaderSourceChoice) -> Option<&'static [u8]> {
    use ShaderSourceChoice::*;
    match choice {
        IridescentGlass => thumbnail_asset!("iridescent_glass.png"),
        SparkBurst => thumbnail_asset!("spark_burst.png"),
        Candlesticks => thumbnail_asset!("candlesticks_3d.png"),
        Turbulence => thumbnail_asset!("turbulence.png"),
        Custom => None,
    }
}

pub(crate) fn paint_tube_thumbnail(cx: &mut PaintCx<'_>, rect: Rect) {
    if let Some(encoded) = thumbnail_asset!("tube_real_usage.jpg") {
        paint_encoded_thumbnail(cx, rect, 0x388f_d617_9ab7_10e0, encoded, 6.0);
    }
}
