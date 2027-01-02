//! Reads what `tools` packed.

use dogfight_rules::land::{Land, Layout, Map};
use dogfight_rules::planes::PLANES;
use dogfight_rules::smooth;
use glam::vec2;
use zune_jpeg::JpegDecoder;

mod close;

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
/// Building styles in the order written by tools/streets.py.
const DORMER: usize = RADAR_PANEL + 1;
pub const BUILDINGS: [usize; 7] = [HOUSE, DORMER, DORMER + 1, DORMER + 2, DORMER + 3, DORMER + 4, DORMER + 5];
pub const SPAN: usize = DORMER + 6;
pub const PIER: usize = SPAN + 1;
pub const TOWER: usize = PIER + 1;
pub const TANKER: usize = TOWER + 1;
pub const CONTAINER: usize = TANKER + 1;
pub const CHURCH: usize = CONTAINER + 1;
pub const LOOKOUT: usize = CHURCH + 1;
pub const ROWAN: usize = LOOKOUT + 1;
pub const HEDGE: usize = ROWAN + 1;
/// Procedural high-detail architectural ruin & fractured rubble meshes for destroyed buildings.
pub const RUIN_HOUSE: usize = HEDGE + 1;
pub const RUIN_HANGAR: usize = RUIN_HOUSE + 1;
pub const RUBBLE_CHUNK: usize = RUIN_HANGAR + 1;
pub const ROOF_SLAB: usize = RUBBLE_CHUNK + 1;
/// Planar render-to-texture portal disc (material 38 = live destination view, 39 = glowing energy rim).
pub const PORTAL_DISC: usize = ROOF_SLAB + 1;
/// Aerial refueling tanker aircraft (KC-46 / KC-135 style), built in Blender.
pub const AIR_TANKER: usize = PORTAL_DISC + 1;
pub const CLOSE_BUILDINGS: usize = AIR_TANKER + 1;
pub const CLOSE_ROWAN: usize = CLOSE_BUILDINGS + BUILDINGS.len();
pub const LAMP_POST: usize = CLOSE_ROWAN + 1;
pub const CAR: usize = LAMP_POST + 1;
pub const HAY_BALE: usize = CAR + 1;
pub const DOCK: usize = HAY_BALE + 1;
pub const WOODPILE: usize = DOCK + 1;
pub const TRUCK: usize = WOODPILE + 1;
pub const BOAT: usize = TRUCK + 1;
pub const POWER_POLE: usize = BOAT + 1;
pub const FENCE: usize = POWER_POLE + 1;
pub const WINDSOCK: usize = FENCE + 1;
/// Dedicated high-detail Finnish 1-story terraced rowhouse (`rivitalo`).
pub const RIVITALO: usize = WINDSOCK + 1;
/// First model index reserved for individual breakable aircraft structural parts.
pub const PART_BASE: usize = RIVITALO + 1;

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
    for idx in 7..23 {
        // Radar, architecture, infrastructure, vehicles and planting.
        models.push(unpack_one(scenery, idx, &mut corners));
    }
    models.push(ruin_house(&mut corners));
    models.push(ruin_hangar(&mut corners));
    models.push(rubble_chunk(&mut corners));
    models.push(roof_slab(&mut corners));
    models.push(portal_disc(&mut corners));
    models.push(unpack_one(include_bytes!("../../../assets/air_tanker.bin"), 0, &mut corners));
    close::append(&mut corners, &mut models);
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
    // Tapered struts, hydraulic cylinders and limbs, in model coordinates.
    fn rod(&mut self, a: glam::Vec3, b: glam::Vec3, r0: f32, r1: f32, mat: i16) {
        let axis = (b - a).normalize();
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let spoke = |i: usize| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 8.).sin_cos();
            u * c + v * s
        };
        for i in 0..8 {
            let (p, q) = (spoke(i), spoke(i + 1));
            self.quad(a + p * r0, a + q * r0, b + q * r1, b + p * r1, mat);
            self.triangle([a, a + q * r0, a + p * r0], mat);
            self.triangle([b, b + p * r1, b + q * r1], mat);
        }
    }

    fn oval(&mut self, centre: glam::Vec3, size: glam::Vec3, mat: i16) {
        let at = |i: i32, j: i32| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 10.).sin_cos();
            let (y, r) = (j as f32 * std::f32::consts::PI / 6.).sin_cos();
            centre + size * glam::vec3(c * r, y, s * r)
        };
        for i in 0..10 {
            for j in -3..3 {
                let (a, b, c, d) = (at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j));
                if j < 2 {
                    self.triangle([a, b, c], mat);
                }
                if j > -3 {
                    self.triangle([a, c, d], mat);
                }
            }
        }
    }
}

fn chute(corners: &mut Vec<Corner>) -> Model {
    use glam::{Vec3, vec3};
    let mut m = Maker { first: corners.len(), corners, scale: 7. };
    const GORES: i32 = 12;
    // Billow each fabric panel between the seams and scallop the skirt.
    let at = |i: i32, ring: usize| {
        let (radius, high) = [(2.7, 4.6), (2.65, 5.08), (2.38, 5.65), (1.55, 6.25), (0.29, 6.55)][ring];
        let (sin, cos) = (i as f32 * std::f32::consts::PI / GORES as f32).sin_cos();
        let puff = if i % 2 == 0 { 0. } else { [0.18, 0.16, 0.13, 0.09, 0.015][ring] };
        vec3(cos * (radius + puff), high + puff, sin * (radius + puff))
    };
    for i in 0..GORES {
        let cloth = if i % 2 == 0 { 14 } else { 7 };
        for k in [2 * i, 2 * i + 1] {
            for ring in 0..4 {
                m.quad(at(k, ring), at(k, ring + 1), at(k + 1, ring + 1), at(k + 1, ring), cloth);
            }
        }
        let edge = at(2 * i, 0);
        let aside = edge.cross(Vec3::Y).normalize() * 0.012;
        let riser = vec3(edge.x.signum() * 0.20, 0.44, 0.);
        m.quad(edge - aside, edge + aside, riser + aside, riser - aside, 16);
    }
    m.done()
}

fn pilot(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    m.badge(vec3(0., 0.12, 0.02), vec3(0.17, 0.27, 0.11), 14);
    m.badge(vec3(0., 0.14, 0.16), vec3(0.153, 0.217, 0.078), 8);
    m.oval(vec3(0., 0.512, 0.), vec3(0.135, 0.15, 0.147), 7);
    m.oval(vec3(0., 0.514, -0.097), vec3(0.122, 0.074, 0.075), 16);
    m.badge(vec3(0., -0.032, -0.10), vec3(0.18, 0.032, 0.025), 8);
    for s in [-1., 1.] {
        let hip = vec3(s * 0.088, -0.106, 0.);
        let knee = vec3(s * 0.126, -0.36, -0.16);
        let foot = vec3(s * 0.152, -0.63, -0.086);
        m.rod(hip, knee, 0.092, 0.074, 14);
        m.rod(knee, foot, 0.074, 0.056, 14);
        m.badge(foot + vec3(0., -0.036, -0.042), vec3(0.062, 0.066, 0.119), 16);
        let shoulder = vec3(s * 0.159, 0.306, 0.);
        let elbow = vec3(s * 0.32, 0.19, -0.035);
        let hand = vec3(s * 0.224, 0.415, -0.12);
        m.rod(shoulder, elbow, 0.074, 0.06, 14);
        m.rod(elbow, hand, 0.06, 0.044, 14);
        m.badge(hand, vec3(0.049, 0.064, 0.043), 16);
        m.rod(vec3(s * 0.066, -0.03, -0.108), vec3(s * 0.134, 0.36, -0.091), 0.024, 0.029, 8);
        m.rod(shoulder, vec3(s * 0.20, 0.44, 0.), 0.019, 0.019, 16);
    }
    m.done()
}

fn leg(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 3. };
    // Rounded tread, recessed rim and axle. The wheel touches the deck at y = 0.
    let round = |i: usize, r: f32, x: f32| {
        let (sin, cos) = (i as f32 * std::f32::consts::TAU / 20.).sin_cos();
        vec3(x, 0.36 + sin * r, cos * r)
    };
    for side in [-1., 1.] {
        let profile = [
            (0., 0.36, 16),
            (0.093, 0.36, 16),
            (0.137, 0.31, 16),
            (0.137, 0.216, 16),
            (0.143, 0.20, 8),
            (0.109, 0.17, 7),
            (0.108, 0.083, 8),
        ];
        for pair in profile.windows(2) {
            let [(a, r, _), (b, q, mat)] = [pair[0], pair[1]];
            for i in 0..20 {
                m.quad(
                    round(i, r, a * side),
                    round(i + 1, r, a * side),
                    round(i + 1, q, b * side),
                    round(i, q, b * side),
                    mat,
                );
            }
        }
    }
    m.rod(vec3(-0.156, 0.36, 0.), vec3(0.235, 0.36, 0.), 0.087, 0.087, 8);
    m.rod(vec3(0.20, 0.36, 0.), vec3(0.20, 1.34, 0.), 0.056, 0.044, 7);
    m.rod(vec3(0.20, 1.02, 0.), vec3(0.20, 2.4, 0.), 0.09, 0.075, 8);
    m.rod(vec3(0.20, 0.78, 0.), vec3(0.20, 1.66, 0.47), 0.038, 0.052, 8);
    m.badge(vec3(0.20, 1.052, 0.), vec3(0.10, 0.061, 0.10), 7);
    m.badge(vec3(0.24, 1.61, 0.33), vec3(0.028, 0.48, 0.262), 8);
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
    // Launch rail and two sway braces meet the missile at the bottom.
    m.badge(vec3(0., 0.225, 0.08), vec3(0.083, 0.065, 0.77), 8);
    for z in [-0.31, 0.50] {
        m.badge(vec3(0., 0.18, z), vec3(0.104, 0.086, 0.082), 12);
    }
    m.done()
}

fn goose(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    m.oval(vec3(0., 0., 0.07), vec3(0.077, 0.07, 0.29), 7);
    m.badge(vec3(0., 0.04, -0.33), vec3(0.034, 0.035, 0.18), 16);
    m.oval(vec3(0., 0.07, -0.53), vec3(0.052, 0.047, 0.076), 16);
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
        // The primaries spread behind the leading edge, on the same flapping hinge.
        let wrist = p(0.79, 0.018, 0.05);
        m.quad(b, wrist, tip, c, 16);
        for i in 0..5 {
            let t = i as f32 / 5.;
            let root = wrist.lerp(c, t);
            let end = tip.lerp(p(0.76, -0.063, 0.32), t);
            m.quad(root, end, end.lerp(p(0.76, -0.063, 0.32), 0.16 / (1. - t)), wrist.lerp(c, t + 0.2), 16);
        }
        for v in &mut m.corners[start..] {
            v.axis[2] = 127;
            v.moves[0] = (side * 44.) as i8;
        }
    }
    m.done()
}

/// First-person fighter cockpit interior centered on the pilot's nominal eye `(0, 0, 0)`.
/// Every vertex stays beyond `z = -0.92` so it never clips `NEAR = 0.6` under head shake.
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

    // ---- Sleek, Low-Profile Matte Dark Carbon Glareshield / Coaming (material 24) ----
    // Lowered profile (y = -0.45 at center, sloping smoothly down to -0.58 at sides) for wide-open
    // forward and downward dogfight visibility.
    const SEG: usize = 14;
    let mut coam = Vec::with_capacity(SEG + 1);
    for i in 0..=SEG {
        let t = i as f32 / SEG as f32 * 2. - 1.; // -1..1
        let arch = (1. - t * t).max(0.).powf(0.75);
        let x = t * 1.06;
        let yl = -0.58 + 0.13 * arch;
        let zl = -1.06 - 0.14 * arch;
        let yf = -0.60 + 0.12 * arch;
        let zf = -1.96 - 0.14 * arch;
        coam.push((x, yl, zl, yf, zf));
    }
    for pair in coam.windows(2) {
        let (x0, yl0, zl0, yf0, zf0) = pair[0];
        let (x1, yl1, zl1, yf1, zf1) = pair[1];
        // Upper anti-glare deck.
        m.quad(vec3(x0, yl0, zl0), vec3(x1, yl1, zl1), vec3(x1, yf1, zf1), vec3(x0, yf0, zf0), 24);
        // Sculpted overhanging eyebrow lip facing the pilot.
        m.quad(vec3(x0, yl0 - 0.024, zl0), vec3(x1, yl1 - 0.024, zl1), vec3(x1, yl1, zl1), vec3(x0, yl0, zl0), 24);
        // Recessed dark instrument bulkhead closing the cockpit below.
        m.quad(
            vec3(x0, -0.88, zl0 - 0.03),
            vec3(x1, -0.88, zl1 - 0.03),
            vec3(x1, yl1 - 0.024, zl1 - 0.035),
            vec3(x0, yl0 - 0.024, zl0 - 0.035),
            24,
        );
    }

    // ---- 3 Crisp Angled Cockpit Displays, Master Caution Strips & HUD Projector Lens (material 23) ----
    // Left MFD (tactical radar / threat & lock) and Right MFD (live ADI + throttle/AB + health).
    for side in [-1., 1.] {
        let (x0, x1) = if side < 0. { (-0.47, -0.16) } else { (0.16, 0.47) };
        let (yb, yt) = (-0.69, -0.495);
        let (zb, zt) = (-1.17, -1.20);
        // Raised matte bezel frame around each MFD.
        m.quad(
            vec3(x0 - 0.020, yb - 0.018, zb - 0.008),
            vec3(x1 + 0.020, yb - 0.018, zb - 0.008),
            vec3(x1 + 0.020, yt + 0.018, zt - 0.008),
            vec3(x0 - 0.020, yt + 0.018, zt - 0.008),
            24,
        );
        // Crisp angled MFD glass display.
        m.quad(vec3(x0, yb, zb), vec3(x1, yb, zb), vec3(x1, yt, zt), vec3(x0, yt, zt), 23);
        // Master caution annunciator strip tucked neatly under the glareshield eyebrow lip.
        let (cx0, cx1) = if side < 0. { (-0.24, -0.12) } else { (0.12, 0.24) };
        m.quad(
            vec3(cx0, -0.478, -1.215),
            vec3(cx1, -0.478, -1.215),
            vec3(cx1, -0.458, -1.215),
            vec3(cx0, -0.458, -1.215),
            23,
        );
    }
    // Center UFC (Up-Front Controller) keypad, readout & AoA/G indexer strip.
    m.quad(
        vec3(-0.122, -0.666, -1.188),
        vec3(0.122, -0.666, -1.188),
        vec3(0.122, -0.460, -1.218),
        vec3(-0.122, -0.460, -1.218),
        24,
    );
    m.quad(
        vec3(-0.105, -0.650, -1.180),
        vec3(0.105, -0.650, -1.180),
        vec3(0.105, -0.475, -1.210),
        vec3(-0.105, -0.475, -1.210),
        23,
    );
    // Crisp recessed HUD projector lens on top of the center glareshield deck.
    m.quad(
        vec3(-0.095, -0.449, -1.30),
        vec3(0.095, -0.449, -1.30),
        vec3(0.085, -0.462, -1.52),
        vec3(-0.085, -0.462, -1.52),
        23,
    );

    // ---- Wide-Angle Sleek Angled HUD Combiner Frame + Edge-Lit Emerald Optics ----
    // Open center sightline (opaque shader) with slim tilted twin struts and gleaming emerald glass bevels.
    for side in [-1., 1.] {
        let x = side * 0.235;
        let dx = vec3(side * 0.011, 0., 0.);
        let dz = vec3(0., 0., -0.014);
        let base = vec3(x, -0.456, -1.28);
        let top = vec3(x * 0.94, -0.255, -1.42);
        beam(&mut m, base, base + dx, top, top + dx, dz, 24);
        // Subtle tilted emerald optical glass edge bevel along the inner rim of each combiner strut.
        let gx = vec3(-side * 0.009, 0., 0.);
        let gbase = vec3(x, -0.444, -1.288);
        let gtop = vec3(x * 0.94, -0.260, -1.424);
        if side > 0. {
            m.quad(gbase + gx, gbase, gtop, gtop + gx, 23);
        } else {
            m.quad(gbase, gbase + gx, gtop + gx, gtop, 23);
        }
    }
    // Slender combiner pedestal base bar + low optical combiner bevel lip.
    beam(
        &mut m,
        vec3(-0.235, -0.448, -1.28),
        vec3(0.235, -0.448, -1.28),
        vec3(-0.235, -0.436, -1.292),
        vec3(0.235, -0.436, -1.292),
        vec3(0., 0., -0.012),
        24,
    );
    m.quad(
        vec3(-0.226, -0.436, -1.292),
        vec3(0.226, -0.436, -1.292),
        vec3(0.224, -0.422, -1.304),
        vec3(-0.224, -0.422, -1.304),
        23,
    );

    // ---- Slim, Wide & High Sculpted Stealth Canopy Arch (unobstructed upper dogfight sightline) ----
    // Pushed high (apex y = +1.06) and wide (x = +-1.38) so the primary upper lead-pursuit cone is wide open.
    const ARCH: usize = 20;
    let mut bow = Vec::with_capacity(ARCH + 1);
    for i in 0..=ARCH {
        let a = std::f32::consts::PI * (1. - i as f32 / ARCH as f32); // PI (left) -> 0 (right)
        let x = a.cos() * 1.38;
        let y = -0.50 + a.sin().powf(0.75) * 1.56;
        let z = -0.98 - a.sin() * 0.24;
        bow.push(vec3(x, y, z));
    }
    for pair in bow.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let out_a = a.with_z(0.).normalize_or(Vec3::Y) * 0.024;
        let out_b = b.with_z(0.).normalize_or(Vec3::Y) * 0.024;
        beam(&mut m, a, a + out_a, b, b + out_b, vec3(0., 0., -0.032), 24);
    }
    // Sleek side canopy rails and angled side consoles framing the lower periphery.
    for side in [-1., 1.] {
        let a0 = vec3(side * 1.06, -0.58, -1.06);
        let a1 = vec3(side * 1.38, -0.50, -0.98);
        let b0 = vec3(side * 0.86, -0.60, -1.96);
        let b1 = vec3(side * 1.08, -0.59, -1.96);
        let c0 = vec3(side * 1.02, -0.84, -1.00);
        let c1 = vec3(side * 0.84, -0.84, -1.96);
        if side > 0. {
            m.quad(a0, a1, b1, b0, 24);
            m.quad(a0, b0, c1, c0, 24);
        } else {
            m.quad(a1, a0, b0, b1, 24);
            m.quad(b0, a0, c0, c1, 24);
        }
    }

    // ---- Smooth 14-Segment Sculpted Forward Fighter Nose & Fuselage Shoulder Contour (material 0) ----
    // Matches the player's actual camo livery with sleek low-drag taper to the radome tip.
    const NOSE_SEG: usize = 14;
    let nose_rings: [(f32, f32, f32, f32); 7] = [
        // (z, half_width, top_y, drop)
        (-2.02, 0.86, -0.49, 0.22),
        (-2.55, 0.72, -0.52, 0.19),
        (-3.15, 0.56, -0.56, 0.16),
        (-3.80, 0.39, -0.61, 0.13),
        (-4.45, 0.23, -0.66, 0.09),
        (-5.05, 0.10, -0.70, 0.05),
        (-5.60, 0.015, -0.74, 0.015),
    ];
    let pt = |ring: (f32, f32, f32, f32), k: usize| {
        let a = std::f32::consts::PI * (1. - k as f32 / NOSE_SEG as f32); // left to right over top arc
        let c = a.cos();
        let s = a.sin();
        // Subtle stealth chine flare near the lower shoulders, smooth rounded upper spine.
        let chine = 1. + 0.06 * (1. - s) * (1. - s);
        vec3(c * ring.1 * chine, ring.2 - (1. - s.powf(0.88)) * ring.3, ring.0)
    };
    for pair in nose_rings.windows(2) {
        for k in 0..NOSE_SEG {
            m.quad(pt(pair[0], k), pt(pair[0], k + 1), pt(pair[1], k + 1), pt(pair[1], k), 0);
        }
    }
    m.done()
}

/// Helper: add a solid 6-sided slab with arbitrary bottom corners and extrusion vector.
fn slab(m: &mut Maker<'_>, a: glam::Vec3, b: glam::Vec3, c: glam::Vec3, d: glam::Vec3, thick: glam::Vec3, mat: i16) {
    let (a2, b2, c2, d2) = (a + thick, b + thick, c + thick, d + thick);
    m.quad(a, b, c, d, mat);
    m.quad(d2, c2, b2, a2, mat);
    m.quad(a, d, d2, a2, mat);
    m.quad(b, b2, c2, c, mat);
    m.quad(a, a2, b2, b, mat);
    m.quad(d, c, c2, d2, mat);
}

/// Jagged broken wall strip along a horizontal segment from `p0` to `p1` with varying fractured top heights.
fn broken_wall(
    m: &mut Maker<'_>,
    p0: glam::Vec2,
    p1: glam::Vec2,
    y_bot: f32,
    heights: &[f32],
    thickness: f32,
    (outer_mat, inner_mat): (i16, i16),
) {
    use glam::vec3;
    let dir = (p1 - p0).normalize_or_zero();
    let inward = glam::vec2(-dir.y, dir.x) * thickness;
    let segs = heights.len() - 1;
    for i in 0..segs {
        let t0 = i as f32 / segs as f32;
        let t1 = (i + 1) as f32 / segs as f32;
        let q0 = p0.lerp(p1, t0);
        let q1 = p0.lerp(p1, t1);
        let h0 = heights[i];
        let h1 = heights[i + 1];
        if h0 <= 0.02 && h1 <= 0.02 {
            continue;
        }
        let o00 = vec3(q0.x, y_bot, q0.y);
        let o10 = vec3(q1.x, y_bot, q1.y);
        let o11 = vec3(q1.x, h1, q1.y);
        let o01 = vec3(q0.x, h0, q0.y);
        let i00 = vec3(q0.x + inward.x, y_bot, q0.y + inward.y);
        let i10 = vec3(q1.x + inward.x, y_bot, q1.y + inward.y);
        let i11 = vec3(q1.x + inward.x, h1, q1.y + inward.y);
        let i01 = vec3(q0.x + inward.x, h0, q0.y + inward.y);
        m.quad(o00, o10, o11, o01, outer_mat);
        m.quad(i10, i00, i01, i11, inner_mat);
        m.quad(o01, o11, i11, i01, 32);
        if i == 0 || heights[i - 1] <= 0.02 {
            m.quad(i00, o00, o01, i01, 32);
        }
        if i + 1 == segs || heights.get(i + 2).copied().unwrap_or(0.) <= 0.02 {
            m.quad(o10, i10, i11, o11, 32);
        }
    }
}

/// Hollowed-out, jagged ruined building shell with breached walls, collapsed roof section,
/// exposed charred rafters, and a tumbled masonry rubble mound spilling out the breach.
fn ruin_house(corners: &mut Vec<Corner>) -> Model {
    use glam::{vec2, vec3};
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    slab(
        &mut m,
        vec3(-0.50, -0.25, -0.50),
        vec3(0.50, -0.25, -0.50),
        vec3(0.50, -0.25, 0.50),
        vec3(-0.50, -0.25, 0.50),
        vec3(0., 0.28, 0.),
        32,
    );
    m.quad(vec3(-0.44, 0.035, -0.44), vec3(0.44, 0.035, -0.44), vec3(0.44, 0.035, 0.44), vec3(-0.44, 0.035, 0.44), 8);

    let thick = 0.055;
    broken_wall(
        &mut m,
        vec2(-0.48, -0.48),
        vec2(0.48, -0.48),
        -0.02,
        &[0.56, 0.52, 0.36, 0.44, 0.22, 0.28, 0.38],
        thick,
        (11, 32),
    );
    broken_wall(
        &mut m,
        vec2(0.48, -0.48),
        vec2(0.48, 0.48),
        -0.02,
        &[0.38, 0.46, 0.30, 0.16, 0.22, 0.12],
        thick,
        (11, 32),
    );
    broken_wall(
        &mut m,
        vec2(0.48, 0.48),
        vec2(-0.48, 0.48),
        -0.02,
        &[0.14, 0.08, 0.0, 0.0, 0.16, 0.30],
        thick,
        (11, 32),
    );
    broken_wall(
        &mut m,
        vec2(-0.48, 0.48),
        vec2(-0.48, -0.48),
        -0.02,
        &[0.30, 0.22, 0.42, 0.50, 0.46, 0.56],
        thick,
        (11, 32),
    );

    let peaks = [
        (vec3(-0.18, 0.26, -0.14), 0.28, 32),
        (vec3(0.16, 0.22, -0.06), 0.26, 32),
        (vec3(-0.04, 0.20, 0.22), 0.30, 11),
        (vec3(0.08, 0.13, 0.50), 0.24, 32),
        (vec3(-0.24, 0.15, 0.34), 0.20, 32),
    ];
    for (peak, rad, mat) in peaks {
        let base_y = 0.02;
        let ring: [glam::Vec3; 5] = std::array::from_fn(|k| {
            let a = k as f32 * std::f32::consts::TAU / 5. + peak.x * 4.;
            let r = rad * (0.78 + 0.35 * ((k as f32 * 2.3 + peak.z * 7.).sin() * 0.5 + 0.5));
            vec3((peak.x + a.cos() * r).clamp(-0.62, 0.62), base_y, (peak.z + a.sin() * r).clamp(-0.62, 0.68))
        });
        for k in 0..5 {
            m.triangle([ring[k], ring[(k + 1) % 5], peak], mat);
        }
    }

    slab(
        &mut m,
        vec3(-0.44, 0.44, -0.44),
        vec3(0.16, 0.28, -0.40),
        vec3(0.10, 0.12, 0.18),
        vec3(-0.40, 0.24, 0.12),
        vec3(0.01, 0.035, 0.01),
        13,
    );

    let rafters = [
        (vec3(-0.44, 0.46, -0.36), vec3(-0.08, 0.58, -0.22)),
        (vec3(-0.44, 0.38, -0.10), vec3(0.04, 0.24, -0.04)),
        (vec3(0.42, 0.36, -0.32), vec3(0.08, 0.20, -0.16)),
        (vec3(-0.36, 0.28, 0.34), vec3(-0.02, 0.44, 0.12)),
        (vec3(0.24, 0.12, 0.18), vec3(0.46, 0.34, 0.02)),
    ];
    for (a, b) in rafters {
        m.rod(a, b, 0.024, 0.016, 36);
    }
    m.done()
}

/// Blown-open arched steel hangar skeleton: bent/snapped structural arch ribs, torn corrugated skin,
/// shattered concrete side blast walls, and interior rubble.
fn ruin_hangar(corners: &mut Vec<Corner>) -> Model {
    use glam::{vec2, vec3};
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    slab(
        &mut m,
        vec3(-0.50, -0.18, -0.50),
        vec3(0.50, -0.18, -0.50),
        vec3(0.50, -0.18, 0.50),
        vec3(-0.50, -0.18, 0.50),
        vec3(0., 0.21, 0.),
        32,
    );
    broken_wall(&mut m, vec2(-0.48, -0.48), vec2(0.48, -0.48), 0., &[0.36, 0.32, 0.14, 0.26, 0.34], 0.05, (32, 32));
    broken_wall(&mut m, vec2(0.48, 0.48), vec2(-0.48, 0.48), 0., &[0.34, 0.18, 0.08, 0.28, 0.36], 0.05, (32, 32));

    let stations: [(f32, f32, bool); 5] =
        [(-0.44, 0.92, false), (-0.22, 0.78, true), (0.02, 0.55, true), (0.24, 0.84, true), (0.44, 0.95, false)];
    for (x, height, snapped) in stations {
        let segs = 10;
        let pt = |k: usize| {
            let a = std::f32::consts::PI * k as f32 / segs as f32;
            let z = a.cos() * 0.46;
            let sag = if snapped && (4..=6).contains(&k) { 0.28 } else { 0. };
            let y = (0.28 + a.sin() * 0.64 * height - sag).max(0.06);
            vec3(x + if snapped && k == 5 { 0.05 } else { 0. }, y, z)
        };
        for k in 0..segs {
            if snapped && k == 5 {
                continue;
            }
            m.rod(pt(k), pt(k + 1), 0.022, 0.022, 34);
        }
    }
    slab(
        &mut m,
        vec3(-0.46, 0.36, -0.46),
        vec3(-0.20, 0.34, -0.46),
        vec3(-0.22, 0.76, -0.14),
        vec3(-0.46, 0.84, -0.16),
        vec3(0., 0.02, 0.),
        13,
    );
    slab(
        &mut m,
        vec3(0.22, 0.34, 0.46),
        vec3(0.46, 0.36, 0.46),
        vec3(0.46, 0.86, 0.14),
        vec3(0.22, 0.78, 0.16),
        vec3(0., 0.02, 0.),
        13,
    );
    slab(
        &mut m,
        vec3(-0.26, 0.06, -0.22),
        vec3(0.24, 0.18, -0.18),
        vec3(0.28, 0.08, 0.26),
        vec3(-0.18, 0.22, 0.22),
        vec3(0., 0.022, 0.),
        13,
    );
    for (cx, cz, h) in [(-0.10, 0.05, 0.22), (0.18, -0.12, 0.19), (-0.28, 0.24, 0.16)] {
        let peak = vec3(cx, h, cz);
        let ring: [glam::Vec3; 4] = [
            vec3(cx - 0.16, 0.03, cz - 0.12),
            vec3(cx + 0.14, 0.03, cz - 0.15),
            vec3(cx + 0.17, 0.03, cz + 0.13),
            vec3(cx - 0.13, 0.03, cz + 0.16),
        ];
        for k in 0..4 {
            m.triangle([ring[k], ring[(k + 1) % 4], peak], 8);
        }
    }
    m.done()
}

/// Angular, fractured masonry / concrete chunk for flying building debris and settled ground rubble.
fn rubble_chunk(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    let v = [
        vec3(-0.48, -0.26, -0.34),
        vec3(0.42, -0.30, -0.44),
        vec3(0.52, -0.22, 0.36),
        vec3(-0.36, -0.28, 0.46),
        vec3(-0.32, 0.34, -0.26),
        vec3(0.36, 0.24, -0.18),
        vec3(0.24, 0.38, 0.32),
        vec3(-0.40, 0.18, 0.24),
    ];
    m.quad(v[0], v[3], v[2], v[1], 32);
    m.quad(v[4], v[5], v[6], v[7], 11);
    m.quad(v[0], v[1], v[5], v[4], 11);
    m.quad(v[1], v[2], v[6], v[5], 32);
    m.quad(v[2], v[3], v[7], v[6], 32);
    m.quad(v[3], v[0], v[4], v[7], 32);
    m.done()
}

/// Broken roof / wall panel with exposed charred framing rafters on the underside.
fn roof_slab(corners: &mut Vec<Corner>) -> Model {
    use glam::vec3;
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    let top = [
        vec3(-0.52, 0.04, -0.38),
        vec3(0.44, 0.05, -0.46),
        vec3(0.54, 0.02, 0.22),
        vec3(0.12, 0.04, 0.48),
        vec3(-0.46, 0.03, 0.34),
    ];
    let bot = top.map(|p| p - vec3(0., 0.07, 0.));
    for i in 1..4 {
        m.triangle([top[0], top[i], top[i + 1]], 13);
        m.triangle([bot[0], bot[i + 1], bot[i]], 36);
    }
    for i in 0..5 {
        let j = (i + 1) % 5;
        m.quad(bot[i], bot[j], top[j], top[i], 36);
    }
    m.rod(vec3(-0.48, -0.06, -0.22), vec3(0.56, -0.06, -0.18), 0.032, 0.022, 36);
    m.rod(vec3(-0.44, -0.06, 0.16), vec3(0.46, -0.06, 0.20), 0.032, 0.020, 36);
    m.done()
}

/// Double-sided circular portal disc (radius 1 in XY plane) for live render-to-texture portal views.
fn portal_disc(corners: &mut Vec<Corner>) -> Model {
    use glam::{Vec3, vec3};
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    const SEGS: usize = 24;
    let ring = |r: f32, k: usize| {
        let a = k as f32 * std::f32::consts::TAU / SEGS as f32;
        vec3(a.cos() * r, a.sin() * r, 0.)
    };
    for k in 0..SEGS {
        let (a, b) = (ring(0.88, k), ring(0.88, k + 1));
        let (c, d) = (ring(1.0, k), ring(1.0, k + 1));
        // Double-sided live portal view interior (material 38).
        m.triangle([Vec3::ZERO, a, b], 38);
        m.triangle([Vec3::ZERO, b, a], 38);
        // Double-sided glowing energy rim (material 39).
        m.quad(a, c, d, b, 39);
        m.quad(b, d, c, a, 39);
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
        Self::with_alpha(bytes, |_| 255)
    }

    fn with_alpha(bytes: &[u8], alpha: impl Fn(usize) -> u8) -> Self {
        let mut decoder = JpegDecoder::new(bytes);
        let rgb = decoder.decode().expect("our own picture");
        let (side, _) = decoder.dimensions().expect("it is decoded");
        let rgba = rgb.as_chunks().0.iter().enumerate().flat_map(|(i, [r, g, b])| [*r, *g, *b, alpha(i)]);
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
    let mut linear: Vec<Picture> = read(pictures!("nor_gl"));
    linear.push(super::foliage::branches());
    (read(pictures!("Diffuse")), linear)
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

/// Summer reflectance at the same pixel centres as the elevation and cover grids.
pub fn summer(map: Map) -> Option<Picture> {
    let bytes: &[u8] = match map {
        Map::Island => return None,
        Map::Aavasaksa => include_bytes!("../../../assets/aavasaksa/summer.jpg"),
        Map::Toholampi => include_bytes!("../../../assets/toholampi/summer.jpg"),
    };
    // Keep the shoreline independent of crop colours when filtering across riverbanks.
    let survey = Survey::of(map)?;
    Some(Picture::with_alpha(bytes, |i| if survey.kind(i) == 2 { 0 } else { 255 }))
}

/// The land-cover grid and sparse overlays built by tools/valley.py.
struct Survey {
    cover: &'static [u8],
    fields: &'static [u8],
}

impl Survey {
    fn of(map: Map) -> Option<Self> {
        match map {
            Map::Island => None,
            Map::Aavasaksa => Some(Self { cover: include_bytes!("../../../assets/aavasaksa/cover.bin"), fields: &[] }),
            Map::Toholampi => Some(Self {
                cover: include_bytes!("../../../assets/toholampi/cover.bin"),
                fields: include_bytes!("../../../assets/toholampi/fields.bin"),
            }),
        }
    }

    fn kind(&self, i: usize) -> u8 {
        (self.cover[i / 4] >> (2 * (i % 4))) & 3
    }

    fn overlay(&self, rgba: &mut [u8]) {
        let mut cell = 0;
        for &record in self.fields.as_chunks::<4>().0 {
            cell += (u32::from_le_bytes(record) & 0x00ff_ffff) as usize;
            if rgba[cell * 4 + 2] != 0 {
                rgba[cell * 4 + 2] = record[3];
                rgba[cell * 4 + 3] = 0;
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
                // Blue distinguishes water (0), crops (84–122) and other ground (128).
                let k = j * n + i;
                let kind = survey.kind(k);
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
    super::roads::clear(land, &mut rgba);
    Picture::new(n as u32, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summer_matches_the_survey_grid() {
        assert!(summer(Map::Island).is_none());
        for map in [Map::Aavasaksa, Map::Toholampi] {
            let picture = summer(map).unwrap();
            let survey = Survey::of(map).unwrap();
            let pixels = survey.cover.len() * 4;
            assert_eq!(picture.side as usize * picture.side as usize, pixels);
            assert_eq!(picture.levels[0].len(), pixels * 4);
            // The median green reflectance should be higher over forest than over water.
            let mut forest = Vec::new();
            let mut water = Vec::new();
            for (i, pixel) in picture.levels[0].as_chunks::<4>().0.iter().enumerate().step_by(31) {
                assert_eq!(pixel[3] == 0, survey.kind(i) == 2);
                match survey.kind(i) {
                    1 => forest.push(pixel[1]),
                    2 => water.push(pixel[1]),
                    _ => {}
                }
            }
            let median = |mut v: Vec<u8>| {
                let mid = v.len() / 2;
                *v.select_nth_unstable(mid).1
            };
            assert!(median(forest) > median(water) + 15);
        }
    }

    #[test]
    fn models_are_whole_and_as_long_as_the_rules_say() {
        let (corners, models) = models();
        assert_eq!(models.len(), PART_BASE);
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
