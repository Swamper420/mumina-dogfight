//! Missiles on their racks, and how they leave them: pushed off, a short fall, then the motor.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};

use dogfight_rules::message::{MissileNow, Slot};
use dogfight_rules::missile::{BURN, DROP, Missile};
use dogfight_rules::planes::plane;
use dogfight_rules::smooth;
use glam::{Quat, Vec3, vec3};

use crate::game::Game;
use crate::gfx::assets::{FAR_MIKU, MIKU, MISSILE, PYLON};
use crate::gfx::{self, Thing};
use crate::sound::Cue;

/// How large the model is, on the rack and in the air.
pub const SIZE: f32 = 2.2;
/// From the middle of a missile to its nozzle.
pub const TAIL: f32 = 1.76;
/// The same for Miku, who is as long as a missile.
const MIKU_SIZE: f32 = 1.9;
pub const MIKU_TAIL: f32 = 1.95;
/// Racks further away than this are too small to see.
const REACH: f32 = 3200.;
/// Seconds after which our own guess has become what the server says.
const AGREED: f32 = 2.2;
/// Seconds to wait for the server to confirm a launch.
const PATIENCE: f32 = 1.2;

/// A missile as it is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Flown {
    pub now: MissileNow,
    /// The same as long as it is drawn, unlike the id, which our own ones get later.
    pub key: u32,
    pub known: bool,
    pub turn: Quat,
    pub age: f32,
}

impl Flown {
    /// How strongly the motor burns, from 0 to 1. Some smoulders on so that it can still be seen.
    pub fn power(&self) -> f32 {
        smooth(DROP, DROP + 0.12, self.age) * (1. - 0.6 * smooth(DROP + BURN - 0.3, DROP + BURN, self.age))
    }

    pub fn towards(&self, to: &Self, t: f32) -> Self {
        let now = MissileNow {
            at: self.now.at.lerp(to.now.at, t),
            velocity: self.now.velocity.lerp(to.now.velocity, t),
            ..to.now
        };
        Self { now, turn: self.turn.slerp(to.turn, t), age: self.age + (to.age - self.age) * t, ..*to }
    }
}

/// What a plane carries, and where it is.
pub struct Load {
    pub slot: Slot,
    pub number: u8,
    /// Missiles on their racks.
    pub left: u8,
    pub at: Vec3,
    pub turn: Quat,
}

struct Launch {
    key: u32,
    id: Option<u16>,
    to: Option<Slot>,
    age: f32,
    /// Of the plane when it let go.
    turn: Quat,
    /// Ours leave at once. The server only tells a moment later, and by then the plane is far ahead.
    guess: Option<Missile>,
    /// Made in this very frame.
    new: bool,
    lit: bool,
}

#[derive(Default)]
pub struct Launches {
    known: Vec<Launch>,
    pub flown: Vec<Flown>,
    /// How many hang under each plane. A new one takes a moment to appear.
    hung: HashMap<Slot, f32>,
    keys: u32,
}

/// The way it points: like the plane at first with the nose sinking, then where it flies.
fn attitude(released: Quat, velocity: Vec3, age: f32) -> Quat {
    let sinking = released * Quat::from_rotation_x(-0.07 * smooth(0., DROP, age));
    let facing = gfx::towards(velocity.normalize_or(Vec3::X));
    // It has four equal fins, so it never needs to roll by more than an eighth of a turn.
    let right = facing.inverse() * (released * Vec3::X);
    let roll = (right.y.atan2(right.x) / FRAC_PI_2).round() * FRAC_PI_2;
    sinking.slerp(facing * Quat::from_rotation_z(roll), smooth(DROP * 0.8, DROP + 0.6, age))
}

impl Launches {
    fn key(&mut self) -> u32 {
        self.keys = self.keys.wrapping_add(1) % 1_000_000;
        self.keys + 1000
    }

    /// We let one go.
    pub fn leave(&mut self, missile: Missile, turn: Quat, to: Option<Slot>) {
        let key = self.key();
        self.known.push(Launch { key, id: None, to, age: 0., turn, guess: Some(missile), new: true, lit: false });
    }

    /// Match what the server says with what we know. `place` finds planes and targets.
    fn step(&mut self, me: Slot, now: &[MissileNow], place: impl Fn(Slot) -> Option<(Vec3, Vec3, Quat)>, seconds: f32) {
        for launch in &mut self.known {
            if std::mem::take(&mut launch.new) {
                continue;
            }
            launch.age += seconds;
            launch.guess.take_if(|_| launch.age > AGREED);
            if let Some(guess) = &mut launch.guess {
                let target = launch.to.and_then(&place).map(|(at, velocity, _)| (at, velocity));
                guess.step(target, seconds);
            }
        }
        for m in now {
            if self.known.iter().any(|l| l.id == Some(m.id)) {
                continue;
            }
            if m.from == me
                && let Some(launch) = self.known.iter_mut().find(|l| l.id.is_none())
            {
                launch.id = Some(m.id);
                continue;
            }
            // Those that are far from their plane have left it long ago.
            let from = place(m.from).filter(|(at, ..)| at.distance(m.at) < 30.);
            let turn = from.map_or_else(|| gfx::towards(m.velocity.normalize_or(Vec3::X)), |(.., turn)| turn);
            let age = if from.is_some() { 0. } else { DROP + 1. };
            let key = self.key();
            let lit = from.is_none();
            self.known.push(Launch { key, id: Some(m.id), to: m.to, age, turn, guess: None, new: false, lit });
        }
        self.known.retain(|l| match l.id {
            Some(id) => now.iter().any(|m| m.id == id),
            None => l.age < PATIENCE,
        });
        self.flown.clear();
        for l in &self.known {
            let said = l.id.and_then(|id| now.iter().find(|m| m.id == id)).copied();
            let guess = l.guess.as_ref().map(|g| (g.at, g.velocity));
            let (at, velocity) = match (guess, &said) {
                (Some((at, velocity)), Some(m)) => {
                    let t = smooth(0.6, AGREED, l.age);
                    (at.lerp(m.at, t), velocity.lerp(m.velocity, t))
                }
                (Some(guess), None) => guess,
                (None, Some(m)) => (m.at, m.velocity),
                (None, None) => continue,
            };
            let now =
                MissileNow { at, velocity, ..said.unwrap_or(MissileNow { id: 0, from: me, to: l.to, at, velocity }) };
            let turn = attitude(l.turn, velocity, l.age);
            self.flown.push(Flown { now, key: l.key, known: said.is_some(), turn, age: l.age });
        }
    }

    /// Those whose motor starts right now.
    fn lighting(&mut self) -> Vec<Flown> {
        let mut keys = Vec::new();
        for l in self.known.iter_mut().filter(|l| l.age >= DROP && !l.lit) {
            l.lit = true;
            keys.push(l.key);
        }
        self.flown.iter().filter(|f| keys.contains(&f.key)).copied().collect()
    }
}

/// A missile, or Miku with her head first and her face down.
pub fn missile(at: Vec3, turn: Quat, size: f32, miku: bool, eye: Vec3) -> (usize, Thing) {
    if !miku {
        return (MISSILE, Thing::new(at, turn, Vec3::splat(SIZE * size), Vec3::ONE));
    }
    let model = if at.distance_squared(eye) < 70. * 70. { MIKU } else { FAR_MIKU };
    (model, Thing::new(at, turn * head_first(), Vec3::splat(MIKU_SIZE * size), Vec3::ONE))
}

/// The model stands upright and looks back.
fn head_first() -> Quat {
    Quat::from_rotation_z(PI) * Quat::from_rotation_x(-FRAC_PI_2)
}

impl Game {
    /// Everything between the rack and the hit. Comes before the camera, which may ride along.
    pub fn fly_missiles(&mut self, seconds: f32) {
        let now = self.sync.missiles(self.now);
        let own = self.aboard().then(|| self.own());
        let (planes, me) = (&self.planes, self.me);
        let layout = self.settings.map.layout();
        let place = |slot: Slot| {
            if let Some(target) = layout.strike_target(slot) {
                return Some((target, Vec3::ZERO, Quat::IDENTITY));
            }
            let own = own.as_ref().filter(|p| p.slot == slot);
            own.or_else(|| planes.iter().find(|p| p.slot == slot)).map(|p| (p.at, p.velocity, p.turn))
        };
        self.launches.step(me, &now, place, seconds);
        for m in self.launches.lighting() {
            let (at, velocity) = (m.now.at, m.now.velocity);
            let back = m.turn * Vec3::Z;
            let nozzle = at + back * TAIL;
            self.effects.glow(nozzle + back * 0.5, velocity, 5.2, 0.14, vec3(14., 9., 4.2));
            self.effects.light(nozzle, velocity, 480., 0.32, vec3(34., 18., 7.5));
            for k in 0..6 {
                let k = k as f32;
                let speed = velocity * (0.82 - k * 0.09) + back * 12.;
                self.effects.smoke(nozzle + back * k * 0.8, speed, 0.55 + k * 0.1, 0.8 + k * 0.08, 0.86, 0.5);
            }
            if m.now.from == self.me && self.aboard() {
                let side = (at - self.flight.at).dot(self.flight.right()).clamp(-1., 1.);
                self.sounds.play_from(Cue::Launch, 1., side * 0.25);
                self.camera.shake.shock(0.3);
            } else {
                self.sounds.play_at(Cue::Launch, 1., at, &self.camera.view);
            }
        }
    }

    /// The pylons of a plane and the missiles that are left on them.
    pub fn racks(&mut self, things: &mut Vec<(usize, Thing)>, load: Load, seconds: f32) {
        let Load { slot, number, left, at, turn } = load;
        let left = f32::from(left);
        let hung = self.launches.hung.entry(slot).or_insert(left);
        // A used one is gone at once. More than one new one means another plane.
        *hung = if left < *hung || left > *hung + 1.01 { left } else { (*hung + seconds * 2.5).min(left) };
        let hung = *hung;
        if at.distance_squared(self.camera.view.eye) > REACH * REACH {
            return;
        }
        let (plane, miku, eye) = (plane(number), self.settings.miku, self.camera.view.eye);
        for k in 0..plane.missiles {
            let (rack, pylon) = plane.rack(k);
            let place = at + turn * rack;
            things.push((PYLON, Thing::new(place, turn, vec3(1., pylon, 1.), vec3(0.17, 0.19, 0.21))));
            let there = smooth(0., 1., hung - f32::from(k));
            if there > 0.02 {
                things.push(missile(place, turn, there, miku, eye));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEED: Vec3 = vec3(0., 0., -250.);

    fn told(id: u16, from: Slot, missile: &Missile) -> MissileNow {
        MissileNow { id, from, to: None, at: missile.at, velocity: missile.velocity }
    }

    #[test]
    fn our_own_leaves_the_rack_at_once_and_ends_where_the_server_says() {
        let rack = vec3(3., -0.5, 1.);
        let leaves = |at: Vec3| Missile::leaving(at, Quat::IDENTITY, SPEED, rack);
        let mut launches = Launches::default();
        launches.leave(leaves(Vec3::ZERO), Quat::IDENTITY, None);
        let (mut server, mut plane, mut before) = (leaves(Vec3::ZERO), Vec3::ZERO, None::<Vec3>);
        let mut lit = Vec::new();
        for frame in 0..200 {
            // The server is twelve frames late.
            let late = frame >= 12;
            let now = if late { vec![told(9, 2, &server)] } else { Vec::new() };
            launches.step(2, &now, |_| Some((plane, SPEED, Quat::IDENTITY)), 1. / 60.);
            lit.extend(launches.lighting().iter().map(|f| f.age));
            let [flown] = launches.flown[..] else { panic!("one missile, not {}", launches.flown.len()) };
            assert_eq!((flown.key, flown.known), (1001, late));
            if frame == 0 {
                assert!((flown.now.at - rack).length() < 1e-3);
            }
            // It moves evenly, also when the server joins in.
            if let Some(before) = before {
                let speed = (flown.now.at - before).length() * 60.;
                assert!((200. ..840.).contains(&speed), "{frame}: {speed}");
            }
            before = Some(flown.now.at);
            if frame > 135 {
                assert!((flown.now.at - server.at).length() < 1e-2);
            }
            if late {
                server.step(None, 1. / 60.);
            }
            plane += SPEED / 60.;
        }
        assert_eq!(lit.len(), 1);
        assert!((lit[0] - DROP).abs() < 0.02);
        launches.step(2, &[], |_| None, 1. / 60.);
        assert!(launches.flown.is_empty());
    }

    #[test]
    fn a_launch_the_server_refuses_goes_away() {
        let mut launches = Launches::default();
        launches.leave(Missile { at: Vec3::ZERO, velocity: SPEED, age: 0., fall: Vec3::ZERO }, Quat::IDENTITY, None);
        for _ in 0..80 {
            launches.step(2, &[], |_| None, 1. / 60.);
        }
        assert!(launches.flown.is_empty());
    }

    #[test]
    fn those_of_others_drop_only_near_their_plane() {
        let missile = Missile { at: Vec3::ZERO, velocity: SPEED, age: 0., fall: Vec3::ZERO };
        for (far, age) in [(3., 0.), (400., DROP + 1.)] {
            let mut launches = Launches::default();
            launches.step(2, &[told(4, 5, &missile)], |_| Some((Vec3::X * far, SPEED, Quat::IDENTITY)), 0.01);
            assert!((launches.flown[0].age - age).abs() < 1e-6);
            assert_eq!(launches.flown[0].power() > 0.5, far > 30.);
        }
    }

    #[test]
    fn miku_flies_head_first_and_face_down() {
        assert!((head_first() * Vec3::Y - Vec3::NEG_Z).length() < 1e-5);
        assert!((head_first() * Vec3::Z - Vec3::NEG_Y).length() < 1e-5);
    }

    #[test]
    fn it_keeps_the_bank_of_the_plane_and_then_follows_its_way() {
        for bank in [0., 0.7, 1.9, -2.8] {
            let released = gfx::towards(SPEED.normalize()) * Quat::from_rotation_z(bank);
            assert!(attitude(released, SPEED, 0.).angle_between(released) < 1e-2);
            let way = vec3(0.3, -0.2, -1.) * 300.;
            let after = attitude(released, way, 1.5) * Vec3::NEG_Z;
            assert!(after.angle_between(way) < 1e-2);
        }
    }
}
