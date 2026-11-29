//! Raster numerical reference and optional Alpha8 fallback. The SkSL stages
//! implement the same math with F16 storage between passes.

use super::{AnalyticField, FieldTile};

pub(super) fn analytic_sample(f: AnalyticField, x: u32, y: u32) -> Option<[f32; 4]> {
    if x >= f.tile.pixels[0] || y >= f.tile.pixels[1] {
        return None;
    }
    let [sx, sy] = f.tile.local_per_texel();
    let p = [
        (x as f32 + 0.5) * sx - f.center[0],
        (y as f32 + 0.5) * sy - f.center[1],
    ];
    let [d, gx, gy] = if f.oval {
        oval(p, f.half_size)
    } else {
        box_field(p, f.half_size, f.radius)
    };
    Some([d, gx * sx, -gy * sy, 1.0])
}

fn sign(v: f32) -> f32 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

fn box_field(p: [f32; 2], h: [f32; 2], r: f32) -> [f32; 3] {
    let x = p[0].abs() - h[0] + r;
    let y = p[1].abs() - h[1] + r;
    let ox = x.max(0.0);
    let oy = y.max(0.0);
    let diagonal = ox.hypot(oy);
    let [nx, ny] = if diagonal > 0.0 {
        [ox / diagonal, oy / diagonal]
    } else if x > y {
        [1.0, 0.0]
    } else {
        [0.0, 1.0]
    };
    [
        r - diagonal - x.max(y).min(0.0),
        -nx * sign(p[0]),
        -ny * sign(p[1]),
    ]
}

fn oval(p: [f32; 2], h: [f32; 2]) -> [f32; 3] {
    if h[0] == h[1] {
        let d = p[0].hypot(p[1]);
        return if d > 0.0 {
            [h[0] - d, -p[0] / d, -p[1] / d]
        } else {
            [h[0], 0.0, 0.0]
        };
    }
    let swap = h[0] < h[1];
    let [a, b] = if swap { [h[1], h[0]] } else { h };
    let [x, y] = if swap {
        [p[1].abs(), p[0].abs()]
    } else {
        [p[0].abs(), p[1].abs()]
    };
    let qx = x / a;
    let qy = y / b;
    let ratio = a / b;
    let ratio_sq = ratio.powi(2);
    let [u, v] = if x == 0.0 {
        [0.0, 1.0]
    } else if y == 0.0 {
        let u = (qx * ratio_sq / (ratio_sq - 1.0)).min(1.0);
        [u, (1.0 - u * u).max(0.0).sqrt()]
    } else {
        let mut low = qy;
        let mut high = 1.0 + ratio_sq * (qx.hypot(qy) - 1.0).max(0.0);
        let point = |t| [ratio_sq * qx / ((ratio_sq - 1.0) + t), qy / t];
        for _ in 0..32 {
            let t = (low + high) * 0.5;
            let [u, v] = point(t);
            if u * u + v * v > 1.0 {
                low = t;
            } else {
                high = t;
            }
        }
        point((low + high) * 0.5)
    };
    let d = (a * u - x).hypot(b * v - y);
    let distance = if qx * qx + qy * qy <= 1.0 { d } else { -d };
    let nx = u / ratio;
    let ny = v;
    let norm = nx.hypot(ny);
    let [nx, ny] = if swap {
        [ny / norm, nx / norm]
    } else {
        [nx / norm, ny / norm]
    };
    [distance, -nx * sign(p[0]), -ny * sign(p[1])]
}

/// Derive the field from tightly packed Alpha8 in top-left row order,
/// already rasterized/resampled at `tile.pixels()`. Output is row-major
/// RGBA f32 for inspection or conversion to signed RGBA_F16. This uses f32
/// intermediates and so is not expected to be bit-exact with F16 passes.
pub fn alpha_field(tile: FieldTile, coverage: &[u8]) -> Option<Vec<[f32; 4]>> {
    let [w, h] = tile.pixels.map(|n| n as usize);
    if coverage.len() != w * h {
        return None;
    }
    let [gain, missing] = tile.distance_uniforms();
    if coverage.iter().all(|&a| a < 128) {
        return Some(vec![[-missing, 0.0, 0.0, 1.0]; coverage.len()]);
    }
    let mut seeds = seed_coverage(coverage, w, h);
    let mut scratch = vec![EMPTY; seeds.len()];
    for jump in tile.jump_steps() {
        flood(&seeds, &mut scratch, w, h, jump as isize);
        std::mem::swap(&mut seeds, &mut scratch);
    }
    let mut distances: Vec<_> = seeds
        .iter()
        .zip(coverage)
        .enumerate()
        .map(|(i, (&s, &a))| {
            let d = if s == EMPTY {
                missing
            } else {
                let [dx, dy] = seed_delta(s, i % w, i / w);
                (dx * dx + dy * dy).sqrt() * gain
            };
            if a >= 128 {
                d
            } else {
                -d
            }
        })
        .collect();
    drop((seeds, scratch));
    let weights = gaussian_weights();
    let mut row = vec![0.0; distances.len()];
    blur(&distances, &mut row, w, h, [1, 0], &weights);
    blur(&row, &mut distances, w, h, [0, 1], &weights);
    Some(gradient(&distances, w, h))
}

const EMPTY: u32 = u32::MAX;
const OFFSETS: [[isize; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

fn seed_coverage(alpha: &[u8], w: usize, h: usize) -> Vec<u32> {
    let coverage = |x: isize, y: isize| {
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            f32::from(alpha[y as usize * w + x as usize]) / 255.0
        } else {
            0.0
        }
    };
    let mut out = vec![EMPTY; alpha.len()];
    for y in 0..h {
        for x in 0..w {
            let a = coverage(x as isize, y as isize);
            let mut dx = 0.0;
            let mut dy = 0.0;
            let mut count = 0.0;
            for [i, j] in OFFSETS {
                let b = coverage(x as isize + i, y as isize + j);
                if (a - 0.5) * (b - 0.5) < 0.0 {
                    let t = (0.5 - a) / (b - a);
                    dx += t * i as f32;
                    dy += t * j as f32;
                    count += 1.0;
                }
            }
            if count > 0.0 {
                let quantize =
                    |p: usize, delta: f32| ((p as f32 + 0.5 + delta) * 32.0 + 0.5).floor() as u32;
                out[y * w + x] = (quantize(x, dx / count) << 16) | quantize(y, dy / count);
            }
        }
    }
    out
}

fn seed_delta(s: u32, x: usize, y: usize) -> [f32; 2] {
    [
        (s >> 16) as f32 / 32.0 - (x as f32 + 0.5),
        (s & 0xffff) as f32 / 32.0 - (y as f32 + 0.5),
    ]
}

fn flood(src: &[u32], dst: &mut [u32], w: usize, h: usize, jump: isize) {
    for y in 0..h {
        for x in 0..w {
            let mut best = EMPTY;
            let mut best_d = f32::INFINITY;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let j = clamp_index(x as isize + dx * jump, y as isize + dy * jump, w, h);
                    let s = src[j];
                    if s == EMPTY {
                        continue;
                    }
                    let [dx, dy] = seed_delta(s, x, y);
                    let d = dx * dx + dy * dy;
                    if d < best_d {
                        best_d = d;
                        best = s;
                    }
                }
            }
            dst[y * w + x] = best;
        }
    }
}

fn clamp_index(x: isize, y: isize, w: usize, h: usize) -> usize {
    y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize
}

fn gaussian_weights() -> [f32; 10] {
    let weight: [f64; 10] = std::array::from_fn(|i| (-(i as f64).powi(2) / 18.0).exp());
    let sum = weight[0] + 2.0 * weight[1..].iter().sum::<f64>();
    weight.map(|x| (x / sum) as f32)
}

fn blur(
    src: &[f32],
    dst: &mut [f32],
    w: usize,
    h: usize,
    [dx, dy]: [isize; 2],
    weights: &[f32; 10],
) {
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut value = src[i] * weights[0];
            for (r, weight) in weights.iter().enumerate().skip(1) {
                let dx = dx * r as isize;
                let dy = dy * r as isize;
                let a = clamp_index(x as isize - dx, y as isize - dy, w, h);
                let b = clamp_index(x as isize + dx, y as isize + dy, w, h);
                value += (src[a] + src[b]) * weight;
            }
            dst[i] = value;
        }
    }
}

fn gradient(src: &[f32], w: usize, h: usize) -> Vec<[f32; 4]> {
    (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let d = |dx, dy| src[clamp_index(x + dx, y + dy, w, h)];
            let (tl, tr, bl, br) = (d(-1, -1), d(1, -1), d(-1, 1), d(1, 1));
            let gx = (10.0 * (d(1, 0) - d(-1, 0)) + 3.0 * ((tr - tl) + (br - bl))) / 32.0;
            let gy = (10.0 * (d(0, -1) - d(0, 1)) + 3.0 * ((tl - bl) + (tr - br))) / 32.0;
            [src[i], gx, gy, 1.0]
        })
        .collect()
}
