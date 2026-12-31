//! Makes the island, its light and the noise for the clouds: `cargo run --release -p dogfight-tools`
//! writes them to `assets/`.

mod erosion;
mod noise;

use std::fs;

use noise::{fbm, noise2, ridged, worley3};

/// Points along each side of the land.
const N: usize = 2048;
/// Metres between them.
const CELL: f32 = 12.;
const HALF: f32 = N as f32 * CELL / 2.;
/// Must match `SUN` in the rules.
const SUN: [f32; 3] = [-0.62, 0.36, 0.697];
/// Middle and direction of the airfield, height above the sea, half length and width.
const FIELD: ([f32; 2], f32, f32, f32, f32) = ([3300., 5200.], 0.35, 16., 1500., 330.);

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// How much land there is, from 0 in the open sea to 1 inland.
fn mask(x: f32, z: f32) -> f32 {
    let wx = x + (noise2(x / 2600., z / 2600., 11) * 1500.) + noise2(x / 700., z / 700., 12) * 330.;
    let wz = z + (noise2(x / 2600., z / 2600., 13) * 1500.) + noise2(x / 700., z / 700., 14) * 330.;
    // x, z, radius across and along, turn, strength.
    let blobs = [
        (-900., -400., 4900., 3500., 0.5, 1.),
        (2700., 4300., 3000., 2300., 0.3, 0.9),
        (-7300., 6100., 1700., 1150., 1.1, 0.85),
        (6900., -5900., 2100., 1300., -0.7, 0.9),
        (8600., 2300., 900., 700., 0.4, 0.7),
        (-6900., -6700., 1200., 900., 0.2, 0.75),
        (300., 9300., 800., 600., 0., 0.65),
    ];
    let mut land: f32 = 0.;
    for (bx, bz, rx, rz, turn, strength) in blobs {
        let (sin, cos) = f32::sin_cos(turn);
        let (dx, dz) = (wx - bx, wz - bz);
        let (u, v) = ((dx * cos + dz * sin) / rx, (dz * cos - dx * sin) / rz);
        let d = (u * u + v * v).sqrt();
        land = land.max(strength * (1. - smooth(0.25, 1.25, d)));
    }
    land
}

fn raw_height(x: f32, z: f32) -> f32 {
    let land = mask(x, z);
    let shore = land - 0.2;
    if shore < 0. {
        return shore * 420. + fbm(x / 500., z / 500., 4, 5) * 6.;
    }
    let inland = smooth(0.0, 0.62, shore);
    let hills = (fbm(x / 1500., z / 1500., 5, 3) * 0.5 + 0.5) * 190.;
    let peaks = ridged(x / 3300., z / 3300., 7, 7);
    let mountains = peaks.powf(1.7) * 2150. * inland.powf(1.3);
    4. + shore * 90. + hills * inland + mountains
}

fn bilinear(map: &[f32], n: usize, x: f32, z: f32) -> f32 {
    let (x, z) = (x.clamp(0., n as f32 - 1.001), z.clamp(0., n as f32 - 1.001));
    let (i, j) = (x as usize, z as usize);
    let (u, v) = (x - i as f32, z - j as f32);
    let at = |i, j| map[j * n + i];
    (at(i, j) * (1. - u) + at(i + 1, j) * u) * (1. - v) + (at(i, j + 1) * (1. - u) + at(i + 1, j + 1) * u) * v
}

fn flatten(map: &mut [f32]) {
    let ([fx, fz], turn, height, long, wide) = FIELD;
    let (sin, cos) = turn.sin_cos();
    for j in 0..N {
        for i in 0..N {
            let (dx, dz) = (i as f32 * CELL - HALF - fx, j as f32 * CELL - HALF - fz);
            let along = (dx * sin + dz * cos).abs() - long;
            let across = (dx * cos - dz * sin).abs() - wide;
            let away = along.max(0.).hypot(across.max(0.));
            let h = &mut map[j * N + i];
            *h += (height - *h) * (1. - smooth(0., 700., away));
        }
    }
}

/// How much of the sun reaches each point, with soft edges.
fn shadows(map: &[f32]) -> Vec<f32> {
    let flat = SUN[0].hypot(SUN[2]);
    let (dx, dz, rise) = (SUN[0] / flat, SUN[2] / flat, SUN[1] / flat);
    parallel(N, |i, j| {
        let from = map[j * N + i].max(0.) + 1.;
        let mut light: f32 = 1.;
        let mut far = 14.;
        while far < 7000. {
            let (x, z) = (i as f32 + dx * far / CELL, j as f32 + dz * far / CELL);
            if x < 0. || z < 0. || x > N as f32 - 2. || z > N as f32 - 2. {
                break;
            }
            let clear = from + rise * far - bilinear(map, N, x, z);
            light = light.min(0.5 + clear / (far * 0.03 + 2.));
            if light <= 0. {
                return 0.;
            }
            far += 9. + far * 0.012;
        }
        light.clamp(0., 1.)
    })
}

/// How much of the sky each point sees.
fn sky(map: &[f32]) -> Vec<f32> {
    parallel(N, |i, j| {
        let h = map[j * N + i];
        let mut open = 0.;
        for k in 0..12 {
            let (sin, cos) = (k as f32 * std::f32::consts::TAU / 12.).sin_cos();
            let mut steepest: f32 = 0.;
            for far in [1.5_f32, 3., 6., 12., 24., 48.] {
                let there = bilinear(map, N, i as f32 + cos * far, j as f32 + sin * far);
                steepest = steepest.max((there - h) / (far * CELL));
            }
            open += 1. / (1. + steepest * steepest * 1.6).sqrt();
        }
        open / 12.
    })
}

fn parallel(n: usize, f: impl Fn(usize, usize) -> f32 + Sync) -> Vec<f32> {
    let mut out = vec![0.; n * n];
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(12);
    let rows = n.div_ceil(threads);
    std::thread::scope(|scope| {
        for (t, part) in out.chunks_mut(rows * n).enumerate() {
            let f = &f;
            scope.spawn(move || {
                for (k, value) in part.iter_mut().enumerate() {
                    *value = f(k % n, t * rows + k / n);
                }
            });
        }
    });
    out
}

/// Heights in steps of 5 cm from -200 m, each row as differences so that it packs well.
fn pack_heights(map: &[f32], n: usize) -> Vec<u8> {
    let mut out = vec![0; n * n * 2];
    let mut above = vec![0_u16; n];
    for j in 0..n {
        let mut left = 0_u16;
        let mut corner = 0_u16;
        for i in 0..n {
            let now = ((map[j * n + i] + 200.) * 20.).round().clamp(0., 65535.) as u16;
            let guess = left.wrapping_add(above[i]).wrapping_sub(corner);
            let [low, high] = zigzag(now.wrapping_sub(guess)).to_le_bytes();
            // All low bytes come first.
            out[j * n + i] = low;
            out[n * n + j * n + i] = high;
            corner = above[i];
            above[i] = now;
            left = now;
        }
    }
    out
}

fn zigzag(v: u16) -> u16 {
    let v = v.cast_signed();
    ((v << 1) ^ (v >> 15)).cast_unsigned()
}

fn half(map: &[f32], n: usize) -> Vec<f32> {
    parallel(n / 2, |i, j| {
        let at = |i, j| map[j * n + i];
        (at(i * 2, j * 2) + at(i * 2 + 1, j * 2) + at(i * 2, j * 2 + 1) + at(i * 2 + 1, j * 2 + 1)) / 4.
    })
}

/// Billowy noise that repeats on all sides.
fn clouds(n: usize) -> Vec<u8> {
    let slab = |k: usize| {
        parallel(n, |i, j| {
            let p = [i, j, k].map(|v| v as f32 / n as f32);
            let cells = |f: i32, seed| 1. - worley3(p.map(|v| v * f as f32), f, seed);
            let billows = cells(4, 1) * 0.6 + cells(8, 2) * 0.27 + cells(16, 3) * 0.13;
            let soft = noise::tiled(p, 4, 5, 9) * 0.5 + 0.5;
            (billows * 0.72 + soft * 0.45 - 0.18).clamp(0., 1.)
        })
    };
    (0..n).flat_map(slab).map(|v| (v * 255.) as u8).collect()
}

fn main() {
    // Rough shapes first, then the rivers' work on them, coarse and fine.
    let small = N / 2;
    let rough = CELL * 2.;
    let mut land = parallel(small, |i, j| raw_height(i as f32 * rough - HALF, j as f32 * rough - HALF));
    erosion::slide(&mut land, small, rough, 0.95, 60);
    erosion::rain(&mut land, small, rough, 900_000, 90, 5);
    erosion::slide(&mut land, small, rough, 1.05, 30);
    let mut land = {
        let big = parallel(N, |i, j| bilinear(&land, small, i as f32 / 2., j as f32 / 2.));
        parallel(N, |i, j| {
            let h = big[j * N + i];
            let (x, z) = (i as f32 * CELL, j as f32 * CELL);
            let rough = smooth(120., 700., h);
            h + (ridged(x / 330., z / 330., 5, 21) - 0.45) * (3. + 74. * rough) * smooth(0., 30., h)
        })
    };
    erosion::rain(&mut land, N, CELL, 1_700_000, 60, 6);
    erosion::slide(&mut land, N, CELL, 1.45, 20);
    flatten(&mut land);
    let highest = land.iter().copied().fold(0., f32::max);
    println!("highest point {highest:.0} m");

    fs::write("assets/land.bin", pack_heights(&land, N)).unwrap();
    let quarter = half(&half(&land, N), N / 2);
    fs::write("assets/land-small.bin", pack_heights(&quarter, N / 4)).unwrap();
    let (sun, open) = (half(&shadows(&land), N), half(&sky(&land), N));
    let bytes = |map: &[f32]| map.iter().map(|v| (v * 63. + 0.5) as u8 * 4).collect::<Vec<u8>>();
    fs::write("assets/light.bin", [bytes(&sun), bytes(&open)].concat()).unwrap();
    fs::write("assets/clouds.bin", clouds(96)).unwrap();

    if let Some(path) = std::env::args().nth(1) {
        // A map to look at.
        let mut ppm = format!("P6 {small} {small} 255\n").into_bytes();
        for k in 0..small * small {
            let h = land[(k / small) * 2 * N + (k % small) * 2];
            let light = sun[k] * 0.7 + open[k] * 0.35;
            let [r, g, b] = match h {
                h if h < 0. => [20., 70. + h * 0.3, 130. + h * 0.5],
                h if h < 4. => [220., 205., 160.],
                h if h < 420. => [90., 130., 60.],
                h if h < 1050. => [130., 120., 105.],
                _ => [240., 245., 255.],
            };
            ppm.extend([r, g, b].map(|c: f32| (c * light).clamp(0., 255.) as u8));
        }
        fs::write(path, ppm).unwrap();
    }
}
