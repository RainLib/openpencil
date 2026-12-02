use super::*;

fn rect(x: f32, y: f32, w: f32, h: f32) -> LocalRect {
    LocalRect {
        origin: [x, y],
        size: [w, h],
    }
}

#[test]
fn pass_bindings_adapt_to_named_uniforms_without_reordering_children() {
    assert_eq!(ANALYTIC.uniform_floats(), 8);
    assert_eq!(SCHARR.uniform_floats(), 0);
    assert_eq!(DISTANCE.children, ["seeds", "coverage"]);
    assert_eq!(
        DISTANCE
            .named_uniforms(&[0.5, 80.0])
            .unwrap()
            .collect::<Vec<_>>(),
        [
            ("unitsPerSeedTexel", &[0.5][..]),
            ("missingDistance", &[80.0][..])
        ],
    );
    assert!(DISTANCE.named_uniforms(&[2.0]).is_none());
    assert_eq!(SCHARR.named_uniforms(&[]).unwrap().count(), 0);
}

#[test]
fn field_size_and_gain_are_bounded_before_ceil() {
    let tile = FieldTile::new(rect(-11.0, -7.0, 2048.0, 34.0), 4.0).unwrap();
    assert_eq!(tile.pixels(), [1024, 17]);
    assert_eq!(tile.density(), 0.5);
    assert_eq!(tile.local_per_texel(), [2.0; 2]);
    assert_eq!(tile.distance_uniforms()[0], 2.0);
    assert_eq!(
        tile.jump_steps().collect::<Vec<_>>(),
        [1024, 512, 256, 128, 64, 32, 16, 8, 4, 2, 1]
    );

    let rounded = FieldTile::new(rect(0.0, 1.0, 1.4, 0.9), 2.0).unwrap();
    assert_eq!(rounded.pixels(), [3, 2]);
    assert_eq!(rounded.distance_uniforms()[0], 0.5);
    assert_eq!(rounded.local_per_texel(), [1.4 / 3.0, 0.45]);
    for size in [0.0, -1.0, f32::NAN, f32::INFINITY, 80_000.0] {
        assert!(FieldTile::new(rect(0.0, 0.0, size, 32.0), 1.0).is_none());
    }
    assert!(FieldTile::new(rect(0.0, 0.0, 10.0, 10.0), f32::NAN).is_none());
}

#[test]
fn rect_and_round_rect_respect_crop_and_dpr() {
    let mut samples = Vec::new();
    for origin in [[0.0, 0.0], [-11.0, -7.0]] {
        let [x, y] = origin;
        let tile = FieldTile::new(rect(x, y, 64.0, 48.0), 1.0).unwrap();
        let bounds = rect(x + 6.0, y + 8.0, 24.0, 29.0);
        let field = Geometry::Rect(bounds).prepare(tile).unwrap();
        samples.push(field.sample(5, 22));
        assert_eq!(field.sample(18, 6).unwrap(), [-1.5, 0.0, -1.0, 1.0]);
        let tile2 = FieldTile::new(tile.crop(), 2.0).unwrap();
        assert_eq!(
            Geometry::Rect(bounds)
                .prepare(tile2)
                .unwrap()
                .sample(20, 44)
                .unwrap(),
            [4.25, 0.5, 0.0, 1.0],
        );
        let rounded = Geometry::RoundRect {
            bounds,
            radius: 4.0,
        }
        .prepare(tile)
        .unwrap();
        let [r, g, b, a] = rounded.sample(6, 8).unwrap();
        assert!((r - (4.0 - 3.5_f32.hypot(3.5))).abs() < 0.00001);
        assert!((g - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.00001);
        assert_eq!(g, -b);
        assert_eq!(a, 1.0);
        assert!(Geometry::RoundRect {
            bounds,
            radius: 13.0
        }
        .prepare(tile)
        .is_none());
    }
    assert_eq!(samples, [Some([-0.5, 1.0, 0.0, 1.0]); 2]);
}

#[test]
fn oval_distance_matches_a_dense_contour_search() {
    let tile = FieldTile::new(rect(0.0, 0.0, 64.0, 48.0), 1.0).unwrap();
    for size in [[21.0, 21.0], [9.0, 31.0], [37.0, 11.0]] {
        let oval = Geometry::Oval(LocalRect {
            origin: [10.0, 4.0],
            size,
        })
        .prepare(tile)
        .unwrap();
        let [cx, cy, hx, hy, ..] = oval.uniforms();
        for [x, y] in [
            [0, 0],
            [10, 6],
            [12, 12],
            [14, 13],
            [13, 36],
            [51, 12],
            [cx as u32, cy as u32],
            [cx as u32 + 3, cy as u32],
        ] {
            let [dx, dy] = [x as f32 + 0.5 - cx, y as f32 + 0.5 - cy];
            let inside = (dx / hx).powi(2) + (dy / hy).powi(2) <= 1.0;
            let min_distance = (0..8192)
                .map(|i| {
                    let (s, c) = (i as f32 * std::f32::consts::TAU / 8192.0).sin_cos();
                    (hx * c - dx).hypot(hy * s - dy)
                })
                .fold(f32::INFINITY, f32::min);
            let [r, g, b, a] = oval.sample(x, y).unwrap();
            assert!((r - if inside { min_distance } else { -min_distance }).abs() < 0.006);
            assert!(g.abs() <= 1.0 && b.abs() <= 1.0 && a == 1.0);
        }
    }
    assert!(Geometry::Oval(rect(0.0, 0.0, 10.0, 0.001))
        .prepare(tile)
        .is_none());
}

#[test]
fn alpha8_has_independent_coverage_sign_and_both_gradients() {
    let tile = FieldTile::new(rect(-11.0, -7.0, 64.0, 48.0), 1.0).unwrap();
    let alpha: Vec<u8> = (0..48)
        .flat_map(|y| {
            (0..64).map(move |x| {
                if (6..30).contains(&x) && (8..37).contains(&y) {
                    255
                } else if (41..58).contains(&x) && (5..19).contains(&y) {
                    191
                } else if (41..58).contains(&x) && (30..43).contains(&y) {
                    64
                } else {
                    0
                }
            })
        })
        .collect();
    let out = alpha_field(tile, &alpha).unwrap();
    let at = |x: usize, y: usize| out[y * 64 + x];
    assert!(out.iter().all(|sample| sample[3] == 1.0));
    assert!(at(5, 22)[0] < 0.0 && at(6, 22)[0] > 0.0);
    assert!(at(49, 12)[0] > 0.0 && at(49, 36)[0] < 0.0);
    assert!(at(5, 22)[1] > 0.9 && at(30, 22)[1] < -0.9);
    assert!(at(18, 6)[2] < -0.9 && at(18, 39)[2] > 0.9);
    assert!((at(10, 22)[0] - 4.472_656).abs() < 0.05);
    assert!(alpha_field(tile, &alpha[..50]).is_none());
    let empty = alpha_field(tile, &vec![127; alpha.len()]).unwrap();
    assert_eq!(empty[0], [-80.0, 0.0, 0.0, 1.0]);
}
