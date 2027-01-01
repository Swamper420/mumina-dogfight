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
/// First-person fighter cockpit interior (glareshield, HUD mount, canopy bow, nose tip).
pub const COCKPIT: usize = LEG + 1;
/// Early-warning phased-array radar panel for the Strike radar site.
pub const RADAR_PANEL: usize = COCKPIT + 1;
/// First model index reserved for individual breakable aircraft structural parts.
pub const PART_BASE: usize = RADAR_PANEL + 1;

/// Number of anatomical structural parts each aircraft can break down into.
pub const PARTS: usize = 10;
pub const PART_CORE: usize = 0;
pub const PART_NOSE: usize = 1;
pub const PART_LEFT_WING: usize = 2;
pub const PART_RIGHT_WING: usize = 3;
pub const PART_LEFT_TIP: usize = 4;
pub const PART_RIGHT_TIP: usize = 5;
pub const PART_LEFT_FIN: usize = 6;
pub const PART_RIGHT_FIN: usize = 7;
pub const PART_LEFT_STAB: usize = 8;
pub const PART_RIGHT_STAB: usize = 9;

/// Peripheral aero-structures that can dynamically shear off in flight when struck.
pub const BREAKABLE: [usize; 6] =
    [PART_LEFT_TIP, PART_RIGHT_TIP, PART_LEFT_FIN, PART_RIGHT_FIN, PART_LEFT_STAB, PART_RIGHT_STAB];

/// Model index for a single structural part of a given aircraft.
#[must_use]
pub const fn part_model(plane: usize, part: usize) -> usize {
    PART_BASE + plane * PARTS + part
}

/// One structural sub-mesh inside an aircraft's contiguous vertex slice.
#[derive(Clone, Copy, Debug, Default)]
pub struct Part {
    pub first: u32,
    pub count: u32,
    /// Local center of mass (metres) so detached pieces tumble around their own center.
    pub pivot: glam::Vec3,
    /// Local point on the tear seam (metres) where smoke/fire vents from a torn stump.
    pub seam: glam::Vec3,
}

struct BreakPlanes {
    nose_z: f32,
    wing_root_x: f32,
    wing_outer_x: f32,
    fin_y: f32,
    fin_z: f32,
    stab_z: f32,
    twin_fins: bool,
    canards: bool,
}

/// Shared anatomical break planes (must match `tools/blender_jets.py::BREAK_PLANES`).
const BREAK_PLANES: [BreakPlanes; PLANES.len()] = [
    BreakPlanes {
        nose_z: -2.00,
        wing_root_x: 1.30,
        wing_outer_x: 3.35,
        fin_y: 0.72,
        fin_z: 2.20,
        stab_z: 4.10,
        twin_fins: false,
        canards: false,
    }, // 0: F-16C
    BreakPlanes {
        nose_z: -2.10,
        wing_root_x: 2.25,
        wing_outer_x: 5.60,
        fin_y: 0.85,
        fin_z: 4.50,
        stab_z: 5.05,
        twin_fins: true,
        canards: false,
    }, // 1: F-14
    BreakPlanes {
        nose_z: -1.60,
        wing_root_x: 1.35,
        wing_outer_x: 3.95,
        fin_y: 0.90,
        fin_z: 2.00,
        stab_z: -3.30,
        twin_fins: false,
        canards: true,
    }, // 2: Eurofighter
    BreakPlanes {
        nose_z: -1.00,
        wing_root_x: 1.45,
        wing_outer_x: 4.15,
        fin_y: 0.82,
        fin_z: 2.00,
        stab_z: -0.35,
        twin_fins: false,
        canards: true,
    }, // 3: Rafale
    BreakPlanes {
        nose_z: -2.20,
        wing_root_x: 1.65,
        wing_outer_x: 3.85,
        fin_y: 0.75,
        fin_z: 3.20,
        stab_z: 4.30,
        twin_fins: true,
        canards: false,
    }, // 4: F-35A
    BreakPlanes {
        nose_z: -2.30,
        wing_root_x: 1.65,
        wing_outer_x: 4.05,
        fin_y: 0.70,
        fin_z: 3.20,
        stab_z: 4.45,
        twin_fins: true,
        canards: false,
    }, // 5: MiG-29
    BreakPlanes {
        nose_z: -1.70,
        wing_root_x: 1.15,
        wing_outer_x: 2.95,
        fin_y: 0.65,
        fin_z: 1.80,
        stab_z: -0.55,
        twin_fins: false,
        canards: true,
    }, // 6: JAS 39 Gripen
    BreakPlanes {
        nose_z: -4.20,
        wing_root_x: 1.90,
        wing_outer_x: 4.35,
        fin_y: 0.70,
        fin_z: 6.20,
        stab_z: -0.70,
        twin_fins: true,
        canards: true,
    }, // 7: J-20
    BreakPlanes {
        nose_z: -2.70,
        wing_root_x: 2.15,
        wing_outer_x: 4.45,
        fin_y: 0.70,
        fin_z: 2.20,
        stab_z: 4.35,
        twin_fins: true,
        canards: false,
    }, // 8: F-22
    BreakPlanes {
        nose_z: -3.20,
        wing_root_x: 2.05,
        wing_outer_x: 4.70,
        fin_y: 0.85,
        fin_z: 3.30,
        stab_z: 5.70,
        twin_fins: true,
        canards: false,
    }, // 9: MiG-31
    BreakPlanes {
        nose_z: -3.30,
        wing_root_x: 2.15,
        wing_outer_x: 5.95,
        fin_y: 0.68,
        fin_z: 2.60,
        stab_z: 4.65,
        twin_fins: true,
        canards: false,
    }, // 10: Su-35S
    BreakPlanes {
        nose_z: -2.90,
        wing_root_x: 2.55,
        wing_outer_x: 5.00,
        fin_y: 0.65,
        fin_z: 3.60,
        stab_z: 4.10,
        twin_fins: true,
        canards: false,
    }, // 11: Su-57
];

fn classify_part(plane_idx: usize, centroid: glam::Vec3) -> usize {
    let BreakPlanes { nose_z, wing_root_x, wing_outer_x, fin_y, fin_z, stab_z, twin_fins, canards } =
        BREAK_PLANES[plane_idx];
    let (x, y, z) = (centroid.x, centroid.y, centroid.z);
    let ax = x.abs();
    // 1. Vertical tail fin(s) above the rear deck.
    if y > fin_y && z > fin_z {
        if twin_fins {
            return if x < 0. { PART_LEFT_FIN } else { PART_RIGHT_FIN };
        }
        if ax < 0.90 {
            return if y > fin_y + 0.75 { PART_LEFT_FIN } else { PART_RIGHT_FIN };
        }
    }
    // 2. Canards or horizontal tailplanes.
    if canards {
        if z < stab_z && ax > 0.35 {
            return if x < 0. { PART_LEFT_STAB } else { PART_RIGHT_STAB };
        }
    } else if z > stab_z && ax > 0.80 && y < fin_y + 0.15 {
        return if x < 0. { PART_LEFT_STAB } else { PART_RIGHT_STAB };
    }
    // 3. Outer breakable wingtips (strictly outboard of missile racks).
    if ax > wing_outer_x {
        return if x < 0. { PART_LEFT_TIP } else { PART_RIGHT_TIP };
    }
    // 4. Inner main wings.
    if ax > wing_root_x && z > nose_z - 0.10 {
        return if x < 0. { PART_LEFT_WING } else { PART_RIGHT_WING };
    }
    // 5. Forward nose & cockpit section.
    if z < nose_z {
        return PART_NOSE;
    }
    PART_CORE
}

/// Partition an aircraft's triangles into contiguous per-part slices so intact jets draw in 1 call
/// while damaged or destroyed jets render or detach individual 3D parts with zero vertex duplication.
fn partition_plane(corners: &mut [Corner], first: usize, scale: f32, plane_idx: usize) -> [Part; PARTS] {
    let mut buckets: [Vec<[Corner; 3]>; PARTS] = std::array::from_fn(|_| Vec::new());
    let to_m = |c: &Corner| glam::vec3(f32::from(c.at[0]), f32::from(c.at[1]), f32::from(c.at[2])) / 32_767. * scale;
    for tri in corners[first..].as_chunks::<3>().0 {
        let centroid = (to_m(&tri[0]) + to_m(&tri[1]) + to_m(&tri[2])) / 3.;
        let part = classify_part(plane_idx, centroid);
        buckets[part].push(*tri);
    }
    let mut out = [Part::default(); PARTS];
    let mut cursor = first;
    for (part_idx, tris) in buckets.iter().enumerate() {
        let start = cursor;
        let mut sum = glam::Vec3::ZERO;
        let mut seam = glam::Vec3::ZERO;
        let mut best_root = f32::MAX;
        for tri in tris {
            for &c in tri {
                let p = to_m(&c);
                sum += p;
                let dist = match part_idx {
                    PART_LEFT_TIP | PART_RIGHT_TIP | PART_LEFT_WING | PART_RIGHT_WING => p.x.abs(),
                    PART_LEFT_FIN | PART_RIGHT_FIN => p.y,
                    PART_NOSE => -p.z,
                    _ => p.length(),
                };
                if dist < best_root {
                    best_root = dist;
                    seam = p;
                }
                corners[cursor] = c;
                cursor += 1;
            }
        }
        let count = (cursor - start) as u32;
        let pivot = if count > 0 { sum / count as f32 } else { glam::Vec3::ZERO };
        out[part_idx] = Part { first: start as u32, count, pivot, seam };
    }
    out
}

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
fn unpack(mut bytes: &[u8], corners: &mut Vec<Corner>, models: &mut Vec<Model>, parts: &mut Vec<[Part; PARTS]>) {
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
        let plane_idx = models.len();
        if let Some(plane) = PLANES.get(plane_idx) {
            super::fittings::fit(corners, first, scale, plane);
            parts.push(partition_plane(corners, first, scale, plane_idx));
        }
        let count = (corners.len() - first) as u32;
        let top = corners[first..].iter().map(|c| c.at[1]).max().unwrap_or(0);
        let top = f32::from(top) / 32_767. * scale;
        models.push(Model { first: first as u32, count, scale, top });
    }
}

#[cfg(test)]
pub fn models() -> (Vec<Corner>, Vec<Model>) {
    let (corners, models, _) = models_with_parts();
    (corners, models)
}

/// Unpack a single model at `index` from a packed `.bin` asset bundle.
fn unpack_one(mut bytes: &[u8], target: usize, corners: &mut Vec<Corner>) -> Model {
    let many = u32::from_le_bytes(number(&mut bytes));
    assert!(target < many as usize, "scenery index out of bounds");
    for i in 0..many as usize {
        let scale = f32::from_le_bytes(number(&mut bytes));
        let count = u32::from_le_bytes(number(&mut bytes));
        let (head, tail) = bytes.split_at(count as usize * size_of::<Corner>());
        bytes = tail;
        if i == target {
            let first = corners.len();
            corners.extend(
                head.as_chunks::<{ size_of::<Corner>() }>().0.iter().map(|c| bytemuck::pod_read_unaligned::<Corner>(c)),
            );
            let top = corners[first..].iter().map(|c| c.at[1]).max().unwrap_or(0);
            let top = f32::from(top) / 32_767. * scale;
            return Model { first: first as u32, count, scale, top };
        }
    }
    unreachable!()
}

pub fn models_with_parts() -> (Vec<Corner>, Vec<Model>, Vec<[Part; PARTS]>) {
    let mut corners: Vec<Corner> = Vec::new();
    let mut models = Vec::new();
    let mut parts = Vec::new();
    unpack(include_bytes!("../../../assets/models.bin"), &mut corners, &mut models, &mut parts);
    // Blender-crafted map & prop models: MISSILE, SHARD, BOX, HOUSE, MAST, ROTOR.
    let scenery = include_bytes!("../../../assets/scenery.bin");
    for idx in 0..6 {
        models.push(unpack_one(scenery, idx, &mut corners));
    }
    unpack(include_bytes!("../../../assets/miku/models.bin"), &mut corners, &mut models, &mut parts);
    models.push(goose(&mut corners));
    models.push(pylon(&mut corners));
    models.push(chute(&mut corners));
    models.push(pilot(&mut corners));
    models.push(unpack_one(scenery, 6, &mut corners)); // HANGAR
    models.push(leg(&mut corners));
    models.push(cockpit(&mut corners));
    models.push(unpack_one(scenery, 7, &mut corners)); // RADAR_PANEL
    (corners, models, parts)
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

/// First-person fighter cockpit interior centered on the pilot's nominal eye `(0, 0, 0)`.
/// Every vertex stays beyond `z = -0.90` so it never clips `NEAR = 0.6` under head shake.
fn cockpit(corners: &mut Vec<Corner>) -> Model {
    use glam::{Vec3, vec3};
    let first = corners.len();
    let mut m = Maker { corners, first, scale: 6. };

    // Helper for a box/bar between two cross-sections.
    let beam = |m: &mut Maker<'_>, a0: Vec3, a1: Vec3, b0: Vec3, b1: Vec3, thick: Vec3, mat: i16| {
        m.quad(a0, a1, b1, b0, mat);
        m.quad(a0 + thick, b0 + thick, b1 + thick, a1 + thick, mat);
        m.quad(a0, b0, b0 + thick, a0 + thick, mat);
        m.quad(a1, a1 + thick, b1 + thick, b1, mat);
    };

    // ---- Smoothly sculpted dark matte carbon glareshield / coaming (material 24) ----
    const SEG: usize = 12;
    let mut coam = Vec::with_capacity(SEG + 1);
    for i in 0..=SEG {
        let t = i as f32 / SEG as f32 * 2. - 1.; // -1..1
        let arch = (1. - t * t).max(0.).powf(0.7);
        let x = t * 0.96;
        let yl = -0.52 + 0.145 * arch;
        let zl = -1.04 - 0.18 * arch;
        let yf = -0.55 + 0.135 * arch;
        let zf = -1.96 - 0.16 * arch;
        coam.push((x, yl, zl, yf, zf));
    }
    for pair in coam.windows(2) {
        let (x0, yl0, zl0, yf0, zf0) = pair[0];
        let (x1, yl1, zl1, yf1, zf1) = pair[1];
        // Upper anti-glare deck.
        m.quad(vec3(x0, yl0, zl0), vec3(x1, yl1, zl1), vec3(x1, yf1, zf1), vec3(x0, yf0, zf0), 24);
        // Sculpted overhanging lip facing the pilot.
        m.quad(vec3(x0, yl0 - 0.026, zl0), vec3(x1, yl1 - 0.026, zl1), vec3(x1, yl1, zl1), vec3(x0, yl0, zl0), 24);
        // Recessed dark instrument bulkhead closing the view below.
        m.quad(
            vec3(x0, -0.84, zl0 - 0.045),
            vec3(x1, -0.84, zl1 - 0.045),
            vec3(x1, yl1 - 0.026, zl1 - 0.03),
            vec3(x0, yl0 - 0.026, zl0 - 0.03),
            24,
        );
    }

    // ---- Recessed MFDs, Master Caution strips & HUD projector lens (material 23) ----
    for side in [-1., 1.] {
        let (x0, x1) = if side < 0. { (-0.42, -0.15) } else { (0.15, 0.42) };
        let z = -1.19;
        // Raised matte bezel frame around each MFD.
        m.quad(
            vec3(x0 - 0.022, -0.665, z - 0.008),
            vec3(x1 + 0.022, -0.665, z - 0.008),
            vec3(x1 + 0.022, -0.455, z - 0.008),
            vec3(x0 - 0.022, -0.455, z - 0.008),
            24,
        );
        // Crisp recessed MFD glass display.
        m.quad(vec3(x0, -0.645, z), vec3(x1, -0.645, z), vec3(x1, -0.475, z), vec3(x0, -0.475, z), 23);
        // Master caution annunciator bar tucked neatly under the glareshield lip.
        let (cx0, cx1) = if side < 0. { (-0.21, -0.11) } else { (0.11, 0.21) };
        m.quad(
            vec3(cx0, -0.435, -1.21),
            vec3(cx1, -0.435, -1.21),
            vec3(cx1, -0.415, -1.21),
            vec3(cx0, -0.415, -1.21),
            23,
        );
    }
    // Center UFC (Up-Front Controller) keypad & HUD projector optics.
    m.quad(
        vec3(-0.085, -0.60, -1.21),
        vec3(0.085, -0.60, -1.21),
        vec3(0.085, -0.435, -1.21),
        vec3(-0.085, -0.435, -1.21),
        23,
    );
    m.quad(
        vec3(-0.09, -0.377, -1.32),
        vec3(0.09, -0.377, -1.32),
        vec3(0.08, -0.390, -1.52),
        vec3(-0.08, -0.390, -1.52),
        23,
    );

    // ---- Low-Profile Matte HUD Combiner Mount ----
    for side in [-1., 1.] {
        let x = side * 0.205;
        let dx = vec3(side * 0.013, 0., 0.);
        let dz = vec3(0., 0., -0.018);
        let base = vec3(x, -0.39, -1.29);
        let top = vec3(x * 0.94, -0.225, -1.39);
        beam(&mut m, base, base + dx, top, top + dx, dz, 24);
    }
    // Slender combiner pedestal base bar.
    beam(
        &mut m,
        vec3(-0.205, -0.375, -1.30),
        vec3(0.205, -0.375, -1.30),
        vec3(-0.205, -0.358, -1.32),
        vec3(0.205, -0.358, -1.32),
        vec3(0., 0., -0.014),
        24,
    );

    // ---- Sleek Curved Bubble-Canopy Bow (18 smooth segments, matte dark carbon) ----
    const ARCH: usize = 18;
    let mut bow = Vec::with_capacity(ARCH + 1);
    for i in 0..=ARCH {
        let a = std::f32::consts::PI * (1. - i as f32 / ARCH as f32); // PI (left) -> 0 (right)
        let x = a.cos() * 1.18;
        let y = -0.44 + a.sin().powf(0.82) * 1.17;
        let z = -0.96 - a.sin() * 0.36;
        bow.push(vec3(x, y, z));
    }
    for pair in bow.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let out_a = a.with_z(0.).normalize_or(Vec3::Y) * 0.032;
        let out_b = b.with_z(0.).normalize_or(Vec3::Y) * 0.032;
        beam(&mut m, a, a + out_a, b, b + out_b, vec3(0., 0., -0.042), 24);
    }
    // Left and right canopy side sills running smoothly forward.
    for side in [-1., 1.] {
        let a0 = vec3(side * 0.96, -0.52, -1.04);
        let a1 = vec3(side * 1.18, -0.44, -0.96);
        let b0 = vec3(side * 0.84, -0.55, -1.96);
        let b1 = vec3(side * 1.04, -0.56, -1.96);
        if side > 0. {
            m.quad(a0, a1, b1, b0, 24);
            m.quad(a0, b0, b0 - vec3(0., 0.34, 0.), a0 - vec3(0., 0.34, 0.), 24);
        } else {
            m.quad(a1, a0, b0, b1, 24);
            m.quad(b0, a0, a0 - vec3(0., 0.34, 0.), b0 - vec3(0., 0.34, 0.), 24);
        }
    }

    // ---- Smoothly Rounded Forward Fighter Nose Cone (material 0: player's actual camo/livery) ----
    let nose_rings: [(f32, f32, f32, f32); 5] = [
        // (z, half_width, top_y, drop)
        (-2.00, 0.78, -0.42, 0.16),
        (-2.85, 0.56, -0.48, 0.13),
        (-3.75, 0.34, -0.55, 0.10),
        (-4.60, 0.14, -0.62, 0.06),
        (-5.25, 0.02, -0.67, 0.02),
    ];
    let pt = |ring: (f32, f32, f32, f32), k: usize| {
        let a = std::f32::consts::PI * (1. - k as f32 / 6.); // left to right over top arc
        vec3(a.cos() * ring.1, ring.2 - (1. - a.sin()) * ring.3, ring.0)
    };
    for pair in nose_rings.windows(2) {
        for k in 0..6 {
            m.quad(pt(pair[0], k), pt(pair[0], k + 1), pt(pair[1], k + 1), pt(pair[1], k), 0);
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
        let row = j * n;
        for i in 0..n {
            let (left, right) = (i.saturating_sub(1), (i + 1).min(n - 1));
            // 3x3 Sobel gradient kernel produces smoother, higher-definition normals on valley slopes.
            let tl = h[above + left];
            let tc = h[above + i];
            let tr = h[above + right];
            let ml = h[row + left];
            let mr = h[row + right];
            let bl = h[below + left];
            let bc = h[below + i];
            let br = h[below + right];
            let dx = ((tl + 2. * ml + bl) - (tr + 2. * mr + br)) / (8. * cell);
            let dz = ((tl + 2. * tc + tr) - (bl + 2. * bc + br)) / (8. * cell);
            let up = 1. / (dx * dx + dz * dz + 1.).sqrt();
            let here = h[row + i];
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
        assert_eq!(models.len(), RADAR_PANEL + 1);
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
        // Cockpit geometry stays safely ahead of NEAR (0.6 m) even under maximum head-shake offset.
        let pit = models[COCKPIT];
        let mine = &corners[pit.first as usize..][..pit.count as usize];
        assert!(mine.len() > 100);
        for c in mine {
            let z = f32::from(c.at[2]) / 32_767. * pit.scale;
            assert!(z <= -0.88, "cockpit vertex too close to camera: z={z}");
        }
    }

    #[test]
    fn every_plane_partitions_into_structural_breakable_parts() {
        let (_, models, parts) = models_with_parts();
        assert_eq!(parts.len(), PLANES.len());
        for (i, (plane, plane_parts)) in PLANES.iter().zip(&parts).enumerate() {
            let total: u32 = plane_parts.iter().map(|p| p.count).sum();
            assert_eq!(total, models[i].count, "{} part sum mismatch", plane.name);
            assert!(plane_parts[PART_CORE].count > 0, "{} core", plane.name);
            assert!(plane_parts[PART_NOSE].count > 0, "{} nose", plane.name);
            assert!(
                plane_parts[PART_LEFT_WING].count > 0 && plane_parts[PART_RIGHT_WING].count > 0,
                "{} wings",
                plane.name
            );
            let breakable = BREAKABLE.iter().filter(|&&p| plane_parts[p].count > 0).count();
            assert!(breakable >= 5, "{} only had {breakable} breakable parts", plane.name);
        }
    }
}
