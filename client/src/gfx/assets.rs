//! Reads what `tools` packed.

use dogfight_rules::land::{Land, Layout, Map};
use dogfight_rules::planes::PLANES;
use dogfight_rules::smooth;
use glam::vec2;
use zune_jpeg::JpegDecoder;

/// A corner of a triangle: place and material, then normal.
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Corner {
    pub at: [i16; 4],
    pub normal: [i8; 4],
    /// A point it turns around, and the direction of the hinge. Miku has no hinges and keeps her place
    /// on the pictures here, see `tools/miku.py`. Planes tell the shader here where their parts are, see
    /// `fittings.rs`.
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
pub const CARRIER: usize = dogfight_rules::planes::PLANES.len();
pub const MISSILE: usize = CARRIER + 1;
pub const SHARD: usize = MISSILE + 1;
pub const BOX: usize = SHARD + 1;
pub const HOUSE: usize = BOX + 1;
pub const MAST: usize = HOUSE + 1;
pub const ROTOR: usize = MAST + 1;
pub const MIKU: usize = ROTOR + 1;
/// The same from afar.
pub const FAR_MIKU: usize = MIKU + 1;
/// For bullets and flares, with the arms out.
pub const MINI_MIKU: usize = FAR_MIKU + 1;
pub const GOOSE: usize = MINI_MIKU + 1;
/// Holds a missile. One high, from the middle of the missile up to the plane.
pub const PYLON: usize = GOOSE + 1;
/// An open parachute, whose lines meet at the origin, and who hangs there.
pub const CHUTE: usize = PYLON + 1;
pub const PILOT: usize = CHUTE + 1;
/// An arched shelter for planes with doors at both ends, along x.
pub const HANGAR: usize = PILOT + 1;
/// A leg with a wheel, in metres, from the ground up into the plane.
pub const LEG: usize = HANGAR + 1;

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

/// Add what one of the files has.
fn unpack(mut bytes: &[u8], corners: &mut Vec<Corner>, models: &mut Vec<Model>) {
    let many = u32::from_le_bytes(number(&mut bytes));
    for _ in 0..many {
        let scale = f32::from_le_bytes(number(&mut bytes));
        let count = u32::from_le_bytes(number(&mut bytes));
        let (head, tail) = bytes.split_at(count as usize * size_of::<Corner>());
        bytes = tail;
        let first = corners.len();
        corners.extend(
            head.as_chunks::<{ size_of::<Corner>() }>().0.iter().map(|c| bytemuck::pod_read_unaligned::<Corner>(c)),
        );
        if let Some(plane) = PLANES.get(models.len()) {
            super::fittings::fit(corners, first, scale, plane);
        }
        let count = (corners.len() - first) as u32;
        let top = corners[first..].iter().map(|c| c.at[1]).max().unwrap_or(0);
        let top = f32::from(top) / 32_767. * scale;
        models.push(Model { first: first as u32, count, scale, top });
    }
}

pub fn models() -> (Vec<Corner>, Vec<Model>) {
    use glam::vec3;
    let mut corners: Vec<Corner> = Vec::new();
    let mut models = Vec::new();
    unpack(include_bytes!("../../../assets/models.bin"), &mut corners, &mut models);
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
    // A yellow band: live.
    for i in 0..8 {
        m.quad(ring(i, 0.103, -0.75), ring(i + 1, 0.103, -0.75), ring(i + 1, 0.103, -0.85), ring(i, 0.103, -0.85), 10);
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
    // A pitched roof along the longest wall, in the same instance as the house.
    let first = corners.len();
    let mut m = Maker { corners: &mut corners, first, scale: 1. };
    for side in [-1., 1.] {
        let a = at(-side, 0.72, side);
        let b = at(side, 0.72, side);
        let c = at(side, 0.72, -side);
        let peak = at(side, 1., 0.);
        m.quad(at(-side, -0.3, side), at(side, -0.3, side), b, a, 11);
        m.quad(at(side, -0.3, side), at(side, -0.3, -side), c, b, 11);
        m.triangle([b, c, peak], 11);
        m.quad(a, b, peak, at(-side, 1., 0.), 13);
    }
    models.push(m.done());
    // A tapered mast and a separate rotor. One rotor instance turns all three blades.
    let first = corners.len();
    let mut m = Maker { corners: &mut corners, first, scale: 1. };
    let rim = |i: i32, y: f32, radius: f32| {
        let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        vec3(cos * radius, y, sin * radius)
    };
    for i in 0..8 {
        m.quad(rim(i, -0.07, 0.024), rim(i, 1., 0.013), rim(i + 1, 1., 0.013), rim(i + 1, -0.07, 0.024), 14);
    }
    models.push(m.done());
    let first = corners.len();
    let mut m = Maker { corners: &mut corners, first, scale: 1. };
    for i in 0..3 {
        let turn = glam::Quat::from_rotation_z(i as f32 * std::f32::consts::TAU / 3.);
        let at = |x, y| turn * vec3(x, y, 0.);
        let a = at(-0.035, 0.21);
        let b = at(0.036, 0.21);
        m.quad(at(-0.016, 0.), at(0.016, 0.), b, a, 14);
        m.quad(a, b, at(0.004, 1.), at(-0.012, 1.), 14);
    }
    models.push(m.done());
    unpack(include_bytes!("../../../assets/miku/models.bin"), &mut corners, &mut models);
    models.push(goose(&mut corners));
    models.push(pylon(&mut corners));
    models.push(chute(&mut corners));
    models.push(pilot(&mut corners));
    models.push(hangar(&mut corners));
    models.push(leg(&mut corners));
    (corners, models)
}

// Extrude a counterclockwise outline. The positive Z end faces the chase camera.
impl Maker<'_> {
    fn prism(&mut self, outline: &[(f32, f32)], from: f32, to: f32, mat: i16) {
        let v = |i: usize, z| glam::vec3(outline[i].0, outline[i].1, z);
        for i in 0..outline.len() {
            let j = (i + 1) % outline.len();
            self.quad(v(i, from), v(j, from), v(j, to), v(i, to), mat);
            if i > 0 && j != 0 {
                self.triangle([v(0, to), v(i, to), v(j, to)], mat);
                self.triangle([v(0, from), v(j, from), v(i, from)], mat);
            }
        }
    }

    fn badge(&mut self, centre: glam::Vec3, size: glam::Vec3, mat: i16) {
        let glam::Vec3 { x, y, z } = centre;
        let glam::Vec3 { x: w, y: h, z: d } = size;
        let b = w.min(h) * 0.46;
        self.prism(
            &[
                (x - w + b, y - h),
                (x + w - b, y - h),
                (x + w, y - h + b),
                (x + w, y + h - b),
                (x + w - b, y + h),
                (x - w + b, y + h),
                (x - w, y + h - b),
                (x - w, y - h + b),
            ],
            z - d,
            z + d,
            mat,
        );
    }
}

fn chute(corners: &mut Vec<Corner>) -> Model {
    use glam::{Vec3, vec3};
    let mut m = Maker { first: corners.len(), corners, scale: 7. };
    const GORES: i32 = 12;
    let at = |i: i32, ring: usize| {
        let (radius, high) = [(2.7, 4.6), (2.45, 5.5), (1.5, 6.25), (0.25, 6.55)][ring];
        let (sin, cos) = (i as f32 * std::f32::consts::TAU / GORES as f32).sin_cos();
        vec3(cos * radius, high, sin * radius)
    };
    for i in 0..GORES {
        // Every other gore is white.
        let cloth = if i % 2 == 0 { 14 } else { 7 };
        for ring in 0..3 {
            m.quad(at(i, ring), at(i, ring + 1), at(i + 1, ring + 1), at(i + 1, ring), cloth);
        }
        if i % 2 == 0 {
            let edge = at(i, 0);
            let aside = edge.cross(Vec3::Y).normalize() * 0.018;
            m.triangle([edge - aside, edge + aside, vec3(0., 0.5, 0.)], 16);
        }
    }
    m.done()
}

fn pilot(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    m.badge(vec3(0., 0.12, 0.), vec3(0.17, 0.27, 0.11), 14);
    m.badge(vec3(0., 0.52, 0.), vec3(0.12, 0.13, 0.13), 7);
    for side in [-1., 1.] {
        m.badge(vec3(side * 0.10, -0.42, 0.), vec3(0.075, 0.32, 0.08), 14);
        m.badge(vec3(side * 0.24, 0.32, 0.), vec3(0.055, 0.25, 0.06), 14);
    }
    m.done()
}

fn hangar(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    const BAYS: usize = 10;
    let arch = |k: usize, x: f32, k_in: f32| {
        let (sin, cos) = (k as f32 / BAYS as f32 * std::f32::consts::PI).sin_cos();
        // Straight walls at first, round above.
        vec3(x, (sin.powf(0.72) * k_in).max(-0.1), cos * 0.5 * k_in)
    };
    for k in 0..BAYS {
        let (a, b) = (arch(k, 0.5, 1.), arch(k + 1, 0.5, 1.));
        let (c, d) = (arch(k + 1, -0.5, 1.), arch(k, -0.5, 1.));
        m.quad(a, d, c, b, 21);
        for x in [-0.48, 0.48] {
            let (a, b, foot) = (arch(k, x, 0.985), arch(k + 1, x, 0.985), vec3(x, 0., 0.));
            if x > 0. { m.triangle([a, b, foot], 22) } else { m.triangle([b, a, foot], 22) }
        }
    }
    m.done()
}

fn leg(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 3. };
    let round = |i: i32, r: f32, x: f32, y: f32| {
        let (sin, cos) = (i as f32 * std::f32::consts::TAU / 8.).sin_cos();
        vec3(x, y + sin * r, cos * r)
    };
    for i in 0..8 {
        for (r, wide, mat) in [(0.36, 0.13, 16), (0.19, 0.14, 8)] {
            let (a, b) = (round(i, r, wide, 0.36), round(i + 1, r, wide, 0.36));
            let (c, d) = (round(i + 1, r, -wide, 0.36), round(i, r, -wide, 0.36));
            m.quad(a, d, c, b, mat);
            m.triangle([b, a, vec3(wide, 0.36, 0.)], mat);
            m.triangle([d, c, vec3(-wide, 0.36, 0.)], mat);
        }
    }
    m.badge(vec3(0.2, 1.35, 0.), vec3(0.055, 1.05, 0.055), 8);
    m.badge(vec3(0.2, 1.5, 0.4), vec3(0.02, 0.4, 0.26), 8);
    m.done()
}

fn pylon(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    // Seen from the side: longer where it meets the plane, and swept.
    let side = |x: f32| [vec3(x, 0.2, -0.45), vec3(x, 0.2, 0.7), vec3(x, 1., 0.95), vec3(x, 1., -0.75)];
    let (left, right) = (side(-0.055), side(0.055));
    m.quad(left[0], left[1], left[2], left[3], 12);
    m.quad(right[3], right[2], right[1], right[0], 12);
    for i in 0..4 {
        let j = (i + 1) % 4;
        m.quad(left[j], left[i], right[i], right[j], 12);
    }
    m.done()
}

fn goose(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    m.badge(vec3(0., 0., 0.07), vec3(0.077, 0.07, 0.29), 7);
    m.badge(vec3(0., 0.04, -0.33), vec3(0.034, 0.035, 0.18), 16);
    m.badge(vec3(0., 0.07, -0.53), vec3(0.052, 0.047, 0.076), 16);
    m.badge(vec3(0., 0.055, -0.63), vec3(0.038, 0.022, 0.043), 15);
    for side in [-1., 1.] {
        let start = m.corners.len();
        let p = |x: f32, y, z| vec3(x * side, y, z);
        let a = p(0., 0., -0.10);
        let b = p(0.44, 0.10, -0.19);
        let c = p(0.55, 0.08, 0.12);
        let d = p(0., 0., 0.24);
        let tip = p(1., -0.08, 0.24);
        m.quad(a, b, c, d, 7);
        m.quad(d, c, b, a, 7);
        m.triangle([b, tip, c], 16);
        m.triangle([c, tip, b], 16);
        for v in &mut m.corners[start..] {
            v.axis[2] = 127;
            v.moves[0] = (side * 44.) as i8;
        }
    }
    m.done()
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

/// Miku's clothes, boots, hair and face, in the order of their materials.
pub fn miku() -> [Picture; 4] {
    [
        include_bytes!("../../../assets/miku/0.jpg").as_slice(),
        include_bytes!("../../../assets/miku/1.jpg"),
        include_bytes!("../../../assets/miku/2.jpg"),
        include_bytes!("../../../assets/miku/3.jpg"),
    ]
    .map(Picture::jpeg)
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
fn woods(layout: &Layout, x: f32, z: f32, height: f32, up: f32) -> f32 {
    let at = vec2(x - layout.field.x, z - layout.field.z);
    let (sin, cos) = layout.field_turn.sin_cos();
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

/// The land-cover grid and sparse overlays built by tools/valley.py.
struct Survey {
    cover: &'static [u8],
    roads: &'static [u8],
    fields: &'static [u8],
}

impl Survey {
    fn of(map: Map) -> Option<Self> {
        match map {
            Map::Island => None,
            Map::Aavasaksa => Some(Self {
                cover: include_bytes!("../../../assets/aavasaksa/cover.bin"),
                roads: include_bytes!("../../../assets/aavasaksa/roads.bin"),
                fields: &[],
            }),
            Map::Toholampi => Some(Self {
                cover: include_bytes!("../../../assets/toholampi/cover.bin"),
                roads: include_bytes!("../../../assets/toholampi/roads.bin"),
                fields: include_bytes!("../../../assets/toholampi/fields.bin"),
            }),
        }
    }

    fn overlay(&self, rgba: &mut [u8]) {
        // Roads take precedence over fields. Leave water under the bridges.
        for (records, road) in [(self.fields, false), (self.roads, true)] {
            let mut cell = 0;
            for &record in records.as_chunks::<4>().0 {
                cell += (u32::from_le_bytes(record) & 0x00ff_ffff) as usize;
                if rgba[cell * 4 + 2] != 0 {
                    rgba[cell * 4 + 2] = if road { 128 + record[3] / 2 } else { record[3] };
                    rgba[cell * 4 + 3] = 0;
                }
            }
        }
    }
}

/// Normals, shore height or land use, and trees.
pub fn relief(land: &Land) -> Picture {
    let n = land.points;
    let layout = land.map.layout();
    let cell = layout.size / n as f32;
    let h = &land.heights;
    let survey = Survey::of(land.map);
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
            let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
            let normal = [byte(dx * up * 0.5 + 0.5), byte(dz * up * 0.5 + 0.5)];
            if let Some(survey) = &survey {
                // In the valley blue encodes water and crops below 128 and roads above it.
                let k = j * n + i;
                let cover = survey.cover;
                let kind = (cover[k / 4] >> (2 * (k % 4))) & 3;
                let blue = [128, 128, 0, 98][usize::from(kind)];
                let trees = if kind == 1 && here > 0. { 207 } else { 0 };
                rgba.extend([normal[0], normal[1], blue, trees]);
                continue;
            }
            let trees = if here > 7. && up > 0.8 {
                let (x, z) = (i as f32 * cell - layout.size / 2., j as f32 * cell - layout.size / 2.);
                // Nobody lives between the trees.
                let away = towns.iter().map(|t| vec2(t.x - x, t.z - z).length()).fold(f32::MAX, f32::min);
                woods(layout, x, z, here, up) * smooth(200., 290., away)
            } else {
                0.
            };
            rgba.extend([normal[0], normal[1], byte(here / 64. + 0.5), byte(trees)]);
        }
    }
    if let Some(survey) = survey {
        survey.overlay(&mut rgba);
    }
    Picture::new(n as u32, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_are_whole_and_as_long_as_the_rules_say() {
        let (corners, models) = models();
        assert_eq!(models.len(), LEG + 1);
        let end = models.last().unwrap();
        assert_eq!(corners.len() as u32, end.first + end.count);
        // The light ones are for the many.
        assert!(models[FAR_MIKU..=MINI_MIKU].iter().all(|m| m.count * 2 < models[MIKU].count));
        // Missiles have to fit side by side.
        let wide = |k: usize| {
            let mine = &corners[models[k].first as usize..][..models[k].count as usize];
            f32::from(mine.iter().map(|c| c.at[0]).max().unwrap()) / 32_767. * models[k].scale
        };
        assert!(wide(MIKU) < 0.42 && wide(FAR_MIKU) < 0.42 && wide(MINI_MIKU) > 0.7, "{}", wide(MIKU));
        for model in &models[MIKU..=MINI_MIKU] {
            let mine = &corners[model.first as usize..][..model.count as usize];
            assert!(mine.iter().all(|c| (17..21).contains(&c.at[3]) && c.moves == [0; 4]));
        }
        assert!(miku().iter().all(|p| p.side == 256));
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
                assert!(c.axis[..3].iter().map(|a| i32::from(*a).pow(2)).sum::<i32>().abs_diff(127 * 127) < 500);
            }
        }
    }
}
