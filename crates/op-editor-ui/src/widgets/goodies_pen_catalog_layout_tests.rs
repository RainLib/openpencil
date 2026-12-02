use super::{Action, CatalogLayout, Tile};
use crate::{Point2D, Rect};

const FAMILY_COUNT: usize = 75;
const WIDE: Rect = Rect::xywh(16.0, 66.0, 1266.0, 768.0);
const COMPACT: Rect = Rect::xywh(16.0, 66.0, 788.0, 628.0);

fn close(rect: Rect, expected: [f64; 4]) {
    let actual = [rect.origin.x, rect.origin.y, rect.size.x, rect.size.y];
    for (a, e) in actual.into_iter().zip(expected) {
        assert!(
            (f64::from(a) - e).abs() <= 0.001,
            "{actual:?} != {expected:?}"
        );
    }
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

#[test]
fn r208_wide_uses_two_families_per_row_and_stacks_each_hero_over_its_variants() {
    let layout = CatalogLayout::new(WIDE, FAMILY_COUNT, 0.0);
    close(layout.viewport, [17.0, 122.0, 1264.0, 711.0]);
    close(layout.clip, [17.0, 122.0, 1254.0, 711.0]);
    close(layout.content, [25.0, 130.0, 1238.0, 33057.281]);
    assert_eq!(layout.scroll_height, 33073.0);
    assert_eq!(layout.max_scroll, 32362.0);
    assert_eq!(layout.family_columns, 2);
    assert_eq!(layout.visible_families(), 0..2);

    let ascii = layout.family(0).unwrap();
    close(ascii.bounds, [59.656, 164.656, 567.016, 802.531]);
    close(ascii.title, [59.656, 164.656, 567.016, 28.0]);
    close(ascii.hero, [59.656, 214.938, 567.016, 318.938]);
    close(ascii.hero_caption, [59.656, 533.875, 567.016, 40.875]);
    close(ascii.variants[0], [59.656, 594.750, 277.500, 156.094]);
    close(ascii.variants[1], [349.156, 594.750, 277.516, 156.094]);
    close(ascii.variants[2], [59.656, 787.969, 277.500, 156.094]);
    close(ascii.variants[3], [349.156, 787.969, 277.516, 156.094]);
    close(
        ascii.variant_captions[3],
        [349.156, 944.063, 277.516, 23.125],
    );
    close(
        layout.family(1).unwrap().title,
        [661.328, 164.656, 567.016, 28.0],
    );

    let tube = layout.family(71).unwrap();
    close(tube.hero, [661.328, 30643.063, 567.016, 318.938]);
    close(tube.variants[3], [950.828, 31216.094, 277.516, 156.094]);
}

#[test]
fn r208_compact_places_the_same_four_variants_beside_the_hero() {
    let layout = CatalogLayout::new(COMPACT, FAMILY_COUNT, 0.0);
    close(layout.viewport, [17.0, 122.0, 786.0, 571.0]);
    close(layout.clip, [17.0, 122.0, 776.0, 571.0]);
    close(layout.content, [25.0, 130.0, 760.0, 26151.156]);
    assert_eq!(layout.scroll_height, 26167.0);
    assert_eq!(layout.max_scroll, 25596.0);
    assert_eq!(layout.family_columns, 1);
    assert_eq!(layout.visible_families(), 0..2);

    let ascii = layout.family(0).unwrap();
    close(ascii.bounds, [46.266, 154.0, 717.469, 300.469]);
    close(ascii.title, [46.266, 154.0, 717.469, 30.844]);
    close(ascii.hero, [46.266, 204.844, 348.688, 196.125]);
    close(ascii.variants[0], [415.031, 204.844, 168.344, 94.688]);
    close(ascii.variants[1], [595.375, 204.844, 168.359, 94.688]);
    close(ascii.variants[2], [415.031, 336.656, 168.344, 94.688]);
    close(ascii.variants[3], [595.375, 336.656, 168.359, 94.688]);
    close(
        layout.family(1).unwrap().title,
        [46.266, 502.469, 717.469, 30.844],
    );

    let tube = layout.family(71).unwrap();
    close(tube.hero, [46.266, 24946.125, 348.688, 196.125]);
    close(tube.variants[3], [595.375, 25077.938, 168.359, 94.688]);
}

#[test]
fn r208_hero_menu_uses_same_semantic_order_wide_and_compact() {
    for (panel, frame, bounds) in [
        (
            WIDE,
            [63.656, 479.875, 559.016, 50.0],
            [
                [67.656, 483.875, 274.5, 20.0],
                [344.156, 483.875, 274.516, 20.0],
                [67.656, 505.875, 274.5, 20.0],
                [344.156, 505.875, 274.516, 20.0],
            ],
        ),
        (
            COMPACT,
            [50.266, 302.969, 340.688, 94.0],
            [
                [54.266, 306.969, 332.688, 20.0],
                [54.266, 328.969, 332.688, 20.0],
                [54.266, 350.969, 332.688, 20.0],
                [54.266, 372.969, 332.688, 20.0],
            ],
        ),
    ] {
        let layout = CatalogLayout::new(panel, FAMILY_COUNT, 0.0);
        let menu = layout.actions(0, Tile::Hero).unwrap();
        close(menu.bounds, frame);
        for (action, expected) in Action::ALL.into_iter().zip(bounds) {
            let hit = menu.button(action);
            close(hit, expected);
            assert_eq!(layout.action_at(0, Tile::Hero, center(hit)), Some(action));
            assert_eq!(layout.tile_at(center(hit)), Some((0, Tile::Hero)));
        }
    }
}

#[test]
fn r144_detail_menu_has_a_four_row_stack_at_both_measured_widths() {
    let wide = CatalogLayout::new(Rect::xywh(16.0, 66.0, 1266.0, 897.0), FAMILY_COUNT, 0.0);
    let narrow = CatalogLayout::new(Rect::xywh(16.0, 66.0, 728.0, 628.0), FAMILY_COUNT, 0.0);
    let tile = Tile::Variant(0);
    close(
        narrow.family(0).unwrap().tile(tile).unwrap(),
        [385.0, 202.422, 154.203, 86.734],
    );
    let wide = wide.actions(0, tile).unwrap();
    let narrow = narrow.actions(0, tile).unwrap();
    close(wide.bounds, [63.656, 652.844, 269.5, 94.0]);
    close(wide.button(Action::Effect), [67.656, 700.844, 261.5, 20.0]);
    close(narrow.bounds, [389.0, 207.156, 146.203, 78.0]);
    close(
        narrow.button(Action::Effect),
        [393.0, 247.156, 138.203, 16.0],
    );
}

#[test]
fn r208_scroll_keeps_clip_fixed_and_moves_paint_and_hits_together() {
    let initial = CatalogLayout::new(WIDE, FAMILY_COUNT, -6.0);
    assert_eq!(initial.scroll, 0.0);
    // Between columns of the hover menu, but still on the hover-owned tile.
    let gutter = Point2D::new(343.0, 493.0);
    assert_eq!(initial.tile_at(gutter), Some((0, Tile::Hero)));
    assert_eq!(initial.action_at(0, Tile::Hero, gutter), None);

    let scrolled = CatalogLayout::new(WIDE, FAMILY_COUNT, 383.0);
    assert_eq!(scrolled.viewport, initial.viewport);
    assert_eq!(scrolled.clip, initial.clip);
    let ascii = scrolled.family(0).unwrap();
    close(ascii.variants[0], [59.656, 211.750, 277.500, 156.094]);
    close(ascii.variants[2], [59.656, 404.969, 277.500, 156.094]);
    close(
        scrolled.clipped(ascii.hero).unwrap(),
        [59.656, 122.0, 567.016, 28.875],
    );
    assert_eq!(
        scrolled.tile_at(center(ascii.variants[0])),
        Some((0, Tile::Variant(0)))
    );
    assert_eq!(scrolled.tile_at(Point2D::new(70.0, 121.99)), None);
    assert_eq!(scrolled.tile_at(Point2D::new(1275.0, 220.0)), None); // scrollbar
    let menu = scrolled.actions(0, Tile::Hero).unwrap();
    assert_eq!(
        scrolled.action_at(0, Tile::Hero, center(menu.button(Action::Example))),
        None
    );
    assert_eq!(
        scrolled.action_at(0, Tile::Hero, center(menu.button(Action::Effect))),
        Some(Action::Effect)
    );
}

#[test]
fn reveal_scrolls_only_as_far_as_needed_and_clamps_to_the_last_odd_row() {
    let compact = CatalogLayout::new(COMPACT, FAMILY_COUNT, 0.0);
    let hero = compact.family(1).unwrap().hero;
    let scroll = compact.scroll_to_reveal(hero);
    assert_eq!(scroll, 56.4375);
    let revealed = CatalogLayout::new(COMPACT, FAMILY_COUNT, scroll);
    let hero = revealed.family(1).unwrap().hero;
    assert_eq!(revealed.clipped(hero), Some(hero));
    assert_eq!(revealed.scroll_to_reveal(hero), scroll);

    let bottom = CatalogLayout::new(WIDE, FAMILY_COUNT, f32::INFINITY);
    assert_eq!(bottom.scroll, bottom.max_scroll);
    assert_eq!(bottom.visible_families(), 74..75);
    assert!(bottom.family(FAMILY_COUNT).is_none());
    assert!(bottom.actions(74, Tile::Variant(4)).is_none());
}

#[test]
fn a_viewport_in_a_row_gap_or_without_families_returns_no_hits() {
    let panel = Rect::xywh(16.0, 66.0, 1266.0, 75.0);
    let layout = CatalogLayout::new(panel, FAMILY_COUNT, 0.0);
    let first = layout.family(0).unwrap();
    let gap_scroll = first.bounds.origin.y + first.bounds.size.y - layout.clip.origin.y;
    let gap = CatalogLayout::new(panel, FAMILY_COUNT, gap_scroll);
    assert_eq!(gap.visible_families(), 0..0);
    assert_eq!(gap.tile_at(center(gap.clip)), None);

    let empty = CatalogLayout::new(WIDE, 0, 100.0);
    assert_eq!(empty.visible_families(), 0..0);
    assert_eq!(empty.scroll, 0.0);
    assert_eq!(empty.tile_at(center(empty.clip)), None);
}

#[test]
fn translating_the_panel_moves_tiles_and_menu_hits_without_changing_scroll_extent() {
    let panel = Rect::xywh(29.0, 55.0, 1266.0, 768.0);
    let layout = CatalogLayout::new(panel, FAMILY_COUNT, 383.0);
    assert_eq!(layout.max_scroll, 32362.0);
    close(layout.viewport, [30.0, 111.0, 1264.0, 711.0]);
    let tile = Tile::Variant(0);
    close(
        layout.family(0).unwrap().tile(tile).unwrap(),
        [72.656, 200.750, 277.500, 156.094],
    );
    let effect = layout.actions(0, tile).unwrap().button(Action::Effect);
    assert_eq!(
        layout.action_at(0, tile, center(effect)),
        Some(Action::Effect)
    );
}

#[test]
fn r216_switches_at_the_measured_container_edges() {
    // The modal and scroller are the same instance during these resizes.
    // Widths are CSS viewport widths, not the card container thresholds.
    for (viewport, columns, side_by_side, hero_w, detail_w, actions_across, row_h) in [
        (737.0, 1, false, 639.094, 313.547, 2, 20.0),
        (738.0, 1, true, 310.031, 149.016, 1, 16.0),
        (1047.0, 1, true, 452.828, 219.906, 1, 16.0),
        (1048.0, 1, true, 453.281, 220.125, 1, 20.0),
        (1193.0, 1, true, 519.813, 252.422, 1, 20.0),
        (1194.0, 1, true, 520.266, 252.641, 2, 20.0),
        (1259.0, 1, true, 550.094, 267.125, 2, 20.0),
        (1260.0, 2, false, 549.609, 268.797, 2, 20.0),
        (3544.0, 2, true, 799.953, 388.469, 2, 20.0),
        (3545.0, 2, true, 800.203, 388.578, 4, 20.0),
    ] {
        let panel = Rect::xywh(16.0, 66.0, viewport - 32.0, 768.0);
        let layout = CatalogLayout::new(panel, FAMILY_COUNT, 0.0);
        let hero = layout.family(0).unwrap().hero;
        let detail = layout.family(0).unwrap().variants[0];
        assert_eq!(layout.family_columns, columns, "viewport {viewport}");
        assert_eq!(
            hero.origin.y == detail.origin.y,
            side_by_side,
            "viewport {viewport}"
        );
        // Chromium quantizes grid tracks to 1/64 px. Off the two detailed
        // R208 anchors Rust may apportion a remainder one step differently.
        for (actual, expected) in [(hero.size.x, hero_w), (detail.size.x, detail_w)] {
            assert!(
                (actual - expected).abs() < 0.017,
                "{viewport}: {actual} != {expected}"
            );
        }
        let menu = layout.actions(0, Tile::Hero).unwrap();
        let first = menu.button(Action::Example);
        assert_eq!(
            menu.buttons
                .iter()
                .filter(|button| button.origin.y == first.origin.y)
                .count(),
            actions_across,
            "viewport {viewport}",
        );
        assert_eq!(
            layout
                .actions(0, Tile::Variant(0))
                .unwrap()
                .button(Action::Example)
                .size
                .y,
            row_h,
            "viewport {viewport}",
        );
    }
}
