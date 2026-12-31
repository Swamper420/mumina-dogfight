//! Water that comes out of the air: over the wings, around planes near the speed of sound, over the
//! sea, on the decks of carriers and in clouds.

use dogfight_rules::flight::sound_speed;
use dogfight_rules::planes::Plane;
use dogfight_rules::{Random, smooth};
use glam::{Quat, Vec3, Vec4, vec3, vec4};

use super::{Effects, RING, SMOKE, VORTEX, Wave};
use crate::gfx::{Beam, Dot, Fog};

/// Kinds of fog in `fog.wgsl`.
const COLLAR: f32 = 0.;
const SHEET: f32 = 1.;
/// A puff that shows only inside of clouds.
const SCRAP: f32 = 4.;
/// Seconds until a torn collar is gone.
const TORN: f32 = 0.85;
/// Metres around the eye with scraps of cloud.
const SCRAPS: f32 = 170.;

/// The collar of a plane that has just broken through. It stays behind and falls apart.
pub(super) struct Burst {
    at: Vec3,
    velocity: Vec3,
    turn: Quat,
    size: f32,
    age: f32,
    seed: f32,
}

/// How much of a collar the air forms at this speed.
pub fn collar(speed: f32, height: f32) -> f32 {
    let mach = speed / sound_speed(height);
    smooth(0.89, 0.985, mach) * smooth(1.028, 1.002, mach) * (0.45 + 0.55 * smooth(6000., 2000., height))
}

/// How much water comes out of the air, from 0 to 1. The pressure falls with how hard the wings pull,
/// and in the cores of vortices even more when the plane is slow and has to pull harder.
#[derive(Clone, Copy, Debug, Default)]
pub struct Damp {
    /// In a sheet over the wings.
    pub sheet: f32,
    /// In the vortices behind the tips.
    pub tips: f32,
    /// In those above the roots of the wings.
    pub roots: f32,
}

pub fn damp(load: f32, speed: f32, height: f32, humid: f32) -> Damp {
    // Air is damp below and inside of the clouds, and dry above them.
    let layer =
        1. + 0.22 * smooth(1000., 1700., height) * smooth(3100., 2700., height) - 0.3 * smooth(3000., 5000., height);
    let pull = load.abs() * humid * layer;
    let flies = smooth(70., 130., speed);
    let slow = (210. / speed.max(1.)).clamp(0.75, 1.5);
    Damp {
        sheet: smooth(2.6, 7., pull) * flies,
        tips: smooth(2., 5., pull * slow) * flies,
        roots: smooth(4.2, 8., pull * slow) * flies,
    }
}

/// Half the width of a vortex this old, and what its shader wants to know.
pub(super) fn twist(old: f32, strength: f32) -> (f32, [f32; 4]) {
    let width = (0.14 + 0.95 * old.powf(0.7)) * (0.6 + 0.4 * strength);
    (width, [old, strength, 0., strength.sqrt() * (1. - old).powf(1.2)])
}

fn fog(at: Vec3, size: f32, turn: Quat, strength: f32, seed: f32, shape: Vec4) -> Fog {
    Fog { at: at.extend(size), back: (turn * Vec3::Z).extend(strength), right: (turn * Vec3::X).extend(seed), shape }
}

impl Effects {
    /// The cone that stands around a plane which is about as fast as its own sound.
    pub fn collar(&mut self, at: Vec3, turn: Quat, long: f32, strength: f32, seed: f32) {
        self.fogs.push(fog(at, long * 0.62, turn, strength, seed, vec4(COLLAR, 0., 0., 0.)));
    }

    /// Water that hard turns press out of the air over the wings. `side` is 1 above them, -1 below.
    pub fn sheet(&mut self, at: Vec3, turn: Quat, tip: Vec3, strength: f32, side: f32, seed: f32) {
        let size = tip.x * 1.04;
        let at = at + turn * Vec3::Y * 0.3 * side;
        self.fogs.push(fog(at, size, turn, strength, seed, vec4(SHEET, 0., tip.z / size, side)));
    }

    /// Vortices that roll up in front of the wings, lie above them and burst near the tail.
    pub fn strakes(&mut self, plane: &Plane, at: Vec3, turn: Quat, strength: f32, clock: f32, seed: f32) {
        const PARTS: usize = 6;
        let start = vec3(plane.nozzle.x.max(0.4) + 0.55, 0.35, plane.nose * 0.27);
        let end = vec3(plane.tip.x * 0.42, 1.25, plane.tip.z + 1.6);
        for side in [-1., 1.] {
            let shake = |t: f32| {
                let k = clock * 31. + t * 9. + side + seed;
                vec3(k.sin(), (k * 1.31).cos(), 0.) * t * t * 0.16
            };
            let point = |i: usize| {
                let t = i as f32 / PARTS as f32;
                let place = start.lerp(end, t) + Vec3::Y * 0.35 * (t * 3.1).sin() + shake(t);
                // It bursts further ahead when the wings pull harder.
                let burst = smooth(1. - 0.45 * strength, 1.05, t);
                let width = 0.09 + 0.22 * t + 0.5 * burst;
                let solid = strength * smooth(0., 0.12, t) * (1. - 0.55 * burst) * smooth(1., 0.85, t);
                let place = at + turn * (place * vec3(side, 1., 1.));
                (place.extend(width), [0.12 + 0.75 * burst, strength, 0., solid * 0.8], t * 11. - clock * 60.)
            };
            for i in 0..PARTS {
                let ((a, color_a, from), (b, color_b, to)) = (point(i), point(i + 1));
                self.strakes.push(Beam { a, b, color_a, color_b, more: [VORTEX, seed + side, from, to] });
            }
        }
    }

    /// A plane becomes faster than its own sound.
    pub fn barrier(&mut self, at: Vec3, turn: Quat, velocity: Vec3, long: f32) {
        let seed = self.dice.roll() * 10.;
        self.bursts.push(Burst { at, velocity: velocity * 0.90, turn, size: long * 0.62, age: 0., seed });
        // Two fronts, from the nose and from the tail.
        for (along, size) in [(-0.3, 0.75), (0.35, 0.4)] {
            let at = at + turn * Vec3::Z * long * along;
            self.waves.push(Wave { at, velocity: velocity * 0.96, pace: 85., size, age: 0. });
        }
        let mut ring = self.particle(RING, at, velocity * 0.95, long * 0.3, 0.32, vec4(0.42, 0.47, 0.55, 0.));
        ring.drag = 1.;
        ring.grow = 95.;
        self.add(ring);
        // Shreds that stay behind.
        for i in 0..18 {
            let angle = (i as f32 + self.dice.roll()) / 18. * std::f32::consts::TAU;
            let out = turn * vec3(angle.cos(), angle.sin(), 0.);
            let push = velocity * (0.70 + self.dice.roll() * 0.18) + out * (12. + self.dice.roll() * 12.);
            let life = 0.5 + self.dice.roll() * 0.7;
            let from = at + out * long * 0.24 + turn * Vec3::Z * long * 0.1;
            let mut p = self.particle(SMOKE, from, push, 1.5, life, vec4(1.05, 1.06, 1.08, 0.20));
            p.drag = 0.35;
            p.grow = 9.;
            self.add(p);
        }
    }

    /// The same right above the sea: the front hits the water.
    pub fn slap(&mut self, at: Vec3, velocity: Vec3, strength: f32) {
        for i in 0..34 {
            let angle = i as f32 / 34. * std::f32::consts::TAU;
            let out = vec3(angle.cos(), 0., angle.sin());
            let push = velocity * 0.55 + out * (34. + self.dice.roll() * 16.) + Vec3::Y * (6. + self.dice.roll() * 9.);
            let life = 0.9 + self.dice.roll() * 0.8;
            let color = vec4(0.97, 0.99, 1., 0.42 * strength);
            let mut p = self.particle(SMOKE, at + out * 7., push, 2., life, color);
            p.rise = -11.;
            p.grow = 9.;
            self.add(p);
        }
    }

    /// Mist that a plane right above the sea pulls up. The faster, the higher it stands.
    pub fn spray(&mut self, at: Vec3, velocity: Vec3, strength: f32) {
        let fast = smooth(180., 380., velocity.length());
        let across = velocity.cross(Vec3::Y).normalize_or(Vec3::X);
        for side in [-1., 1.] {
            let way = velocity * 0.42
                + across * side * (9. + self.dice.roll() * 9.)
                + Vec3::Y * (7. + self.dice.roll() * 9.) * strength * (1. + 0.8 * fast);
            let from = at + across * side * (1. + self.dice.roll() * 2.5);
            let life = 0.8 + self.dice.roll() * 0.7 + fast * 0.4;
            let color = vec4(0.95, 0.98, 1., 0.40 * strength);
            let mut p = self.particle(SMOKE, from, way, 1.5 + strength * 1.2, life, color);
            p.rise = -12.;
            p.grow = 7. + 3. * fast;
            self.add(p);
        }
        // Finer mist hangs in the air behind it.
        if self.dice.roll() < 0.5 {
            let way = velocity * 0.12 + across * self.dice.both() * 7. + Vec3::Y * 3.;
            let life = 2.2 + self.dice.roll() * 1.4;
            let color = vec4(0.92, 0.96, 1., 0.15 * strength);
            let mut p = self.particle(SMOKE, at + Vec3::Y * 2., way, 5., life, color);
            p.grow = 7.;
            self.add(p);
        }
    }

    /// Steam from the catapults of the carriers.
    pub fn catapults(&mut self, layout: &dogfight_rules::land::Layout, eye: Vec3, seconds: f32) {
        if !layout.carriers {
            return;
        }
        for (base, turn) in layout.bases.iter().zip(layout.turns) {
            if base.distance(eye) > 2600. || self.dice.roll() > seconds * 40. {
                continue;
            }
            let (from, to) = CATAPULTS[usize::from(self.dice.roll() < 0.5)];
            let place = from.lerp(to, self.dice.roll()) + self.dice.ball() * 0.5;
            let at = *base + Quat::from_rotation_y(turn) * place;
            let life = 1.6 + self.dice.roll() * 1.8;
            let up = vec3(self.dice.both(), 1.2 + self.dice.roll() * 1.4, self.dice.both());
            let mut p = self.particle(SMOKE, at, up, 1.8, life, vec4(1., 1.01, 1.03, 0.17));
            p.grow = 3.4;
            p.drag = 0.7;
            self.add(p);
        }
    }

    pub(super) fn step_bursts(&mut self, seconds: f32) {
        self.bursts.retain_mut(|burst| {
            burst.age += seconds;
            burst.velocity *= 0.55_f32.powf(seconds);
            burst.at += burst.velocity * seconds;
            burst.age < TORN
        });
    }

    /// All fog of this moment. What stands around planes has to be asked for again each time.
    pub fn take_fogs(&mut self) -> Vec<Fog> {
        self.strakes.clear();
        let mut fogs = std::mem::take(&mut self.fogs);
        for b in &self.bursts {
            let t = b.age / TORN;
            let size = b.size * (1. + 1.1 * t.sqrt());
            fogs.push(fog(b.at, size, b.turn, (1. - t) * (1. - t), b.seed, vec4(COLLAR, t, 0., 0.)));
        }
        fogs
    }
}

/// From where to where they run, seen from the middle of the ship at sea level.
const CATAPULTS: [(Vec3, Vec3); 2] =
    [(vec3(-7., 11.8, -14.), vec3(-4., 11.8, -73.)), (vec3(8., 11.8, -14.), vec3(5., 11.8, -73.))];

/// Scraps of cloud that rush past the eye. They hang still in the air, always the same ones around
/// each place, and the shader shows only those inside of a cloud.
pub fn scraps(eye: Vec3, dots: &mut Vec<Dot>) {
    if !(1600. ..3000.).contains(&eye.y) {
        return;
    }
    let mut dice = Random(0x5C4A_9135_77E1);
    for _ in 0..110 {
        let home = vec3(dice.roll(), dice.roll(), dice.roll()) * SCRAPS;
        let (size, turn, seed) = (4. + dice.roll() * 9., dice.roll() * 6.3, dice.roll() * 10.);
        let apart = (home - eye).rem_euclid(Vec3::splat(SCRAPS)) - SCRAPS / 2.;
        let fade = smooth(SCRAPS * 0.5, SCRAPS * 0.3, apart.length());
        if fade > 0.01 {
            let color = [1.12, 1.14, 1.18, 0.46 * fade];
            dots.push(Dot { at: eye + apart, size, color, more: [turn, seed, SCRAP, 0.4] });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_collar_shows_only_around_the_speed_of_sound() {
        assert_eq!(collar(265., 500.), 0.);
        assert!(collar(sound_speed(500.) * 0.995, 500.) > 0.9);
        assert_eq!(collar(420., 500.), 0.);
    }

    #[test]
    fn hard_turns_and_damp_air_make_vapour() {
        let calm = damp(1., 230., 500., 1.);
        assert_eq!((calm.sheet, calm.tips, calm.roots), (0., 0., 0.));
        let hard = damp(9., 230., 500., 1.);
        assert!(hard.sheet > 0.9 && hard.tips > 0.9 && hard.roots > 0.9);
        // The tips show it first.
        let some = damp(4., 230., 500., 1.);
        assert!(some.tips > some.sheet && some.sheet > some.roots);
        assert!(damp(4., 230., 500., 1.35).sheet > some.sheet && damp(4., 230., 4500., 1.).sheet < some.sheet);
    }

    #[test]
    fn catapults_are_on_the_deck() {
        let (corners, models) = crate::gfx::assets::models();
        let ship = &models[crate::gfx::assets::CARRIER];
        let place = |i: u32| {
            let at = corners[i as usize].at;
            vec3(f32::from(at[0]), f32::from(at[1]), f32::from(at[2])) / 32767. * ship.scale - Vec3::Y * 5.5
        };
        // The highest triangle under a point of the track.
        let below = |at: Vec3| {
            let mut top = f32::MIN;
            for i in (ship.first..ship.first + ship.count).step_by(3) {
                let [a, b, c] = [0, 1, 2].map(|k| place(i + k));
                let side = |p: Vec3, q: Vec3| (q - p).cross(at - p).y;
                let (u, v, w) = (side(a, b), side(b, c), side(c, a));
                let whole = u + v + w;
                if whole.abs() > 1e-3 && (u * whole >= 0.) && (v * whole >= 0.) && (w * whole >= 0.) {
                    top = top.max((a.y * v + b.y * w + c.y * u) / whole);
                }
            }
            top
        };
        for (from, to) in CATAPULTS {
            for k in 0..=10 {
                let at = from.lerp(to, k as f32 / 10.);
                let deck = below(at);
                assert!((0. ..1.).contains(&(at.y - deck)), "{at} is not on the deck at {deck}");
            }
        }
    }

    #[test]
    fn scraps_stay_where_they_are_while_the_eye_moves() {
        let see = |eye| {
            let mut dots = Vec::new();
            scraps(eye, &mut dots);
            dots
        };
        assert!(see(vec3(0., 500., 0.)).is_empty());
        let before = see(vec3(5000., 2200., -300.));
        let after = see(vec3(5003., 2201., -300.));
        assert!(before.len() > 20);
        let same = |a: &Dot| after.iter().any(|b| b.at.distance(a.at) < 0.05);
        assert!(before.iter().filter(|a| same(a)).count() * 10 > before.len() * 8);
    }
}
