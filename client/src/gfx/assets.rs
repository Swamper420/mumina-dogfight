//! Reads what `tools` packed.

use dogfight_rules::land::{Land, SIZE};
use dogfight_rules::{FIELD, FIELD_TURN, smooth};
use glam::vec2;
use zune_jpeg::JpegDecoder;

/// A corner of a triangle: place and material, then normal.
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Corner {
    pub at: [i16; 4],
    pub normal: [i8; 4],
    /// A point it turns around, and the direction of the hinge.
    pub hinge: [i16; 4],
    pub axis: [i8; 4],
    /// By how many degrees for each of `Thing::controls`.
    pub moves: [i8; 4],
}

/// Its corners among those of all models.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub first: u32,
    pub count: u32,
    /// Metres of a one in the packed places.
    pub scale: f32,
    /// Of its highest point.
    pub top: f32,
}

/// Models after the aircraft, which come first.
pub const CARRIER: usize = 8;
pub const MISSILE: usize = 9;
pub const SHARD: usize = 10;
pub const BOX: usize = 11;

fn number<const N: usize>(bytes: &mut &[u8]) -> [u8; N] {
    let (head, tail) = bytes.split_at(N);
    *bytes = tail;
    head.try_into().expect("as long as asked for")
}

struct Maker<'a> {
    corners: &'a mut Vec<Corner>,
    first: usize,
    scale: f32,
}

impl Maker<'_> {
    fn triangle(&mut self, at: [glam::Vec3; 3], material: i16) {
        let n = (at[1] - at[0]).cross(at[2] - at[0]).normalize_or_zero();
        for p in at {
            let q = (p / self.scale * 32_767.).to_array().map(|v| v as i16);
            let normal = (n * 127.).to_array().map(|v| v as i8);
            self.corners.push(Corner {
                at: [q[0], q[1], q[2], material],
                normal: [normal[0], normal[1], normal[2], 0],
                ..Corner::default()
            });
        }
    }

    fn quad(&mut self, a: glam::Vec3, b: glam::Vec3, c: glam::Vec3, d: glam::Vec3, material: i16) {
        self.triangle([a, b, c], material);
        self.triangle([a, c, d], material);
    }

    fn done(self) -> Model {
        Model { first: self.first as u32, count: (self.corners.len() - self.first) as u32, scale: self.scale, top: 1. }
    }
}

pub fn models() -> (Vec<Corner>, Vec<Model>) {
    use glam::vec3;
    let mut bytes: &[u8] = include_bytes!("../../../assets/models.bin");
    let many = u32::from_le_bytes(number(&mut bytes));
    let mut corners: Vec<Corner> = Vec::new();
    let mut models = Vec::new();
    for _ in 0..many {
        let scale = f32::from_le_bytes(number(&mut bytes));
        let count = u32::from_le_bytes(number(&mut bytes));
        let (head, tail) = bytes.split_at(count as usize * size_of::<Corner>());
        bytes = tail;
        let first = corners.len();
        corners.extend(
            head.as_chunks::<{ size_of::<Corner>() }>().0.iter().map(|c| bytemuck::pod_read_unaligned::<Corner>(c)),
        );
        let top = corners[first..].iter().map(|c| c.at[1]).max().unwrap_or(0);
        let top = f32::from(top) / 32_767. * scale;
        models.push(Model { first: first as u32, count, scale, top });
    }
    let first = corners.len();
    let mut m = Maker { corners: &mut corners, first, scale: 2. };
    // A missile: a tube, a point and two sets of fins.
    let ring = |i: i32, r: f32, z: f32| {
        let (sin, cos) = (i as f32 * std::f32::consts::TAU / 8.).sin_cos();
        vec3(cos * r, sin * r, z)
    };
    for i in 0..8 {
        m.quad(ring(i, 0.1, 1.6), ring(i + 1, 0.1, 1.6), ring(i + 1, 0.1, -1.3), ring(i, 0.1, -1.3), 7);
        m.triangle([ring(i, 0.1, -1.3), ring(i + 1, 0.1, -1.3), vec3(0., 0., -1.9)], 8);
        m.triangle([ring(i + 1, 0.1, 1.6), ring(i, 0.1, 1.6), vec3(0., 0., 1.6)], 2);
    }
    for i in 0..4 {
        for (z, long, wide) in [(1.6, 0.6, 0.42), (-0.6, 0.35, 0.26)] {
            let (a, b) = (ring(i * 2 + 1, 0.1, z), ring(i * 2 + 1, wide, z));
            m.quad(a, b, b - vec3(0., 0., long * 0.4), a - vec3(0., 0., long), 8);
        }
    }
    models.push(m.done());
    // A piece of a broken plane.
    let first = corners.len();
    let mut m = Maker { corners: &mut corners, first, scale: 1. };
    let p = [
        vec3(-0.9, 0., -0.5),
        vec3(0.7, 0.12, -0.8),
        vec3(0.95, -0.06, 0.4),
        vec3(-0.3, 0.2, 0.9),
        vec3(0.1, -0.22, 0.),
    ];
    for i in 0..4 {
        m.triangle([p[i], p[(i + 1) % 4], p[4]], 12);
        m.triangle([p[(i + 1) % 4], p[i], p[4] + vec3(0., 0.3, 0.)], 12);
    }
    models.push(m.done());
    // A block from the ground up.
    let first = corners.len();
    let mut m = Maker { corners: &mut corners, first, scale: 1. };
    let at = |x: f32, y: f32, z: f32| vec3(x * 0.5, y, z * 0.5);
    for (a, b) in [((-1., 1.), (1., 1.)), ((1., 1.), (1., -1.)), ((1., -1.), (-1., -1.)), ((-1., -1.), (-1., 1.))] {
        m.quad(at(a.0, -0.3, a.1), at(b.0, -0.3, b.1), at(b.0, 1., b.1), at(a.0, 1., a.1), 11);
    }
    m.quad(at(-1., 1., 1.), at(1., 1., 1.), at(1., 1., -1.), at(-1., 1., -1.), 12);
    models.push(m.done());
    (corners, models)
}

/// A picture for the graphics card with all its smaller sizes.
pub struct Picture {
    pub side: u32,
    pub levels: Vec<Vec<u8>>,
}

impl Picture {
    pub fn new(side: u32, rgba: Vec<u8>) -> Self {
        let mut levels = vec![rgba];
        let mut n = side as usize;
        while n > 1 {
            let from = levels.last().expect("there is a first one");
            let half = n / 2;
            let mut to = Vec::with_capacity(half * half * 4);
            for y in 0..half {
                let (above, below) = (&from[y * 2 * n * 4..][..n * 4], &from[(y * 2 + 1) * n * 4..][..n * 4]);
                for x in 0..half {
                    for c in 0..4 {
                        let i = x * 8 + c;
                        let sum = [above[i], above[i + 4], below[i], below[i + 4]].map(u16::from);
                        to.push(((sum.iter().sum::<u16>() + 2) / 4) as u8);
                    }
                }
            }
            levels.push(to);
            n = half;
        }
        Self { side, levels }
    }

    fn jpeg(bytes: &[u8]) -> Self {
        let mut decoder = JpegDecoder::new(bytes);
        let rgb = decoder.decode().expect("our own picture");
        let (side, _) = decoder.dimensions().expect("it is decoded");
        let rgba = rgb.as_chunks().0.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]);
        Self::new(side as u32, rgba.collect())
    }
}

/// Colours and bumps of the ground, in the order of the constants in `land.wgsl`.
pub fn ground() -> (Vec<Picture>, Vec<Picture>) {
    macro_rules! pictures {
        ($kind:literal) => {
            [
                include_bytes!(concat!("../../../assets/ground/aerial_beach_01-", $kind, ".jpg")).as_slice(),
                include_bytes!(concat!("../../../assets/ground/rocky_terrain_02-", $kind, ".jpg")),
                include_bytes!(concat!("../../../assets/ground/aerial_grass_rock-", $kind, ".jpg")),
                include_bytes!(concat!("../../../assets/ground/marble_cliff_03-", $kind, ".jpg")),
                include_bytes!(concat!("../../../assets/ground/snow_02-", $kind, ".jpg")),
            ]
        };
    }
    let read = |all: [&[u8]; 5]| all.map(Picture::jpeg).into_iter().collect();
    (read(pictures!("Diffuse")), read(pictures!("nor_gl")))
}

/// Smooth noise from 0 to 1.
pub fn noise(x: f32, y: f32) -> f32 {
    let hash = |i: i32, j: i32| {
        let mut h = (i.wrapping_mul(374_761_393) ^ j.wrapping_mul(668_265_263)).cast_unsigned();
        h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        ((h ^ (h >> 16)) & 0xffff) as f32 / 65_535.
    };
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (ease(x - i), ease(y - j));
    let (i, j) = (i as i32, j as i32);
    let top = hash(i, j) * (1. - u) + hash(i + 1, j) * u;
    let bottom = hash(i, j + 1) * (1. - u) + hash(i + 1, j + 1) * u;
    top * (1. - v) + bottom * v
}

/// How likely a tree grows here, from 0 to 1.
fn woods(x: f32, z: f32, height: f32, up: f32) -> f32 {
    let at = vec2(x - FIELD.x, z - FIELD.z);
    let (sin, cos) = FIELD_TURN.sin_cos();
    let q = vec2((at.x * cos - at.y * sin).abs() - 340., (at.x * sin + at.y * cos).abs() - 1560.);
    if q.max_element() < 0. {
        return 0.;
    }
    let low = smooth(7., 16., height) * (1. - smooth(560., 840., height));
    if low <= 0. {
        return 0.;
    }
    let patches = noise(x / 520., z / 520.) * 0.6 + noise(x / 170., z / 170.) * 0.3 + noise(x / 60., z / 60.) * 0.1;
    low * smooth(0.80, 0.90, up) * smooth(0.40, 0.58, patches)
}

/// Normals, the height around the shore and trees.
pub fn relief(land: &Land) -> Picture {
    let n = land.points;
    let cell = SIZE / n as f32;
    let h = &land.heights;
    let towns = crate::scenery::towns(land);
    let mut rgba = Vec::with_capacity(n * n * 4);
    for j in 0..n {
        let (above, below) = (j.saturating_sub(1) * n, (j + 1).min(n - 1) * n);
        for i in 0..n {
            let (left, right) = (i.saturating_sub(1), (i + 1).min(n - 1));
            let dx = (h[j * n + left] - h[j * n + right]) / (2. * cell);
            let dz = (h[above + i] - h[below + i]) / (2. * cell);
            let up = 1. / (dx * dx + dz * dz + 1.).sqrt();
            let here = h[j * n + i];
            let trees = if here > 7. && up > 0.8 {
                let (x, z) = (i as f32 * cell - SIZE / 2., j as f32 * cell - SIZE / 2.);
                // Nobody lives between the trees.
                let away = towns.iter().map(|t| vec2(t.x - x, t.z - z).length()).fold(f32::MAX, f32::min);
                woods(x, z, here, up) * smooth(200., 290., away)
            } else {
                0.
            };
            let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
            rgba.extend([byte(dx * up * 0.5 + 0.5), byte(dz * up * 0.5 + 0.5), byte(here / 64. + 0.5), byte(trees)]);
        }
    }
    Picture::new(n as u32, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dogfight_rules::planes::PLANES;

    #[test]
    fn models_are_whole_and_as_long_as_the_rules_say() {
        let (corners, models) = models();
        assert_eq!(models.len(), BOX + 1);
        let end = models.last().unwrap();
        assert_eq!(corners.len() as u32, end.first + end.count);
        for (plane, model) in PLANES.iter().zip(&models) {
            let mine = &corners[model.first as usize..][..model.count as usize];
            let nose = mine.iter().map(|c| c.at[2]).min().unwrap();
            let nose = f32::from(nose) / 32_767. * model.scale;
            assert!((nose - plane.nose).abs() < 0.1, "{} {nose}", plane.name);
            // Each of the controls moves something, and both sides move alike.
            for k in 0..4 {
                let moved = |side: i16| mine.iter().filter(|c| c.moves[k] != 0 && c.at[0] * side > 0).count();
                let (left, right) = (moved(-1), moved(1));
                assert!(left + right > 0, "{} {k}", plane.name);
                // A single rudder is right in the middle.
                assert!(k == 2 || left.abs_diff(right) * 4 <= left + right, "{} {k}: {left} {right}", plane.name);
            }
            // Hinges lie inside the plane.
            for c in mine.iter().filter(|c| c.moves != [0; 4]) {
                let far = (0..3).map(|i| f32::from(c.at[i]) - f32::from(c.hinge[i])).map(|d| d * d).sum::<f32>().sqrt();
                assert!(far / 32_767. * model.scale < 8.5, "{}", plane.name);
                assert!(c.axis.iter().map(|a| i32::from(*a).pow(2)).sum::<i32>().abs_diff(127 * 127) < 500);
            }
        }
    }
}
