//! Device-pixel tile partition for bounded canvas quality restoration.

use op_editor_ui::widgets::browser_canvas::intersection;
use op_editor_ui::{Point2D, Rect};

pub(super) fn damage_tiles(view: Rect, dpi: f32, damage: impl Iterator<Item = Rect>) -> Vec<Rect> {
    // Split on whole pixels to avoid antialias seams in the backing. Limit
    // both axes so a wide Retina viewport does not create a heavyweight strip.
    damage_tiles_with_device_size(view, dpi, Point2D::splat(512.0), damage)
}

pub(super) fn damage_tiles_with_device_size(
    view: Rect,
    dpi: f32,
    tile_device_size: Point2D,
    damage: impl Iterator<Item = Rect>,
) -> Vec<Rect> {
    if !dpi.is_finite() || dpi <= 0.0 || !view.size.is_finite() || !view.origin.is_finite() {
        return Vec::new();
    }
    let original = damage
        .filter_map(|rect| intersection(view, rect))
        .collect::<Vec<_>>();
    let Some(bounds) = original.iter().copied().reduce(|a, b| {
        let origin = a.origin.min(b.origin);
        Rect {
            origin,
            size: (a.origin + a.size).max(b.origin + b.size) - origin,
        }
    }) else {
        return Vec::new();
    };
    let origin = (bounds.origin * dpi).floor() / dpi;
    let end = ((bounds.origin + bounds.size) * dpi).ceil() / dpi;
    let bounds = Rect {
        origin,
        size: end - origin,
    };
    let edge = tile_device_size / dpi;
    let mut tiles = Vec::new();
    for row in 0..(bounds.size.y / edge.y).ceil() as u32 {
        for col in 0..(bounds.size.x / edge.x).ceil() as u32 {
            let origin = bounds.origin + Point2D::new(col as f32 * edge.x, row as f32 * edge.y);
            let tile = Rect {
                origin,
                size: edge.min(bounds.origin + bounds.size - origin),
            };
            if let Some(visible) = intersection(tile, view).filter(|tile| {
                original
                    .iter()
                    .any(|damage| intersection(*tile, *damage).is_some())
            }) {
                tiles.push(visible);
            }
        }
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disconnected_damage_does_not_schedule_the_gap_and_tiles_share_pixel_edges() {
        let view = Rect::xywh(0.0, 0.0, 1800.0, 900.0);
        let a = Rect::xywh(5.3, 7.9, 300.0, 443.0);
        let b = Rect::xywh(1574.4, 681.1, 290.0, 100.0);
        let tiles = damage_tiles(view, 2.0, [a, b].into_iter());
        assert!(!tiles.is_empty());
        assert!(tiles.iter().all(|tile| {
            tile.size.max_element() <= 256.0
                && (tile.origin * 2.0).fract() == Point2D::ZERO
                && (tile.size * 2.0).fract() == Point2D::ZERO
                && (intersection(*tile, a).is_some() || intersection(*tile, b).is_some())
        }));
        for (i, tile) in tiles.iter().enumerate() {
            assert!(tiles[..i]
                .iter()
                .all(|other| intersection(*tile, *other).is_none()));
        }
    }
}
