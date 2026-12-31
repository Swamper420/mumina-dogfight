//! Noise from -1 to 1.

fn hash(x: i32, y: i32, z: i32, seed: i32) -> u32 {
    let mut h = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263))
        .wrapping_add(z.wrapping_mul(1_440_662_683))
        .wrapping_add(seed.wrapping_mul(1_274_126_177))
        .cast_unsigned();
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h = (h ^ (h >> 16)).wrapping_mul(2_246_822_519);
    h ^ (h >> 15)
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6. - 15.) + 10.)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Gradient noise.
pub fn noise2(x: f32, y: f32, seed: i32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (x - i, y - j);
    let corner = |di: i32, dj: i32| {
        let h = hash(i as i32 + di, j as i32 + dj, 0, seed);
        let (sin, cos) = (h as f32 / u32::MAX as f32 * std::f32::consts::TAU).sin_cos();
        cos * (u - di as f32) + sin * (v - dj as f32)
    };
    let top = mix(corner(0, 0), corner(1, 0), fade(u));
    let bottom = mix(corner(0, 1), corner(1, 1), fade(u));
    mix(top, bottom, fade(v)) * 1.45
}

pub fn fbm(x: f32, y: f32, octaves: i32, seed: i32) -> f32 {
    let mut sum = 0.;
    let (mut size, mut f) = (0.5, 1.);
    for k in 0..octaves {
        sum += noise2(x * f, y * f, seed + k * 31) * size;
        size *= 0.5;
        f *= 2.03;
    }
    sum
}

/// Sharp crests, from 0 to 1.
pub fn ridged(x: f32, y: f32, octaves: i32, seed: i32) -> f32 {
    let mut sum = 0.;
    let (mut size, mut f, mut weight) = (0.55, 1., 1.);
    for k in 0..octaves {
        let crest = 1. - noise2(x * f, y * f, seed + k * 17).abs();
        let crest = crest * crest * weight;
        weight = (crest * 1.6).clamp(0., 1.);
        sum += crest * size;
        size *= 0.47;
        f *= 2.07;
    }
    sum.min(1.)
}

/// Distance to the closest of the points strewn over a space that repeats after `period`.
pub fn worley3(p: [f32; 3], period: i32, seed: i32) -> f32 {
    let cell = p.map(|v| v.floor() as i32);
    let mut best = 9_f32;
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let c = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                let w = c.map(|v| v.rem_euclid(period));
                let h = hash(w[0], w[1], w[2], seed);
                let at = [h & 1023, (h >> 10) & 1023, (h >> 20) & 1023].map(|v| v as f32 / 1023.);
                let d: f32 = (0..3).map(|k| (c[k] as f32 + at[k] - p[k]).powi(2)).sum();
                best = best.min(d);
            }
        }
    }
    best.sqrt().min(1.)
}

/// Soft noise over the unit cube that repeats.
pub fn tiled(p: [f32; 3], start: i32, octaves: i32, seed: i32) -> f32 {
    let mut sum = 0.;
    let (mut size, mut f) = (0.55, start);
    for k in 0..octaves {
        let q = p.map(|v| v * f as f32);
        let cell = q.map(|v| v.floor() as i32);
        let t = [0, 1, 2].map(|a| fade(q[a] - cell[a] as f32));
        let at = |dx: i32, dy: i32, dz: i32| {
            let w = [cell[0] + dx, cell[1] + dy, cell[2] + dz].map(|v| v.rem_euclid(f));
            hash(w[0], w[1], w[2], seed + k) as f32 / u32::MAX as f32 * 2. - 1.
        };
        let plane = |dz| {
            let a = mix(at(0, 0, dz), at(1, 0, dz), t[0]);
            mix(a, mix(at(0, 1, dz), at(1, 1, dz), t[0]), t[1])
        };
        sum += mix(plane(0), plane(1), t[2]) * size;
        size *= 0.5;
        f *= 2;
    }
    sum
}
