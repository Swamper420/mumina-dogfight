//! Drops of rain that carry the land downhill, after Hans Theobald Beyer's "Implementation of a
//! method for hydraulic erosion".

fn random(state: &mut u64) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 40) as f32 / (1_u64 << 24) as f32
}

/// Height and slope between four points.
fn look(map: &[f32], n: usize, x: f32, z: f32) -> (f32, f32, f32) {
    let (i, j) = (x as usize, z as usize);
    let (u, v) = (x - i as f32, z - j as f32);
    let k = j * n + i;
    let (a, b, c, d) = (map[k], map[k + 1], map[k + n], map[k + n + 1]);
    (
        (a * (1. - u) + b * u) * (1. - v) + (c * (1. - u) + d * u) * v,
        (b - a) * (1. - v) + (d - c) * v,
        (c - a) * (1. - u) + (d - b) * u,
    )
}

pub fn rain(map: &mut [f32], n: usize, cell: f32, drops: usize, steps: usize, seed: u64) {
    // Heights in cells, so that slopes are slopes.
    map.iter_mut().for_each(|h| *h /= cell);
    let brush: Vec<(isize, isize, f32)> = {
        let near = (-3..=3).flat_map(|z: isize| (-3..=3).map(move |x: isize| (x, z)));
        let all: Vec<_> =
            near.map(|(x, z)| (x, z, (3. - (x as f32).hypot(z as f32)).max(0.))).filter(|b| b.2 > 0.).collect();
        let sum: f32 = all.iter().map(|b| b.2).sum();
        all.into_iter().map(|(x, z, w)| (x, z, w / sum)).collect()
    };
    let mut state = seed * 0x9E37_79B9_7F4A_7C15 + 1;
    let edge = 5.;
    let far = n as f32 - 1. - edge;
    for _ in 0..drops {
        let mut x = edge + random(&mut state) * (far - edge);
        let mut z = edge + random(&mut state) * (far - edge);
        if map[z as usize * n + x as usize] < 0. {
            continue;
        }
        let (mut dx, mut dz, mut speed, mut water, mut carried) = (0_f32, 0_f32, 1_f32, 1_f32, 0_f32);
        for _ in 0..steps {
            let (h, gx, gz) = look(map, n, x, z);
            dx = dx * 0.08 - gx * 0.92;
            dz = dz * 0.08 - gz * 0.92;
            let length = dx.hypot(dz);
            if length < 1e-6 {
                break;
            }
            dx /= length;
            dz /= length;
            let (i, j) = (x as usize, z as usize);
            let (u, v) = (x - i as f32, z - j as f32);
            x += dx;
            z += dz;
            if x < edge || z < edge || x > far || z > far {
                break;
            }
            let (new, _, _) = look(map, n, x, z);
            let climb = new - h;
            let can = (-climb).max(0.008) * speed * water * 5.;
            let k = j * n + i;
            if carried > can || climb > 0. || h < -0.4 {
                let drop = if climb > 0. { climb.min(carried) } else { (carried - can).max(0.) * 0.3 };
                carried -= drop;
                map[k] += drop * (1. - u) * (1. - v);
                map[k + 1] += drop * u * (1. - v);
                map[k + n] += drop * (1. - u) * v;
                map[k + n + 1] += drop * u * v;
                if h < -0.4 {
                    break;
                }
            } else {
                let dig = ((can - carried) * 0.3).min(-climb);
                for (bx, bz, w) in &brush {
                    map[(k as isize + bz * n as isize + bx) as usize] -= dig * w;
                }
                carried += dig;
            }
            speed = (speed * speed - climb * 4.).max(0.).sqrt();
            water *= 0.985;
        }
    }
    map.iter_mut().for_each(|h| *h *= cell);
}

/// Whatever is steeper than this slides down, over and over.
pub fn slide(map: &mut [f32], n: usize, cell: f32, steepest: f32, times: usize) {
    for time in 0..times {
        let before = map.to_vec();
        for j in 1..n - 1 {
            for i in 1..n - 1 {
                let k = j * n + i;
                let near = [
                    (k - 1, 1.),
                    (k + 1, 1.),
                    (k - n, 1.),
                    (k + n, 1.),
                    (k - n - 1, 1.414),
                    (k - n + 1, 1.414),
                    (k + n - 1, 1.414),
                    (k + n + 1, 1.414),
                ];
                let (mut low, mut drop) = (k, 0.);
                for (other, far) in near {
                    let more = before[k] - before[other] - steepest * cell * far;
                    if more > drop {
                        (low, drop) = (other, more);
                    }
                }
                // Not all at once, or it swings back and forth.
                let part = if time + 5 > times { 0.2 } else { 0.3 };
                map[k] -= drop * part;
                map[low] += drop * part;
            }
        }
    }
}
