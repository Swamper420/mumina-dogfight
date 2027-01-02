//! Close scenery uses the same footprints as tools/blender_scenery.py.
//! Y is the fraction of total height, and the street is towards -Z.
use super::{BUILDINGS, Corner, Maker, Model};
use glam::{Vec3, vec3};

const ROOF: i16 = 13;
const DARK: i16 = 25;
const CONCRETE: i16 = 32;
const CASING: i16 = 35;
const BUSH: i16 = 37;
const GLASS: i16 = 42;
const ZINC: i16 = 43;
const LEAVES: i16 = 44;
const CAR_BODY: i16 = 45;
const LAMP: i16 = 46;
const BALE: i16 = 47;
const TIMBER: i16 = 48;
const SOCK: i16 = 49;
const BOAT_HULL: i16 = 50;

pub(super) fn append(corners: &mut Vec<Corner>, models: &mut Vec<Model>) {
    for (style, source) in BUILDINGS.into_iter().enumerate() {
        let model = models[source];
        let first = corners.len();
        corners.extend_from_within(model.first as usize..(model.first + model.count) as usize);
        // Plain weatherboards and brick, without the distant window pattern.
        for c in &mut corners[first..] {
            c.at[3] = match c.at[3] {
                11 => 40,
                29 => 41,
                other => other,
            };
        }
        let mut m = Maker { first, corners, scale: 1. };
        facade(&mut m, style);
        models.push(m.done());
    }
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    rowan(&mut m);
    models.push(m.done());

    // Close-up lived-in world props in exact constant order: LAMP_POST, CAR, HAY_BALE, DOCK, WOODPILE.
    let mut m = Maker { first: corners.len(), corners, scale: 8. };
    lamp_post(&mut m);
    models.push(m.done());

    let mut m = Maker { first: corners.len(), corners, scale: 3. };
    car(&mut m);
    models.push(m.done());

    let mut m = Maker { first: corners.len(), corners, scale: 1.5 };
    hay_bale(&mut m);
    models.push(m.done());

    let mut m = Maker { first: corners.len(), corners, scale: 11. };
    dock(&mut m);
    models.push(m.done());

    let mut m = Maker { first: corners.len(), corners, scale: 2. };
    woodpile(&mut m);
    models.push(m.done());

    // Round 2 models in exact constant order: TRUCK, BOAT, POWER_POLE, FENCE, WINDSOCK.
    let mut m = Maker { first: corners.len(), corners, scale: 5. };
    truck(&mut m);
    models.push(m.done());

    let mut m = Maker { first: corners.len(), corners, scale: 4. };
    boat(&mut m);
    models.push(m.done());

    let mut m = Maker { first: corners.len(), corners, scale: 12. };
    power_pole(&mut m);
    models.push(m.done());

    let mut m = Maker { first: corners.len(), corners, scale: 4.5 };
    fence(&mut m);
    models.push(m.done());

    let mut m = Maker { first: corners.len(), corners, scale: 7. };
    windsock(&mut m);
    models.push(m.done());

    // Round 3 dedicated Finnish 1-story terraced rowhouse (`RIVITALO`).
    let mut m = Maker { first: corners.len(), corners, scale: 1. };
    rivitalo(&mut m);
    models.push(m.done());
}

impl Maker<'_> {
    fn timber(&mut self, centre: Vec3, size: Vec3, material: i16) {
        let Vec3 { x, y, z } = centre;
        let h = size * 0.5;
        self.prism(
            &[(x - h.x, y - h.y), (x + h.x, y - h.y), (x + h.x, y + h.y), (x - h.x, y + h.y)],
            z - h.z,
            z + h.z,
            material,
        );
    }

    /// Extrude a clockwise (z, y) side profile along X from `x0` to `x1` (outward normals).
    fn extrude_x(&mut self, profile: &[(f32, f32)], x0: f32, x1: f32, mat: i16) {
        let v = |i: usize, x| vec3(x, profile[i].1, profile[i].0);
        for i in 0..profile.len() {
            let j = (i + 1) % profile.len();
            self.quad(v(i, x0), v(j, x0), v(j, x1), v(i, x1), mat);
            if i > 0 && j != 0 {
                self.triangle([v(0, x1), v(j, x1), v(i, x1)], mat);
                self.triangle([v(0, x0), v(i, x0), v(j, x0)], mat);
            }
        }
    }

    /// Extrude a tapered side profile along X, scaling (z, y) offsets at the top edge inwards for car cabins.
    fn frustum_x(&mut self, bottom: [(f32, f32); 2], top: [(f32, f32); 2], half_bot: f32, half_top: f32, mat: i16) {
        let b0l = vec3(-half_bot, bottom[0].1, bottom[0].0);
        let b1l = vec3(-half_bot, bottom[1].1, bottom[1].0);
        let b1r = vec3(half_bot, bottom[1].1, bottom[1].0);
        let b0r = vec3(half_bot, bottom[0].1, bottom[0].0);
        let t0l = vec3(-half_top, top[0].1, top[0].0);
        let t1l = vec3(-half_top, top[1].1, top[1].0);
        let t1r = vec3(half_top, top[1].1, top[1].0);
        let t0r = vec3(half_top, top[0].1, top[0].0);
        self.quad(t0l, t1l, t1r, t0r, mat); // top
        self.quad(b0l, b0r, b1r, b1l, mat); // bottom
        self.quad(b0l, b1l, t1l, t0l, mat); // -X side
        self.quad(b1r, b0r, t0r, t1r, mat); // +X side
        self.quad(b0r, b0l, t0l, t0r, mat); // edge 0
        self.quad(b1l, b1r, t1r, t1l, mat); // edge 1
    }

    // Static geometry shares the packed UV fields used by the character mesh.
    fn textured(&mut self, origin: Vec3, u: Vec3, v: Vec3, mat: i16) {
        let first = self.corners.len();
        self.quad(origin, origin + u, origin + u + v, origin + v, mat);
        for (c, (x, y)) in self.corners[first..].iter_mut().zip([(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)]) {
            c.hinge = [8192 * x, 8192 * y, (first % 32767) as i16, 0];
        }
    }

    /// Sloped gable bargeboard (`otsalauta`) running along YZ between `(z0, y0)` and `(z1, y1)` with `z0 < z1`.
    #[allow(clippy::too_many_arguments)]
    fn bargeboard(&mut self, x: f32, y0: f32, z0: f32, y1: f32, z1: f32, thick_x: f32, depth: f32, mat: i16) {
        debug_assert!(z0 < z1);
        let dir = vec3(0., y1 - y0, z1 - z0).normalize();
        // Upward normal perpendicular to the slope in the YZ plane.
        let n_up = vec3(0., dir.z, -dir.y);
        let h = n_up * (depth * 0.5);
        // Clockwise order in (z, y): bottom-left -> top-left -> top-right -> bottom-right.
        let profile = [(z0 - h.z, y0 - h.y), (z0 + h.z, y0 + h.y), (z1 + h.z, y1 + h.y), (z1 - h.z, y1 - h.y)];
        self.extrude_x(&profile, x - thick_x * 0.5, x + thick_x * 0.5, mat);
    }

    /// Sloped gable bargeboard (`otsalauta`) running along XY between `(x0, y0)` and `(x1, y1)` with `x0 < x1`.
    #[allow(clippy::too_many_arguments)]
    fn bargeboard_z(&mut self, z: f32, x0: f32, y0: f32, x1: f32, y1: f32, thick_z: f32, depth: f32, mat: i16) {
        debug_assert!(x0 < x1);
        let dir = vec3(x1 - x0, y1 - y0, 0.).normalize();
        let n_up = vec3(-dir.y, dir.x, 0.);
        let h = n_up * (depth * 0.5);
        let outline = [(x0 - h.x, y0 - h.y), (x1 - h.x, y1 - h.y), (x1 + h.x, y1 + h.y), (x0 + h.x, y0 + h.y)];
        self.prism(&outline, z - thick_z * 0.5, z + thick_z * 0.5, mat);
    }

    fn window(&mut self, centre: Vec3, normal: Vec3, w: f32, h: f32) {
        let up = Vec3::Y;
        let right = up.cross(normal);
        let at = |x: f32, y: f32, z: f32| centre + right * x + up * y + normal * z;
        let size = |x: f32, y: f32, z: f32| right.abs() * x + up * y + normal.abs() * z;
        self.textured(at(-w / 2., -h / 2., 0.002), right * w, up * h, GLASS);
        // Authentic Finnish `ruutuikkuna` / `tuuletusikkuna`: wider crisp white `ikkunanpielet` casing,
        // asymmetric vertical mullion for the narrow side ventilation casement, small transom bar in the
        // upper third of the vent pane, white header drip-cap (`otsalauta`), and projecting zinc sill.
        let jamb = (w * 0.088).clamp(0.0045, 0.014);
        let rail = (h * 0.088).clamp(0.0085, 0.021);
        for sign in [-1., 1.] {
            self.timber(at(sign * (w * 0.5 + jamb * 0.34), 0., 0.006), size(jamb, h + rail * 1.4, 0.014), CASING);
            self.timber(at(0., sign * (h * 0.5 + rail * 0.25), 0.006), size(w + jamb * 1.6, rail, 0.014), CASING);
        }
        let mull_x = w * 0.21;
        let mull_w = (jamb * 0.62).max(0.003);
        self.timber(at(mull_x, 0., 0.007), size(mull_w, h, 0.010), CASING);
        // Horizontal transom bar splitting the narrow side ventilation casement (`tuuletusikkuna`).
        let vent_w = w * 0.5 - mull_x;
        self.timber(at(mull_x + vent_w * 0.5, h * 0.19, 0.007), size(vent_w, mull_w, 0.010), CASING);
        // White decorative header drip-cap (`otsalauta`) and projecting zinc windowsill (`vesipelti`).
        self.timber(at(0., h * 0.5 + rail * 0.88, 0.010), size(w + jamb * 2.4, rail * 0.52, 0.021), CASING);
        self.timber(at(0., -h * 0.5 - rail * 0.72, 0.012), size(w + jamb * 2.2, rail * 0.44, 0.026), ZINC);
    }

    fn gutter(&mut self, start: f32, end: f32, y: f32, z: f32, wall: f32) {
        let sign = z.signum();
        let x = if sign > 0. { end - 0.073 } else { start + 0.073 };
        self.rod(vec3(start, y, z), vec3(end, y, z), 0.009, 0.009, ZINC);
        let pipe = wall + 0.009 * sign;
        let path = [
            vec3(x, y, z),
            vec3(x, y - 0.036, z),
            vec3(x, y - 0.096, pipe),
            vec3(x, 0.072, pipe),
            vec3(x, 0.046, pipe + sign * 0.032),
        ];
        for pair in path.windows(2) {
            self.rod(pair[0], pair[1], 0.005, 0.005, ZINC);
        }
        for height in [0.14, y - 0.15] {
            self.timber(vec3(x, height, pipe), vec3(0.014, 0.012, 0.021), ZINC);
        }
    }

    fn snow_guard(&mut self, x0: f32, x1: f32, y: f32, z: f32) {
        self.rod(vec3(x0, y + 0.014, z), vec3(x1, y + 0.014, z), 0.004, 0.004, ZINC);
        self.rod(vec3(x0, y + 0.026, z), vec3(x1, y + 0.026, z), 0.004, 0.004, ZINC);
        let span = x1 - x0;
        let posts = ((span / 0.24).round() as usize).max(2);
        for i in 0..=posts {
            let x = x0 + span * i as f32 / posts as f32;
            self.timber(vec3(x, y + 0.012, z), vec3(0.008, 0.032, 0.012), ZINC);
        }
    }

    fn vent_pipe(&mut self, x: f32, y_base: f32, y_top: f32, z: f32, r: f32) {
        let top = y_top.min(0.996);
        self.rod(vec3(x, y_base, z), vec3(x, top - 0.012, z), r, r, ZINC);
        self.rod(vec3(x, top - 0.008, z), vec3(x, top, z), r * 1.65, r * 0.65, ZINC);
    }

    fn porch_lantern(&mut self, x: f32, y: f32, z_wall: f32, z_face: f32) {
        let z_mid = (z_wall + z_face) * 0.5;
        let arm = (z_wall - z_face).abs() + 0.018;
        self.timber(vec3(x, y + 0.022, z_mid), vec3(0.012, 0.010, arm), ZINC);
        self.timber(vec3(x, y + 0.018, z_face - 0.008), vec3(0.026, 0.010, 0.026), ZINC);
        self.timber(vec3(x, y, z_face - 0.008), vec3(0.018, 0.028, 0.018), LAMP);
        self.timber(vec3(x, y - 0.016, z_face - 0.008), vec3(0.020, 0.005, 0.020), ZINC);
    }

    fn hvac_unit(&mut self, x: f32, y_base: f32, z: f32, size: Vec3) {
        let top = (y_base + size.y).min(0.995);
        let h = top - y_base;
        self.timber(vec3(x, y_base + h * 0.5, z), vec3(size.x, h, size.z), ZINC);
        self.timber(vec3(x, top + 0.002, z), vec3(size.x * 0.72, 0.005, size.z * 0.72), DARK);
    }

    fn crown_molding(&mut self, centre: Vec3, normal: Vec3, w: f32, h: f32) {
        let up = Vec3::Y;
        let right = up.cross(normal);
        let at = |x: f32, y: f32, z: f32| centre + right * x + up * y + normal * z;
        let size = |x: f32, y: f32, z: f32| right.abs() * x + up * y + normal.abs() * z;
        self.timber(at(0., h * 0.5 + 0.015, 0.011), size(w + 0.036, 0.019, 0.022), CASING);
        self.timber(at(0., h * 0.5 + 0.027, 0.014), size(w + 0.044, 0.006, 0.028), ZINC);
    }
}

fn facade(m: &mut Maker, style: usize) {
    let front = Vec3::NEG_Z;
    let back = Vec3::Z;
    if style <= 2 {
        let dormer = style == 1;
        let end = if dormer { 0.485 } else { 0.49 };
        let rear = if dormer { 0.491 } else { 0.49 };
        let y = if dormer { 0.31 } else { 0.347 };
        for x in [-0.32, 0., 0.32] {
            m.window(vec3(x, y, rear), back, 0.173, 0.215);
            m.crown_molding(vec3(x, y, rear), back, 0.173, 0.215);
        }
        for sign in [-1., 1.] {
            for z in [-0.19, 0.237] {
                m.window(vec3(sign * end, y, z), Vec3::X * sign, 0.196, 0.22);
                m.crown_molding(vec3(sign * end, y, z), Vec3::X * sign, 0.196, 0.22);
            }
            if style != 2 {
                let gz = if dormer { 0.058 } else { 0. };
                m.window(vec3(sign * end, 0.737, gz), Vec3::X * sign, 0.118, 0.13);
                m.crown_molding(vec3(sign * end, 0.737, gz), Vec3::X * sign, 0.118, 0.13);
            }
        }
        // Ground-hugging gravel/stone foundation drip-edge skirt around the plinth base.
        for sign in [-1., 1.] {
            m.timber(vec3(0., -0.028, sign * 0.515), vec3(1.06, 0.044, 0.056), CONCRETE);
            m.timber(vec3(sign * 0.515, -0.028, 0.), vec3(0.056, 0.044, 1.06), CONCRETE);
        }
        // Corner boards (`nurkkalaudat`), water-table drip trim (`tippalista`), gable bargeboards
        // (`otsalaudat`), veranda railing, and door handle on all Finnish residential styles (0, 1, 2).
        match style {
            0 => {
                for x in [-0.486, 0.486] {
                    for z in [-0.486, 0.486] {
                        m.timber(vec3(x, 0.352, z), vec3(0.030, 0.648, 0.030), CASING);
                    }
                }
                // Horizontal water-table drip trim (`tippalista`) separating plinth from siding.
                for sign in [-1., 1.] {
                    m.timber(vec3(sign * 0.501, 0.034, 0.), vec3(0.026, 0.022, 1.032), CASING);
                    m.timber(vec3(sign * 0.503, 0.047, 0.), vec3(0.030, 0.007, 1.036), ZINC);
                }
                m.timber(vec3(0., 0.034, 0.501), vec3(1.032, 0.022, 0.026), CASING);
                m.timber(vec3(0., 0.047, 0.503), vec3(1.036, 0.007, 0.030), ZINC);
                // Split front drip trim cleanly around the front door stoop opening.
                for (bx, bw) in [(-0.402, 0.228), (0.198, 0.636)] {
                    m.timber(vec3(bx, 0.034, -0.501), vec3(bw, 0.022, 0.026), CASING);
                    m.timber(vec3(bx, 0.047, -0.503), vec3(bw, 0.007, 0.030), ZINC);
                }
                // Crisp sloping white gable bargeboards (`otsalaudat`).
                for end in [-0.544, 0.544] {
                    m.bargeboard(end, 0.662, -0.556, 0.968, 0.0, 0.022, 0.046, CASING);
                    m.bargeboard(end, 0.968, 0.0, 0.662, 0.556, 0.022, 0.046, CASING);
                }
            }
            1 => {
                // Main body corner boards + cross-wing front corner boards.
                for x in [-0.483, 0.483] {
                    for z in [-0.373, 0.489] {
                        m.timber(vec3(x, 0.305, z), vec3(0.028, 0.562, 0.028), CASING);
                    }
                }
                for x in [0.015, 0.387] {
                    m.timber(vec3(x, 0.312, -0.523), vec3(0.026, 0.578, 0.026), CASING);
                }
                // Horizontal water-table drip trim (`tippalista`).
                for sign in [-1., 1.] {
                    m.timber(vec3(sign * 0.494, 0.046, 0.058), vec3(0.024, 0.020, 0.896), CASING);
                    m.timber(vec3(sign * 0.496, 0.058, 0.058), vec3(0.028, 0.006, 0.900), ZINC);
                }
                m.timber(vec3(0., 0.046, 0.499), vec3(1.012, 0.020, 0.024), CASING);
                m.timber(vec3(0., 0.058, 0.501), vec3(1.016, 0.006, 0.028), ZINC);
                m.timber(vec3(-0.398, 0.046, -0.382), vec3(0.200, 0.020, 0.024), CASING);
                m.timber(vec3(-0.398, 0.058, -0.384), vec3(0.204, 0.006, 0.028), ZINC);
                m.timber(vec3(0.201, 0.046, -0.532), vec3(0.412, 0.020, 0.024), CASING);
                m.timber(vec3(0.201, 0.058, -0.534), vec3(0.416, 0.006, 0.028), ZINC);
                // Main gable bargeboards + front cross-gable bargeboards (`otsalaudat`).
                for end in [-0.511, 0.511] {
                    m.bargeboard(end, 0.562, -0.412, 0.972, 0.058, 0.022, 0.046, CASING);
                    m.bargeboard(end, 0.972, 0.058, 0.562, 0.528, 0.022, 0.046, CASING);
                }
                m.bargeboard_z(-0.548, -0.004, 0.602, 0.201, 0.824, 0.022, 0.040, CASING);
                m.bargeboard_z(-0.548, 0.201, 0.824, 0.406, 0.602, 0.022, 0.040, CASING);
            }
            _ => {
                // Hip-roofed brick bungalow: crisp white corner boards + water-table drip trim.
                for x in [-0.488, 0.488] {
                    for z in [-0.488, 0.488] {
                        m.timber(vec3(x, 0.354, z), vec3(0.030, 0.642, 0.030), CASING);
                    }
                }
                for sign in [-1., 1.] {
                    m.timber(vec3(sign * 0.499, 0.046, 0.), vec3(0.024, 0.020, 1.022), CASING);
                    m.timber(vec3(sign * 0.501, 0.058, 0.), vec3(0.028, 0.006, 1.026), ZINC);
                }
                m.timber(vec3(0., 0.046, 0.499), vec3(1.022, 0.020, 0.024), CASING);
                m.timber(vec3(0., 0.058, 0.501), vec3(1.026, 0.006, 0.028), ZINC);
                for (bx, bw) in [(-0.406, 0.210), (0.194, 0.634)] {
                    m.timber(vec3(bx, 0.046, -0.499), vec3(bw, 0.020, 0.024), CASING);
                    m.timber(vec3(bx, 0.058, -0.501), vec3(bw, 0.006, 0.028), ZINC);
                }
            }
        }
        let (latch, height, face) = match style {
            0 => (-0.233, 0.247, -0.526),
            1 => (-0.232, 0.219, -0.42),
            _ => (-0.245, 0.252, -0.54),
        };
        m.timber(vec3(latch, height, face), vec3(0.009, 0.041, 0.009), ZINC);
        m.timber(vec3(latch + 0.009, height + 0.009, face - 0.007), vec3(0.026, 0.009, 0.008), ZINC);
        // Warm exterior porch lantern beside the front door.
        match style {
            0 => m.porch_lantern(-0.305, 0.34, -0.49, -0.528),
            1 => m.porch_lantern(-0.295, 0.305, -0.375, -0.412),
            _ => m.porch_lantern(-0.315, 0.345, -0.49, -0.53),
        }
        if dormer {
            for x in [-0.406, -0.025] {
                m.timber(vec3(x, 0.201, -0.46), vec3(0.014, 0.014, 0.17), CASING);
                for i in 0..5 {
                    m.timber(vec3(x, 0.144, -0.401 - 0.027 * i as f32), vec3(0.009, 0.113, 0.009), CASING);
                }
            }
            m.window(vec3(0.201, 0.307, -0.5255), front, 0.224, 0.217);
            m.crown_molding(vec3(0.201, 0.307, -0.5255), front, 0.224, 0.217);
            m.window(vec3(-0.334, 0.26, -0.375), front, 0.11, 0.168);
            m.crown_molding(vec3(-0.334, 0.26, -0.375), front, 0.11, 0.168);
            m.gutter(-0.512, 0.512, 0.553, 0.532, rear);
            m.gutter(-0.512, 0.006, 0.553, -0.416, -0.375);
            // Ridge-cap trim, snow guards, roof vent pipe, and chimney cap.
            m.timber(vec3(0., 0.992, 0.058), vec3(1.02, 0.012, 0.036), ZINC);
            m.snow_guard(-0.47, 0.47, 0.658, 0.44);
            m.snow_guard(-0.47, -0.03, 0.654, -0.33);
            m.vent_pipe(-0.20, 0.79, 0.91, 0.26, 0.014);
            m.timber(vec3(0.213, 0.994, 0.172), vec3(0.112, 0.008, 0.116), ZINC);
        } else {
            for (x, w) in [(-0.368, 0.118), (0.034, 0.167), (0.304, 0.209)] {
                m.window(vec3(x, y, -0.49), front, w, 0.234);
                m.crown_molding(vec3(x, y, -0.49), front, w, 0.234);
            }
            let (eave, z) = if style == 0 { (0.643, 0.558) } else { (0.669, 0.545) };
            for sign in [-1., 1.] {
                m.gutter(-0.538, 0.538, eave, z * sign, 0.49 * sign);
            }
            if style == 0 {
                m.timber(vec3(0., 0.993, 0.), vec3(1.094, 0.012, 0.072), ZINC);
                for sign in [-1., 1.] {
                    m.snow_guard(-0.50, 0.50, 0.728, sign * 0.46);
                }
                m.vent_pipe(-0.22, 0.84, 0.955, 0.22, 0.015);
                m.timber(vec3(0.24, 0.993, 0.14), vec3(0.132, 0.010, 0.132), ZINC);
            } else {
                m.timber(vec3(0., 0.993, 0.), vec3(0.51, 0.012, 0.056), ZINC);
                for sign in [-1., 1.] {
                    m.snow_guard(-0.41, 0.41, 0.748, sign * 0.45);
                }
                m.vent_pipe(0.14, 0.85, 0.96, 0.22, 0.014);
            }
        }
        // Dark foundation air-vent grates on the exposed concrete plinth.
        let (vy, vz, vx) = if style == 0 { (-0.015, 0.512, 0.512) } else { (0.018, 0.501, 0.501) };
        for sign in [-1., 1.] {
            for x in [-0.28, 0.28] {
                m.timber(vec3(x, vy, sign * vz), vec3(0.068, 0.028, 0.010), DARK);
            }
            for z in [-0.24, 0.24] {
                m.timber(vec3(sign * vx, vy, z), vec3(0.010, 0.028, 0.068), DARK);
            }
        }
        let (x, z, top) = match style {
            0 => (-0.19, -0.603, 0.11),
            1 => (-0.194, -0.575, 0.088),
            _ => (-0.207, -0.614, 0.07),
        };
        for i in [1., 2.] {
            m.timber(vec3(x, top * (0.5 - i / 3.) - 0.04, z - 0.013 * i), vec3(0.22, top + 0.08, 0.034), 32);
        }
        // Porch handrail posts flanking the front concrete steps.
        let wall_z = if dormer { -0.46 } else { -0.51 };
        let post_z = z - 0.032;
        for side in [-1., 1.] {
            let px = x + side * 0.106;
            m.timber(vec3(px, 0.075, post_z), vec3(0.014, 0.23, 0.014), CASING);
            m.rod(vec3(px, 0.185, post_z), vec3(px, 0.235, wall_z), 0.009, 0.009, ZINC);
        }
        // Small roadside mailbox post beside the front yard (clear of the driveway).
        let (mx, mz) = (0.46, -0.66);
        m.timber(vec3(mx, 0.095, mz), vec3(0.016, 0.27, 0.016), TIMBER);
        m.timber(vec3(mx, 0.225, mz - 0.012), vec3(0.044, 0.052, 0.072), ZINC);
        m.timber(vec3(mx + 0.025, 0.238, mz - 0.004), vec3(0.006, 0.022, 0.010), ROOF);
        if style == 0 {
            m.window(vec3(x, 0.37, -0.524), front, 0.077, 0.11);
        }
    } else if style == 5 {
        for floor in 0..3 {
            let y = 0.123 + floor as f32 * 0.259;
            for x in [-0.394, -0.281, 0.015, 0.144, 0.258, 0.392] {
                m.window(vec3(x, y + 0.122, -0.4675), front, 0.075, 0.13);
            }
            for i in 0..7 {
                m.window(vec3(-0.39 + 0.13 * i as f32, y + 0.122, 0.4675), back, 0.073, 0.13);
            }
            for side in [-1., 1.] {
                for z in [-0.235, 0.235] {
                    m.window(vec3(side * 0.485, y + 0.122, z), side * Vec3::X, 0.148, 0.13);
                }
            }
            for x in [-0.34, 0.265] {
                let door = if x < 0. { -0.281 } else { 0.258 };
                m.timber(vec3(door, y + 0.033, -0.471), vec3(0.08, 0.049, 0.007), CASING);
                // Balcony door jambs and header casing.
                for side in [-1., 1.] {
                    m.timber(vec3(door + side * 0.039, y + 0.095, -0.473), vec3(0.008, 0.165, 0.012), CASING);
                }
                m.timber(vec3(door, y + 0.178, -0.473), vec3(0.086, 0.010, 0.012), CASING);
                // Sleek Finnish glazed balcony enclosure (`lasitettu parveke`):
                // crisp white/zinc metal frame + UV-mapped glass enclosure panes above the parapet.
                let y_rail = y + 0.098;
                let y_top = if floor < 2 { y + 0.246 } else { y + 0.238 };
                let gh = y_top - y_rail;
                let y_mid = (y_rail + y_top) * 0.5;
                let z_front = -0.553;
                let z_wall = -0.469;
                let g_depth = z_wall - z_front;
                let z_mid = (z_wall + z_front) * 0.5;
                // Crisp bottom sill rail & top glazing track.
                m.timber(vec3(x, y_rail, z_front), vec3(0.218, 0.009, 0.014), ZINC);
                m.timber(vec3(x, y_top, z_front), vec3(0.218, 0.009, 0.014), CASING);
                for sx in [-0.104, 0.104] {
                    m.timber(vec3(x + sx, y_rail, z_mid), vec3(0.012, 0.009, g_depth), ZINC);
                    m.timber(vec3(x + sx, y_top, z_mid), vec3(0.012, 0.009, g_depth), CASING);
                    // Corner vertical mullions.
                    m.timber(vec3(x + sx, y_mid, z_front), vec3(0.008, gh, 0.010), CASING);
                }
                // Intermediate slim sliding-glass pane mullions across the front.
                for mx in [-0.034, 0.034] {
                    m.timber(vec3(x + mx, y_mid, z_front), vec3(0.005, gh, 0.007), ZINC);
                }
                // Real UV-mapped glazing panes facing -Z (front) and ±X (sides).
                m.textured(
                    vec3(x + 0.100, y_rail + 0.005, z_front - 0.002),
                    vec3(-0.200, 0., 0.),
                    vec3(0., gh - 0.010, 0.),
                    GLASS,
                );
                m.textured(
                    vec3(x - 0.106, y_rail + 0.005, z_front),
                    vec3(0., 0., g_depth),
                    vec3(0., gh - 0.010, 0.),
                    GLASS,
                );
                m.textured(
                    vec3(x + 0.106, y_rail + 0.005, z_wall),
                    vec3(0., 0., -g_depth),
                    vec3(0., gh - 0.010, 0.),
                    GLASS,
                );
                // Balcony flower box with timber planter trough, zinc brackets, and foliage.
                m.timber(vec3(x, y + 0.098, -0.571), vec3(0.136, 0.022, 0.024), TIMBER);
                for bx in [-0.048, 0.048] {
                    m.timber(vec3(x + bx, y + 0.102, -0.560), vec3(0.007, 0.014, 0.010), ZINC);
                }
                m.timber(vec3(x, y + 0.115, -0.571), vec3(0.126, 0.022, 0.022), BUSH);
                for fx in [-0.042, 0., 0.042] {
                    m.oval(vec3(x + fx, y + 0.122, -0.571), vec3(0.024, 0.015, 0.018), BUSH);
                }
            }
        }
        // Ground-floor cantilevered entrance canopy with zinc fascia, support posts, and soffit light.
        m.timber(vec3(0.015, 0.116, -0.542), vec3(0.265, 0.014, 0.155), DARK);
        m.timber(vec3(0.015, 0.125, -0.542), vec3(0.275, 0.007, 0.165), ZINC);
        m.timber(vec3(0.015, 0.106, -0.535), vec3(0.068, 0.008, 0.038), LAMP);
        for sx in [-0.105, 0.135] {
            m.rod(vec3(sx, -0.04, -0.602), vec3(sx, 0.112, -0.602), 0.009, 0.009, ZINC);
            m.rod(vec3(sx, 0.125, -0.595), vec3(sx, 0.168, -0.468), 0.005, 0.005, ZINC);
        }
        for sign in [-1., 1.] {
            m.gutter(-0.499, 0.499, 0.887, sign * 0.488, sign * 0.4675);
        }
        // Roof parapet flashing trim and rooftop elevator/HVAC penthouse box.
        for sign in [-1., 1.] {
            m.timber(vec3(0., 0.946, sign * 0.465), vec3(0.976, 0.018, 0.018), ZINC);
            m.timber(vec3(sign * 0.482, 0.946, 0.), vec3(0.018, 0.018, 0.948), ZINC);
        }
        m.timber(vec3(-0.27, 0.964, -0.08), vec3(0.145, 0.062, 0.185), CONCRETE);
        m.timber(vec3(-0.27, 0.994, -0.08), vec3(0.155, 0.008, 0.195), ZINC);
        m.timber(vec3(-0.27, 0.968, -0.175), vec3(0.085, 0.028, 0.008), DARK);
        m.vent_pipe(0.32, 0.935, 0.985, 0.24, 0.016);
    } else {
        let (y, z, wall) = match style {
            3 => (0.576, 0.526, 0.48),
            4 => (0.701, 0.529, 0.485),
            _ => (0.819, 0.512, 0.4755),
        };
        for sign in [-1., 1.] {
            m.gutter(-0.51, 0.51, y, z * sign, wall * sign);
            if style == 6 {
                for i in -3..=3 {
                    m.timber(vec3(sign * 0.504, 0.508, -0.093 + i as f32 * 0.101), vec3(0.009, 0.19, 0.007), ZINC);
                }
            } else {
                for t in [-0.285, 0., 0.285] {
                    m.window(vec3(0.491 * sign, 0.421, t), Vec3::X * sign, 0.138, 0.133);
                }
            }
        }
        if style == 3 {
            for x in [-0.34, -0.113, 0.113, 0.34] {
                m.window(vec3(x, 0.398, wall), back, 0.091, 0.104);
            }
            // Large X-braced sliding barn doors on the front facade (-Z).
            let dz = -wall - 0.016;
            m.timber(vec3(0., 0.22, dz), vec3(0.46, 0.42, 0.020), TIMBER);
            m.timber(vec3(0., 0.22, dz - 0.011), vec3(0.012, 0.42, 0.008), DARK);
            for side in [-1., 1.] {
                let cx = side * 0.115;
                // Perimeter trim frame for each sliding door leaf.
                for bx in [-0.102, 0.102] {
                    m.timber(vec3(cx + bx, 0.22, dz - 0.012), vec3(0.020, 0.42, 0.010), CASING);
                }
                for by in [0.022, 0.22, 0.418] {
                    m.timber(vec3(cx, by, dz - 0.012), vec3(0.22, 0.020, 0.010), CASING);
                }
                // Crisp X-brace diagonal battens.
                m.rod(vec3(cx - 0.094, 0.032, dz - 0.015), vec3(cx + 0.094, 0.408, dz - 0.015), 0.011, 0.011, CASING);
                m.rod(vec3(cx + 0.094, 0.032, dz - 0.015), vec3(cx - 0.094, 0.408, dz - 0.015), 0.011, 0.011, CASING);
                // Roller hanger straps up to the steel track.
                for rx in [-0.07, 0.07] {
                    m.timber(vec3(cx + rx, 0.435, dz - 0.016), vec3(0.016, 0.048, 0.012), ZINC);
                }
            }
            // Overhead steel door rail with mounting brackets.
            m.timber(vec3(0., 0.456, dz - 0.020), vec3(0.84, 0.018, 0.022), ZINC);
            for bx in [-0.38, -0.19, 0., 0.19, 0.38] {
                m.timber(vec3(bx, 0.456, dz + 0.002), vec3(0.014, 0.028, 0.038), ZINC);
            }
            // Upper gable hayloft hatch + projecting hoist beam.
            m.timber(vec3(0., 0.685, dz + 0.004), vec3(0.165, 0.155, 0.018), DARK);
            for side in [-1., 1.] {
                m.timber(vec3(side * 0.088, 0.685, dz - 0.004), vec3(0.018, 0.175, 0.014), CASING);
                m.timber(vec3(side * 0.040, 0.685, dz - 0.002), vec3(0.068, 0.140, 0.010), TIMBER);
            }
            for hy in [0.605, 0.765] {
                m.timber(vec3(0., hy, dz - 0.004), vec3(0.194, 0.018, 0.014), CASING);
            }
            m.timber(vec3(0., 0.802, -wall - 0.085), vec3(0.030, 0.032, 0.19), TIMBER);
            m.rod(vec3(0., 0.790, -wall - 0.155), vec3(0., 0.735, -wall - 0.155), 0.009, 0.009, ZINC);
            m.timber(vec3(0., 0.728, -wall - 0.155), vec3(0.024, 0.026, 0.014), ZINC);
        }
        // Rooftop HVAC units, vent stacks, and entrance bollards for works & shop buildings.
        if style == 4 {
            m.hvac_unit(-0.25, 0.72, 0.38, vec3(0.16, 0.13, 0.13));
            m.hvac_unit(0.24, 0.72, 0.38, vec3(0.14, 0.12, 0.12));
            m.vent_pipe(-0.34, 0.72, 0.90, 0.26, 0.016);
            m.vent_pipe(0.34, 0.72, 0.89, 0.26, 0.015);
            for x in [-0.38, -0.18, 0.18, 0.38] {
                m.rod(vec3(x, -0.04, -0.575), vec3(x, 0.125, -0.575), 0.014, 0.013, ZINC);
            }
        } else if style == 6 {
            m.hvac_unit(-0.24, 0.87, -0.24, vec3(0.18, 0.085, 0.15));
            m.hvac_unit(0.22, 0.87, -0.22, vec3(0.15, 0.075, 0.14));
            m.vent_pipe(0.02, 0.87, 0.975, -0.26, 0.016);
            m.vent_pipe(-0.34, 0.87, 0.97, 0.32, 0.015);
            for x in [-0.36, -0.16, 0.04, 0.24, 0.40] {
                m.rod(vec3(x, -0.04, -0.58), vec3(x, 0.13, -0.58), 0.013, 0.012, ZINC);
            }
        }
    }
}

fn rowan(m: &mut Maker) {
    let trunk = |y| vec3(0.033 * y, y, -0.042 * y);
    m.rod(trunk(-0.08), trunk(0.86), 0.029, 0.004, 36);
    for i in 0..12 {
        let f = i as f32 / 12.;
        let (s, c) = (i as f32 * 2.4).sin_cos();
        let radial = vec3(c, 0., s);
        let fork = trunk(0.223 + 0.534 * f);
        let knot = fork + radial * (0.196 - 0.122 * f) + Vec3::Y * 0.129;
        m.rod(fork, knot, 0.011, 0.004, 36);
        for j in -2..=2 {
            let angle = j as f32 * 0.57;
            let (s, c) = (i as f32 * 2.4 + angle).sin_cos();
            let span = vec3(c, 0., s) * (0.35 - 0.118 * f * f);
            let limb = span + Vec3::Y * (0.069 + angle * 0.097);
            for fan in [vec3(-s, 0., c) * 0.32, Vec3::Y * 0.195] {
                m.textured(knot - fan * 0.5, limb, fan, LEAVES);
            }
        }
    }
}

/// Tapered galvanized Nordic streetlamp (~7.4 m tall) with curved cantilever arm toward -Z.
fn lamp_post(m: &mut Maker) {
    m.rod(vec3(0., -0.45, 0.), vec3(0., 0.58, 0.), 0.145, 0.115, ZINC);
    m.rod(vec3(0., 0.58, 0.), vec3(0., 3.85, 0.), 0.095, 0.074, ZINC);
    m.rod(vec3(0., 3.85, 0.), vec3(0., 6.72, 0.), 0.074, 0.052, ZINC);
    // Curved cantilever arm reaching toward the carriageway (-Z).
    let arm = [
        vec3(0., 6.62, 0.),
        vec3(0., 7.08, -0.28),
        vec3(0., 7.34, -0.78),
        vec3(0., 7.37, -1.38),
        vec3(0., 7.34, -1.78),
    ];
    for pair in arm.windows(2) {
        m.rod(pair[0], pair[1], 0.044, 0.036, ZINC);
    }
    // Luminaire hood and warm glowing lens underneath.
    m.timber(vec3(0., 7.36, -1.82), vec3(0.36, 0.11, 0.68), ZINC);
    m.timber(vec3(0., 7.30, -1.84), vec3(0.28, 0.04, 0.52), LAMP);
}

/// Compact Nordic hatchback/wagon (~4.36 m long × 1.84 m wide × 1.56 m tall), nose toward -Z.
fn car(m: &mut Maker) {
    // Sculpted lower body silhouette extruded across X.
    let lower = [
        (-2.14, 0.28),
        (-2.06, 0.64),
        (-1.82, 0.80),
        (-1.02, 0.90),
        (1.88, 0.92),
        (2.12, 0.78),
        (2.16, 0.36),
        (1.98, 0.25),
        (-2.00, 0.24),
    ];
    m.extrude_x(&lower, -0.89, 0.89, CAR_BODY);

    // Subtle dark rocker sills, front bumper grille, and rear diffuser trim.
    m.timber(vec3(0., 0.29, 0.), vec3(1.82, 0.12, 3.92), DARK);
    m.timber(vec3(0., 0.44, -2.14), vec3(1.18, 0.22, 0.08), DARK);
    m.timber(vec3(0., 0.36, 2.15), vec3(1.42, 0.14, 0.08), DARK);
    // Small headlight housings at front corners.
    for side in [-1., 1.] {
        m.timber(vec3(side * 0.64, 0.67, -2.11), vec3(0.30, 0.12, 0.07), LAMP);
    }

    // Tapered cabin greenhouse (tumblehome from ±0.85 at beltline to ±0.69 at roof).
    m.frustum_x([(-1.04, 0.88), (1.92, 0.90)], [(-0.34, 1.46), (1.56, 1.46)], 0.85, 0.69, CAR_BODY);

    // Recessed tinted glass windows with proper [0, 1] UVs.
    // Front windshield (sloped from z=-1.02, y=0.91 up to z=-0.36, y=1.44).
    let fw_bl = vec3(0.71, 0.94, -1.00);
    let fw_u = vec3(-1.42, 0., 0.);
    let fw_v = vec3(0., 0.47, 0.61);
    m.textured(fw_bl, fw_u, fw_v, GLASS);
    // Rear hatch glass (sloped from z=1.90, y=0.94 up to z=1.56, y=1.44).
    let rw_bl = vec3(-0.67, 0.96, 1.88);
    let rw_u = vec3(1.34, 0., 0.);
    let rw_v = vec3(0., 0.45, -0.32);
    m.textured(rw_bl, rw_u, rw_v, GLASS);
    // Side windows split into front/rear panes by the B-pillar.
    for side in [-1., 1.] {
        let xb = side * 0.842;
        let xt = side * 0.698;
        if side < 0. {
            m.textured(vec3(xb, 0.96, -0.82), vec3(0., 0., 1.00), vec3(xt - xb, 0.43, 0.40), GLASS);
            m.textured(vec3(xb, 0.96, 0.30), vec3(0., 0., 1.32), vec3(xt - xb, 0.43, 0.05), GLASS);
        } else {
            m.textured(vec3(xb, 0.96, 0.18), vec3(0., 0., -1.00), vec3(xt - xb, 0.43, -0.40), GLASS);
            m.textured(vec3(xb, 0.96, 1.62), vec3(0., 0., -1.32), vec3(xt - xb, 0.43, -0.05), GLASS);
        }
        // Wing mirrors near A-pillar.
        m.timber(vec3(side * 0.92, 0.94, -0.68), vec3(0.14, 0.09, 0.18), CAR_BODY);
        // Roof rack rails and standoffs.
        let rx = side * 0.56;
        m.rod(vec3(rx, 1.52, -0.26), vec3(rx, 1.52, 1.48), 0.022, 0.022, ZINC);
        for rz in [-0.20, 0.62, 1.42] {
            m.timber(vec3(rx, 1.48, rz), vec3(0.04, 0.07, 0.08), ZINC);
        }
    }

    // 4 wheels resting at y = 0.0 (radius 0.33 m) with alloy rim hubs.
    for z in [-1.32, 1.32] {
        for side in [-1., 1.] {
            let x_in = side * 0.66;
            let x_out = side * 0.90;
            m.rod(vec3(x_in, 0.33, z), vec3(x_out, 0.33, z), 0.33, 0.33, DARK);
            m.rod(vec3(x_out - side * 0.01, 0.33, z), vec3(x_out + side * 0.015, 0.33, z), 0.21, 0.19, ZINC);
        }
    }
}

/// 8-sided wrapped cylindrical silage/hay bale resting on its side (~1.32 m long × 1.28 m Ø).
fn hay_bale(m: &mut Maker) {
    let r_mid = 0.64;
    let r_end = 0.58;
    let y = 0.60;
    m.rod(vec3(0., y, -0.66), vec3(0., y, -0.54), r_end, r_mid, BALE);
    m.rod(vec3(0., y, -0.54), vec3(0., y, 0.54), r_mid, r_mid, BALE);
    m.rod(vec3(0., y, 0.54), vec3(0., y, 0.66), r_mid, r_end, BALE);
}

/// Weathered timber riverside pier (~10 m long × 2.5 m wide) with mooring bollards and moored rowboat.
fn dock(m: &mut Maker) {
    // Vertical pilings extending well below waterline (-2.6 m) so banks never expose gaps.
    for (i, z) in [-0.8, -3.0, -5.2, -7.4, -9.2].into_iter().enumerate() {
        let top = if i == 4 { 1.18 } else { 0.80 };
        for side in [-1., 1.] {
            m.rod(vec3(side * 1.05, -2.6, z), vec3(side * 1.05, top, z), 0.125, 0.115, TIMBER);
        }
    }
    // Longitudinal support beams under the deck.
    for side in [-1., 1.] {
        m.timber(vec3(side * 0.92, 0.65, -4.5), vec3(0.18, 0.20, 10.2), TIMBER);
    }
    // Spaced transverse deck planks.
    let mut z = 0.48;
    while z >= -9.45 {
        m.timber(vec3(0., 0.79, z), vec3(2.48, 0.08, 0.26), TIMBER);
        z -= 0.31;
    }
    // Side edge kerbs and zinc mooring bollards.
    for side in [-1., 1.] {
        m.timber(vec3(side * 1.16, 0.86, -4.6), vec3(0.14, 0.08, 9.6), TIMBER);
        for z_b in [-4.2, -8.6] {
            m.rod(vec3(side * 1.04, 0.83, z_b), vec3(side * 1.04, 1.12, z_b), 0.055, 0.055, ZINC);
            m.rod(vec3(side * 1.04, 1.09, z_b), vec3(side * 1.04, 1.15, z_b), 0.082, 0.068, ZINC);
        }
    }
    // Small moored wooden Nordic rowboat floating alongside (+X side).
    let bx = 2.45;
    let bz = -6.2;
    let secs = [(-2.05, 0.12, 0.16), (-1.25, 0.56, 0.46), (0.0, 0.72, 0.54), (1.25, 0.56, 0.46), (2.05, 0.12, 0.16)];
    let hull_pt = |z_off: f32, w: f32, d: f32, t: f32| {
        let lift = (z_off / 2.05).powi(2) * 0.22;
        vec3(bx + w * t, -0.18 + lift + (1. - (1. - t.abs()).powi(2)) * d, bz + z_off)
    };
    for pair in secs.windows(2) {
        let (z0, w0, d0) = pair[0];
        let (z1, w1, d1) = pair[1];
        for s in [-1., 1.] {
            let p00 = hull_pt(z0, w0, d0, 0.);
            let p01 = hull_pt(z0, w0, d0, s);
            let p11 = hull_pt(z1, w1, d1, s);
            let p10 = hull_pt(z1, w1, d1, 0.);
            if s > 0. {
                m.quad(p00, p01, p11, p10, TIMBER);
                m.quad(p10, p11, p01, p00, TIMBER);
            } else {
                m.quad(p01, p00, p10, p11, TIMBER);
                m.quad(p11, p10, p00, p01, TIMBER);
            }
        }
    }
    // Thwart bench seats inside the rowboat.
    for dz in [-0.75, 0.75] {
        m.timber(vec3(bx, 0.24, bz + dz), vec3(1.16, 0.06, 0.28), TIMBER);
    }
    // Mooring rope from bow to dock bollard.
    m.rod(vec3(bx, 0.40, bz - 2.0), vec3(1.04, 1.02, -8.6), 0.018, 0.018, ZINC);
}

/// Covered Finnish birch firewood rack / yard shed (~2.9 m wide × 1.3 m deep × 1.85 m tall).
fn woodpile(m: &mut Maker) {
    // Grounded corner posts (slightly below y=0 for sloped yards) and dry deck skids.
    for x in [-1.32, 1.32] {
        m.rod(vec3(x, -0.25, -0.46), vec3(x, 1.76, -0.46), 0.055, 0.055, TIMBER);
        m.rod(vec3(x, -0.25, 0.46), vec3(x, 1.48, 0.46), 0.055, 0.055, TIMBER);
        // Side cross-rails keeping the stacked wood in place.
        for y in [0.42, 0.88, 1.32] {
            m.timber(vec3(x, y, 0.), vec3(0.05, 0.08, 0.96), TIMBER);
        }
    }
    for z in [-0.36, 0.36] {
        m.timber(vec3(0., 0.09, z), vec3(2.74, 0.10, 0.10), TIMBER);
    }
    // Stacked firewood logs with slight natural depth jitter.
    let cols = 15;
    let rows = 9;
    for r in 0..rows {
        let y = 0.21 + r as f32 * 0.145;
        let stagger = if r % 2 == 1 { 0.08 } else { 0. };
        for c in 0..cols {
            let x = -1.16 + c as f32 * 0.165 + stagger;
            if x > 1.22 {
                continue;
            }
            let h = ((r * 31 + c * 17) % 11) as f32 / 11.;
            let rad = 0.062 + 0.014 * h;
            let shift = (h - 0.5) * 0.08;
            m.rod(vec3(x, y, -0.42 + shift), vec3(x, y, 0.42 + shift), rad, rad * 0.96, TIMBER);
        }
    }
    // Sloped corrugated metal roof overhanging the logs, with front zinc fascia.
    let rf = [(-0.68, 1.82), (-0.68, 1.88), (0.68, 1.54), (0.68, 1.48)];
    m.extrude_x(&rf, -1.52, 1.52, ROOF);
    m.timber(vec3(0., 1.83, -0.68), vec3(3.04, 0.07, 0.025), ZINC);
}

/// Nordic cab-over box truck (~7.8 m long × 2.4 m wide × 3.4 m tall), nose toward -Z.
fn truck(m: &mut Maker) {
    // Twin dark steel chassis rails running full length under cab and cargo box.
    for side in [-1., 1.] {
        m.timber(vec3(side * 0.46, 0.72, 0.05), vec3(0.18, 0.22, 7.35), DARK);
    }
    // Front and rear heavy bumpers.
    m.timber(vec3(0., 0.62, -3.76), vec3(2.38, 0.34, 0.22), DARK);
    m.timber(vec3(0., 0.64, 3.84), vec3(2.36, 0.22, 0.16), ZINC);
    // Side underride guard rails between front and rear axles.
    for side in [-1., 1.] {
        m.timber(vec3(side * 1.16, 0.64, -0.25), vec3(0.06, 0.14, 2.35), ZINC);
        m.timber(vec3(side * 1.16, 0.88, -0.25), vec3(0.06, 0.12, 2.35), ZINC);
        // Rear mudflaps / wheel arch guards.
        m.timber(vec3(side * 1.02, 0.82, 3.42), vec3(0.46, 0.48, 0.05), DARK);
    }

    // Cab-over cab (z = -3.82..-1.76, y = 0.78..2.86).
    let cab = [(-3.80, 0.78), (-3.80, 1.72), (-3.66, 2.66), (-3.36, 2.86), (-1.76, 2.86), (-1.76, 0.78)];
    m.extrude_x(&cab, -1.18, 1.18, CAR_BODY);
    // Subtle front radiator grille, headlight housings, and roof air deflector.
    m.timber(vec3(0., 1.24, -3.81), vec3(1.56, 0.62, 0.06), DARK);
    for gy in [1.06, 1.24, 1.42] {
        m.timber(vec3(0., gy, -3.845), vec3(1.48, 0.05, 0.03), ZINC);
    }
    for side in [-1., 1.] {
        m.timber(vec3(side * 0.90, 0.92, -3.82), vec3(0.36, 0.18, 0.07), LAMP);
        m.timber(vec3(side * 0.90, 0.78, 3.88), vec3(0.34, 0.16, 0.07), LAMP);
        // Wing mirrors on tubular steel brackets.
        m.rod(vec3(side * 1.18, 2.28, -3.26), vec3(side * 1.38, 2.28, -3.26), 0.025, 0.025, DARK);
        m.rod(vec3(side * 1.18, 1.78, -3.26), vec3(side * 1.38, 1.78, -3.26), 0.025, 0.025, DARK);
        m.timber(vec3(side * 1.38, 2.02, -3.26), vec3(0.08, 0.56, 0.22), DARK);
    }
    // Aerodynamic roof spoiler fairing transitioning to cargo box height.
    let spoiler = [(-3.16, 2.86), (-2.04, 3.44), (-1.78, 3.44), (-1.78, 2.86)];
    m.extrude_x(&spoiler, -1.04, 1.04, CAR_BODY);

    // Front panoramic windshield and side cab windows with proper [0, 1] UVs.
    m.textured(vec3(1.02, 1.74, -3.79), vec3(-2.04, 0., 0.), vec3(0., 0.80, 0.13), GLASS);
    for side in [-1., 1.] {
        let sx = side * 1.19;
        if side < 0. {
            m.textured(vec3(sx, 1.74, -3.52), vec3(0., 0., 1.18), vec3(0., 0.76, 0.), GLASS);
        } else {
            m.textured(vec3(sx, 1.74, -2.34), vec3(0., 0., -1.18), vec3(0., 0.76, 0.), GLASS);
        }
    }

    // Timber cargo box (z = -1.52..3.82, y = 0.96..3.48) framed with galvanized zinc trim.
    m.timber(vec3(0., 2.22, 1.15), vec3(2.42, 2.48, 5.34), TIMBER);
    // Roof cap & vertical/horizontal zinc edge rails.
    m.timber(vec3(0., 3.49, 1.15), vec3(2.48, 0.08, 5.40), ZINC);
    m.timber(vec3(0., 0.96, 1.15), vec3(2.48, 0.10, 5.40), ZINC);
    for side in [-1., 1.] {
        for rz in [-1.50, 3.80] {
            m.timber(vec3(side * 1.21, 2.22, rz), vec3(0.08, 2.52, 0.09), ZINC);
        }
        // Subtle vertical stiffening ribs along the box sides.
        for rz in [-0.45, 0.62, 1.68, 2.75] {
            m.timber(vec3(side * 1.22, 2.22, rz), vec3(0.04, 2.38, 0.06), ZINC);
        }
    }
    // Rear double cargo door seam & lock bars.
    m.timber(vec3(0., 2.22, 3.84), vec3(0.05, 2.42, 0.04), DARK);
    for side in [-1., 1.] {
        m.rod(vec3(side * 0.28, 1.12, 3.86), vec3(side * 0.28, 3.30, 3.86), 0.024, 0.024, ZINC);
    }

    // 6 wheels resting at y = 0.0 (radius 0.50 m) with galvanized rims.
    for (z, half_w, width) in [(-2.72, 1.00, 0.30), (1.68, 0.92, 0.44), (2.82, 0.92, 0.44)] {
        for side in [-1., 1.] {
            let x_in = side * (half_w - width * 0.5);
            let x_out = side * (half_w + width * 0.5);
            m.rod(vec3(x_in, 0.50, z), vec3(x_out, 0.50, z), 0.50, 0.50, DARK);
            m.rod(vec3(x_out - side * 0.02, 0.50, z), vec3(x_out + side * 0.02, 0.50, z), 0.28, 0.26, ZINC);
        }
    }
}

/// Sleek Nordic motorboat / fishing boat (~6.5 m long × 2.3 m beam), bow toward -Z, waterline y = 0.0.
fn boat(m: &mut Maker) {
    let secs = [
        (-3.20, 0.05, 0.26, 1.08),
        (-2.30, 0.66, -0.18, 0.96),
        (-1.10, 1.04, -0.38, 0.84),
        (0.75, 1.14, -0.40, 0.78),
        (3.08, 0.96, -0.26, 0.74),
    ];
    let pt = |z: f32, w: f32, keel: f32, gunwale: f32, t: f32| {
        let a = t.abs();
        let y = keel + (gunwale - keel) * (0.28 * a + 0.72 * a * a);
        vec3(w * t, y, z)
    };
    let steps = [-1.0_f32, -0.6, -0.25, 0.0, 0.25, 0.6, 1.0];
    for pair in secs.windows(2) {
        let (z0, w0, k0, g0) = pair[0];
        let (z1, w1, k1, g1) = pair[1];
        for s_pair in steps.windows(2) {
            let (t0, t1) = (s_pair[0], s_pair[1]);
            let p00 = pt(z0, w0, k0, g0, t0);
            let p01 = pt(z0, w0, k0, g0, t1);
            let p11 = pt(z1, w1, k1, g1, t1);
            let p10 = pt(z1, w1, k1, g1, t0);
            m.quad(p00, p10, p11, p01, BOAT_HULL);
        }
        // Deck cap across foredeck and side gunwales.
        let gl0 = pt(z0, w0, k0, g0, -1.0);
        let gr0 = pt(z0, w0, k0, g0, 1.0);
        let gl1 = pt(z1, w1, k1, g1, -1.0);
        let gr1 = pt(z1, w1, k1, g1, 1.0);
        let deck_mat = if z0 < -1.15 { CASING } else { TIMBER };
        if z0 < -1.15 {
            m.quad(gl0, gl1, gr1, gr0, deck_mat);
        } else {
            // Low recessed cockpit sole.
            let f0 = vec3(-w0 * 0.84, 0.22, z0);
            let f1 = vec3(w0 * 0.84, 0.22, z0);
            let f2 = vec3(w1 * 0.84, 0.22, z1);
            let f3 = vec3(-w1 * 0.84, 0.22, z1);
            m.quad(f0, f3, f2, f1, deck_mat);
        }
        // Dark rub-rail along port and starboard gunwales.
        m.rod(gl0, gl1, 0.045, 0.045, DARK);
        m.rod(gr0, gr1, 0.045, 0.045, DARK);
    }
    // Transom closing the stern at z = 3.08.
    let (zt, wt, kt, gt) = secs[4];
    for s_pair in steps.windows(2) {
        let (t0, t1) = (s_pair[0], s_pair[1]);
        let bot0 = pt(zt, wt, kt, gt, t0);
        let bot1 = pt(zt, wt, kt, gt, t1);
        let top0 = vec3(wt * t0, gt, zt);
        let top1 = vec3(wt * t1, gt, zt);
        m.quad(bot0, bot1, top1, top0, BOAT_HULL);
    }

    // White wheelhouse cabin with sloped forward windshield and side windows.
    let cabin = [(-1.26, 0.68), (-1.26, 1.18), (-0.88, 1.72), (0.56, 1.72), (0.62, 0.68)];
    m.extrude_x(&cabin, -0.78, 0.78, CASING);
    // Overhanging roof brow & zinc grab rails.
    m.timber(vec3(0., 1.76, -0.18), vec3(1.66, 0.09, 1.62), CASING);
    for side in [-1., 1.] {
        m.rod(vec3(side * 0.66, 1.88, -0.82), vec3(side * 0.66, 1.88, 0.48), 0.022, 0.022, ZINC);
    }
    // Windshield and side cabin glass.
    m.textured(vec3(0.68, 1.22, -1.23), vec3(-1.36, 0., 0.), vec3(0., 0.45, 0.34), GLASS);
    for side in [-1., 1.] {
        let gx = side * 0.79;
        if side < 0. {
            m.textured(vec3(gx, 1.20, -0.86), vec3(0., 0., 1.26), vec3(0., 0.44, 0.), GLASS);
        } else {
            m.textured(vec3(gx, 1.20, 0.40), vec3(0., 0., -1.26), vec3(0., 0.44, 0.), GLASS);
        }
    }
    // Aft deck bench seat and bow pulpit rail.
    m.timber(vec3(0., 0.56, 2.38), vec3(1.62, 0.14, 0.42), TIMBER);
    for side in [-1., 1.] {
        m.rod(vec3(side * 0.24, 1.08, -2.92), vec3(side * 0.62, 1.18, -1.58), 0.022, 0.022, ZINC);
    }
    // Navigation mast and masthead beacon light.
    m.rod(vec3(0., 1.78, -0.22), vec3(0., 2.86, -0.10), 0.036, 0.024, ZINC);
    m.rod(vec3(-0.34, 2.60, -0.13), vec3(0.34, 2.60, -0.13), 0.018, 0.018, ZINC);
    m.oval(vec3(0., 2.90, -0.10), vec3(0.075, 0.085, 0.075), LAMP);

    // Outboard motor mounted on the stern transom.
    m.timber(vec3(0., 0.78, 3.30), vec3(0.42, 0.54, 0.46), DARK);
    m.rod(vec3(0., 0.52, 3.24), vec3(0., -0.52, 3.24), 0.095, 0.065, DARK);
    m.timber(vec3(0., -0.46, 3.30), vec3(0.16, 0.05, 0.34), ZINC);
}

/// Tall creosote timber utility pole (~10.5 m tall) with double crossarms, insulators, and transformer.
fn power_pole(m: &mut Maker) {
    m.rod(vec3(0., -0.80, 0.), vec3(0., 10.45, 0.), 0.175, 0.115, TIMBER);
    // Double galvanized crossarms with diagonal V-braces and ceramic pin insulators.
    for (y, span, ins_xs) in [(9.72, 3.70, [-1.62, 0.0, 1.62].as_slice()), (8.88, 3.10, [-1.32, 1.32].as_slice())] {
        m.timber(vec3(0., y, 0.18), vec3(span, 0.12, 0.12), ZINC);
        for side in [-1., 1.] {
            m.rod(vec3(0., y - 0.56, 0.15), vec3(side * span * 0.24, y - 0.04, 0.18), 0.022, 0.022, ZINC);
        }
        for &ix in ins_xs {
            m.rod(vec3(ix, y + 0.06, 0.18), vec3(ix, y + 0.30, 0.18), 0.070, 0.048, CASING);
            m.rod(vec3(ix, y + 0.16, 0.18), vec3(ix, y + 0.20, 0.18), 0.092, 0.092, CASING);
        }
    }
    // Cylindrical galvanized transformer drum mounted below the crossarms.
    m.rod(vec3(0., 7.28, -0.36), vec3(0., 8.26, -0.36), 0.30, 0.30, ZINC);
    m.rod(vec3(0., 8.26, -0.36), vec3(0., 8.33, -0.36), 0.32, 0.28, ZINC);
    for by in [7.48, 8.06] {
        m.timber(vec3(0., by, -0.14), vec3(0.16, 0.09, 0.28), ZINC);
    }
    for bx in [-0.14, 0.14] {
        m.rod(vec3(bx, 8.32, -0.36), vec3(bx, 8.58, -0.36), 0.045, 0.036, CASING);
    }
}

/// Traditional Nordic split-rail / yard timber fence section (~7.5 m wide × 1.1 m tall).
fn fence(m: &mut Maker) {
    for px in [-3.6, -1.2, 1.2, 3.6] {
        m.rod(vec3(px, -0.45, 0.), vec3(px, 1.12, 0.), 0.068, 0.062, TIMBER);
    }
    for ry in [0.34, 0.66, 0.98] {
        m.timber(vec3(0., ry, 0.065), vec3(7.46, 0.095, 0.042), TIMBER);
    }
}

/// Airfield galvanized mast (~6.5 m tall) with tapered segmented windsock cone extending along +Z.
fn windsock(m: &mut Maker) {
    // Concrete footing pad and bolted steel flange plate.
    m.rod(vec3(0., -0.35, 0.), vec3(0., 0.07, 0.), 0.46, 0.42, CONCRETE);
    m.rod(vec3(0., 0.07, 0.), vec3(0., 0.14, 0.), 0.22, 0.20, ZINC);
    // Tapered galvanized mast.
    m.rod(vec3(0., 0.10, 0.), vec3(0., 6.38, 0.), 0.095, 0.056, ZINC);
    // Swivel yoke extending slightly toward +Z to mount the ring at z = 0.08.
    m.rod(vec3(0., 6.34, 0.), vec3(0., 6.34, 0.08), 0.040, 0.036, ZINC);
    // Rigid hoop ring at mouth of windsock cone.
    const SEGS: usize = 10;
    let ring_pt = |i: usize, z: f32, y_c: f32, r: f32| {
        let (s, c) = (i as f32 * std::f32::consts::TAU / SEGS as f32).sin_cos();
        vec3(c * r, y_c + s * r, z)
    };
    for i in 0..SEGS {
        m.rod(ring_pt(i, 0.08, 6.34, 0.34), ring_pt(i + 1, 0.08, 6.34, 0.34), 0.016, 0.016, ZINC);
    }
    // Tapered segmented fabric windsock cone extending along +Z from z = 0.08 (waves in model.wgsl).
    let stations = [
        (0.08, 6.34, 0.33),
        (0.56, 6.31, 0.295),
        (1.04, 6.26, 0.260),
        (1.52, 6.19, 0.225),
        (2.00, 6.11, 0.190),
        (2.48, 6.02, 0.155),
    ];
    for pair in stations.windows(2) {
        let (z0, y0, r0) = pair[0];
        let (z1, y1, r1) = pair[1];
        for i in 0..SEGS {
            let a = ring_pt(i, z0, y0, r0);
            let b = ring_pt(i + 1, z0, y0, r0);
            let c = ring_pt(i + 1, z1, y1, r1);
            let d = ring_pt(i, z1, y1, r1);
            m.quad(a, b, c, d, SOCK);
            m.quad(d, c, b, a, SOCK);
        }
    }
}

/// Authentic Finnish 1-story terraced rowhouse (`rivitalo`), divided into 5 distinct apartment units
/// along `X` (unit width `0.20`). Footprint `X, Z in [-0.5, 0.5]`, `Y in [0, 1]`, street toward `-Z`.
/// All vertices stay strictly inside `[-0.999, 0.999]` for packed `i16` precision at `scale = 1.`.
fn rivitalo(m: &mut Maker) {
    let front = Vec3::NEG_Z;
    let back = Vec3::Z;
    let wall_half_x = 0.494;
    let wall_half_z = 0.445;
    let eave_wall_y = 0.640;
    let ridge_y = 0.935;

    // 1. Grounded concrete plinth (`sokkeli`) with slight drip-edge overhang and white water-table trim.
    m.timber(vec3(0., 0.008, 0.), vec3(wall_half_x * 2. + 0.016, 0.174, wall_half_z * 2. + 0.018), CONCRETE);
    m.timber(vec3(0., -0.056, 0.), vec3(wall_half_x * 2. + 0.044, 0.048, wall_half_z * 2. + 0.044), CONCRETE);
    for sign in [-1., 1.] {
        // Horizontal white water-table drip trim (`tippalista`) + zinc flashing.
        m.timber(vec3(0., 0.098, sign * (wall_half_z + 0.009)), vec3(wall_half_x * 2. + 0.028, 0.016, 0.018), CASING);
        m.timber(vec3(0., 0.109, sign * (wall_half_z + 0.011)), vec3(wall_half_x * 2. + 0.032, 0.006, 0.022), ZINC);
        m.timber(vec3(sign * (wall_half_x + 0.009), 0.098, 0.), vec3(0.018, 0.016, wall_half_z * 2. + 0.028), CASING);
        m.timber(vec3(sign * (wall_half_x + 0.011), 0.109, 0.), vec3(0.022, 0.006, wall_half_z * 2. + 0.032), ZINC);
        // Foundation air-vent grates.
        for u in 0..5 {
            let ux = -0.40 + u as f32 * 0.20;
            m.timber(vec3(ux, 0.042, sign * (wall_half_z + 0.012)), vec3(0.034, 0.022, 0.008), DARK);
        }
    }

    // 2. Vertical Finnish weatherboard main walls (material 40) + gable triangles up to ridge.
    let wall_profile = [
        (-wall_half_z, 0.095),
        (-wall_half_z, eave_wall_y),
        (0., ridge_y),
        (wall_half_z, eave_wall_y),
        (wall_half_z, 0.095),
    ];
    m.extrude_x(&wall_profile, -wall_half_x, wall_half_x, 40);

    // Crisp white corner boards (`nurkkalaudat`) and unit-partition pilaster strips.
    for x in [-wall_half_x + 0.004, wall_half_x - 0.004] {
        for z in [-wall_half_z + 0.004, wall_half_z - 0.004] {
            m.timber(vec3(x, (0.095 + eave_wall_y) * 0.5, z), vec3(0.020, eave_wall_y - 0.095, 0.020), CASING);
        }
    }
    for div_x in [-0.30, -0.10, 0.10, 0.30] {
        for sign in [-1., 1.] {
            m.timber(
                vec3(div_x, (0.095 + eave_wall_y) * 0.5, sign * (wall_half_z + 0.004)),
                vec3(0.010, eave_wall_y - 0.095, 0.010),
                CASING,
            );
        }
    }

    // 3. Low-pitched dark standing-seam gable roof (`ROOF`) with deep overhanging eaves.
    let roof_half_x = 0.535;
    let roof_half_z = 0.555;
    let roof_eave_y = 0.618;
    let roof_peak_y = 0.942;
    let roof_thick = 0.030;
    let roof_left = [
        (-roof_half_z, roof_eave_y),
        (-roof_half_z, roof_eave_y + roof_thick),
        (0., roof_peak_y + roof_thick),
        (0., roof_peak_y),
    ];
    let roof_right = [
        (0., roof_peak_y),
        (0., roof_peak_y + roof_thick),
        (roof_half_z, roof_eave_y + roof_thick),
        (roof_half_z, roof_eave_y),
    ];
    m.extrude_x(&roof_left, -roof_half_x, roof_half_x, ROOF);
    m.extrude_x(&roof_right, -roof_half_x, roof_half_x, ROOF);

    // Zinc ridge cap, crisp white fascia boards (`otsalaudat`), and sloped white gable bargeboards.
    m.timber(vec3(0., roof_peak_y + roof_thick + 0.008, 0.), vec3(roof_half_x * 2. + 0.012, 0.016, 0.044), ZINC);
    for sign in [-1., 1.] {
        m.timber(
            vec3(0., roof_eave_y + 0.008, sign * (roof_half_z + 0.006)),
            vec3(roof_half_x * 2. + 0.008, 0.044, 0.016),
            CASING,
        );
        m.gutter(-roof_half_x, roof_half_x, roof_eave_y - 0.012, sign * (roof_half_z + 0.014), sign * wall_half_z);
        // Double-rail roof snow-guards (`lumieste`) sitting cleanly along the lower slope.
        let sg_z = 0.43;
        let sg_t = 1. - sg_z / roof_half_z;
        let sg_y = roof_eave_y + roof_thick + (roof_peak_y - roof_eave_y) * sg_t;
        m.snow_guard(-roof_half_x + 0.04, roof_half_x - 0.04, sg_y, sign * sg_z);
    }
    // Center downspouts for long 5-unit eaves.
    for sign in [-1., 1.] {
        let pipe_z = sign * (wall_half_z + 0.010);
        m.rod(
            vec3(0., roof_eave_y - 0.012, sign * (roof_half_z + 0.014)),
            vec3(0., roof_eave_y - 0.088, pipe_z),
            0.005,
            0.005,
            ZINC,
        );
        m.rod(vec3(0., roof_eave_y - 0.088, pipe_z), vec3(0., 0.068, pipe_z), 0.005, 0.005, ZINC);
    }
    for end in [-roof_half_x - 0.002, roof_half_x + 0.002] {
        m.bargeboard(end, roof_eave_y + 0.010, -roof_half_z - 0.010, roof_peak_y + 0.018, 0.0, 0.016, 0.042, CASING);
        m.bargeboard(end, roof_peak_y + 0.018, 0.0, roof_eave_y + 0.010, roof_half_z + 0.010, 0.016, 0.042, CASING);
    }

    // 4. Side gable attic vent grates (`±0.494`).
    for sign in [-1., 1.] {
        m.timber(vec3(sign * (wall_half_x + 0.004), 0.775, 0.), vec3(0.010, 0.072, 0.068), CASING);
        m.timber(vec3(sign * (wall_half_x + 0.007), 0.775, 0.), vec3(0.008, 0.056, 0.052), DARK);
    }

    // 5. Five distinct apartment units along X (width 0.20 each, centered at -0.40, -0.20, 0.00, 0.20, 0.40).
    for u in 0..5 {
        let ux = -0.40 + u as f32 * 0.20;

        // Individual unit ventilation pipe rising above the rear slope.
        let vz = if u % 2 == 0 { 0.16 } else { 0.24 };
        let vt = 1. - vz / roof_half_z;
        let vy_base = roof_eave_y + roof_thick + (roof_peak_y - roof_eave_y) * vt - 0.02;
        m.vent_pipe(ux + 0.018, vy_base, vy_base + 0.115, vz, 0.009);

        // --- FRONT (-Z) FACADE ---
        // (a) Compact integrated outdoor storage shed (`ulkovarasto`) on the left of each unit.
        let shed_x = ux - 0.064;
        let shed_w = 0.066;
        let shed_d = 0.132;
        let shed_zc = -wall_half_z - shed_d * 0.5;
        let shed_front_z = -wall_half_z - shed_d;
        let shed_h = 0.425;
        m.timber(vec3(shed_x, 0.095 + shed_h * 0.5, shed_zc), vec3(shed_w, shed_h, shed_d), 40);
        m.timber(vec3(shed_x, 0.032, shed_zc), vec3(shed_w + 0.008, 0.126, shed_d + 0.008), CONCRETE);
        // Shed door (`DARK`), white trim, and zinc handle.
        m.timber(vec3(shed_x, 0.278, shed_front_z - 0.005), vec3(0.044, 0.320, 0.010), DARK);
        for sx in [-0.023, 0.023] {
            m.timber(vec3(shed_x + sx, 0.278, shed_front_z - 0.006), vec3(0.006, 0.332, 0.010), CASING);
        }
        m.timber(vec3(shed_x, 0.442, shed_front_z - 0.006), vec3(0.052, 0.008, 0.010), CASING);
        m.timber(vec3(shed_x + 0.015, 0.268, shed_front_z - 0.011), vec3(0.004, 0.026, 0.006), ZINC);
        // Sloped shed roof + white fascia.
        let shed_rf = [
            (shed_front_z - 0.024, 0.515),
            (shed_front_z - 0.024, 0.530),
            (-wall_half_z + 0.006, 0.562),
            (-wall_half_z + 0.006, 0.547),
        ];
        m.extrude_x(&shed_rf, shed_x - shed_w * 0.5 - 0.010, shed_x + shed_w * 0.5 + 0.010, ROOF);
        m.timber(vec3(shed_x, 0.522, shed_front_z - 0.024), vec3(shed_w + 0.022, 0.018, 0.010), CASING);

        // (b) Front entry porch, concrete landing, projecting canopy (`katos`), door, and porch lantern.
        let door_x = ux + 0.002;
        // Concrete landing slab.
        m.timber(vec3(door_x, 0.032, -wall_half_z - 0.072), vec3(0.068, 0.126, 0.144), CONCRETE);
        // Projecting flat entry canopy (`katos`: `ROOF` top, `CASING` fascia, `ZINC` edge, slim post).
        let can_z = -wall_half_z - 0.152;
        let can_zc = (-wall_half_z + can_z) * 0.5;
        let can_d = (-wall_half_z - can_z).abs();
        m.timber(vec3(door_x + 0.002, 0.534, can_zc), vec3(0.076, 0.020, can_d), CASING);
        m.timber(vec3(door_x + 0.002, 0.548, can_zc), vec3(0.080, 0.012, can_d + 0.008), ROOF);
        m.timber(vec3(door_x + 0.002, 0.550, can_z - 0.005), vec3(0.082, 0.008, 0.008), ZINC);
        m.timber(vec3(door_x + 0.034, 0.310, can_z + 0.016), vec3(0.010, 0.435, 0.010), CASING);
        m.timber(vec3(door_x + 0.034, 0.098, can_z + 0.016), vec3(0.014, 0.014, 0.014), ZINC);
        // Front door (`TIMBER` + `GLASS` vision pane + `CASING` frame + `ZINC` handle).
        m.timber(vec3(door_x, 0.285, -wall_half_z - 0.006), vec3(0.044, 0.372, 0.012), TIMBER);
        for sx in [-0.024, 0.024] {
            m.timber(vec3(door_x + sx, 0.285, -wall_half_z - 0.007), vec3(0.007, 0.382, 0.012), CASING);
        }
        m.timber(vec3(door_x, 0.474, -wall_half_z - 0.007), vec3(0.055, 0.009, 0.012), CASING);
        m.textured(vec3(door_x + 0.011, 0.340, -wall_half_z - 0.014), vec3(-0.022, 0., 0.), vec3(0., 0.095, 0.), GLASS);
        m.timber(vec3(door_x + 0.015, 0.268, -wall_half_z - 0.015), vec3(0.004, 0.024, 0.006), ZINC);
        // Warm glowing exterior porch lantern.
        m.porch_lantern(door_x + 0.030, 0.395, -wall_half_z, -wall_half_z - 0.028);

        // (c) Authentic Finnish 2-pane + side-vent front window (`tuuletusikkuna`).
        m.window(vec3(ux + 0.066, 0.365, -wall_half_z), front, 0.046, 0.235);

        // --- REAR (+Z) FACADE ---
        // Wooden terrace deck slab protruding to z = +0.625.
        m.timber(vec3(ux, 0.018, wall_half_z + 0.090), vec3(0.188, 0.088, 0.180), CONCRETE);
        m.timber(vec3(ux, 0.072, wall_half_z + 0.092), vec3(0.192, 0.024, 0.186), TIMBER);
        // Large living-room picture + vent window.
        m.window(vec3(ux - 0.026, 0.360, wall_half_z), back, 0.088, 0.265);
        // Terrace patio door (`GLASS` + `CASING` + `ZINC` handle).
        let patio_x = ux + 0.056;
        m.timber(vec3(patio_x, 0.285, wall_half_z + 0.006), vec3(0.048, 0.382, 0.012), CASING);
        m.textured(vec3(patio_x - 0.017, 0.145, wall_half_z + 0.014), vec3(0.034, 0., 0.), vec3(0., 0.295, 0.), GLASS);
        m.timber(vec3(patio_x - 0.018, 0.262, wall_half_z + 0.015), vec3(0.004, 0.024, 0.006), ZINC);
        // Rear patio wall lantern.
        m.timber(vec3(ux + 0.024, 0.385, wall_half_z + 0.018), vec3(0.012, 0.022, 0.012), LAMP);
        m.timber(vec3(ux + 0.024, 0.399, wall_half_z + 0.018), vec3(0.018, 0.007, 0.018), ZINC);
    }

    // 6. Wooden privacy divider walls (`väliaita`) between adjacent entries (front) and terraces (rear).
    for div_x in [-0.494_f32, -0.30, -0.10, 0.10, 0.30, 0.494] {
        // Front entry privacy fence (inner dividers between units).
        if div_x.abs() < 0.45 {
            let fz0 = -wall_half_z;
            let fz1 = -wall_half_z - 0.165;
            let fzc = (fz0 + fz1) * 0.5;
            let fd = (fz0 - fz1).abs();
            m.timber(vec3(div_x, 0.268, fzc), vec3(0.010, 0.340, fd), TIMBER);
            m.timber(vec3(div_x, 0.442, fzc), vec3(0.015, 0.012, fd + 0.008), CASING);
            m.timber(vec3(div_x, 0.240, fz1 + 0.006), vec3(0.014, 0.415, 0.014), TIMBER);
        }
        // Rear backyard terrace privacy divider fences (`z = +0.445..+0.630`).
        let rz0 = wall_half_z;
        let rz1 = wall_half_z + 0.185;
        let rzc = (rz0 + rz1) * 0.5;
        let rd = (rz1 - rz0).abs();
        m.timber(vec3(div_x, 0.258, rzc), vec3(0.011, 0.355, rd), TIMBER);
        m.timber(vec3(div_x, 0.440, rzc), vec3(0.016, 0.012, rd + 0.008), CASING);
        m.timber(vec3(div_x, 0.235, rz1 - 0.006), vec3(0.015, 0.425, 0.015), TIMBER);
    }
}
