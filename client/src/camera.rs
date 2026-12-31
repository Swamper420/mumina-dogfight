//! Follows the plane, a little late and never quite still.

use dogfight_rules::flight::Flight;
use dogfight_rules::land::Land;
use glam::{Vec3, vec3};

use crate::gfx::View;
use crate::shake::{Rough, Shake};

pub struct Camera {
    pub view: View,
    direction: Vec3,
    up: Vec3,
    fov: f32,
    pub shake: Shake,
    /// How much of the shaking to show, from 0 to 1.
    pub strength: f32,
    /// The same as `view` without any shaking, for aiming.
    pub steady: View,
    /// From inside the cockpit.
    pub inside: bool,
    /// Keep the horizon level instead of rolling with the plane.
    pub level: bool,
}

fn towards(rate: f32, seconds: f32) -> f32 {
    1. - (-rate * seconds).exp()
}

impl Camera {
    pub fn new() -> Self {
        let view = View { eye: Vec3::Y * 500., forward: Vec3::NEG_Z, up: Vec3::Y, fov: 1., wide: 16. / 9. };
        Self {
            view,
            steady: view,
            direction: Vec3::NEG_Z,
            up: Vec3::Y,
            fov: 1.05,
            shake: Shake::default(),
            strength: 1.,
            inside: false,
            level: false,
        }
    }

    fn look(&mut self, eye: Vec3, forward: Vec3, up: Vec3) {
        let forward = forward.normalize_or(Vec3::NEG_Z);
        let right = forward.cross(up).normalize_or(forward.any_orthonormal_vector());
        self.view.eye = eye;
        self.view.forward = forward;
        self.view.up = right.cross(forward);
        self.view.fov = self.fov;
        self.steady = self.view;
    }

    /// Right behind the plane from the start.
    pub fn jump(&mut self, flight: &Flight) {
        self.direction = flight.forward();
        self.up = Vec3::Y;
        self.shake.calm();
    }

    pub fn follow(&mut self, flight: &Flight, long: f32, ground: f32, rough: Rough, seconds: f32) {
        let nose = flight.forward();
        self.direction = self.direction.lerp(nose, towards(5.2, seconds)).normalize_or(nose);
        let d = self.direction;
        let up = (self.up - d * self.up.dot(d)).normalize_or(flight.up());
        let (goal, pull) = if self.level {
            let level = Vec3::Y - d * d.y;
            (level.normalize_or(up), towards(2.4, seconds) * level.length_squared())
        } else {
            // A little late, so that rolling can be seen.
            (flight.up(), towards(7.5, seconds))
        };
        self.up = (up + (goal - up) * pull).normalize_or(flight.up());
        let boost = (flight.power - 1.).max(0.);
        let goal = 1.02 + 0.20 * boost + 0.10 * ((flight.speed() - 250.) / 200.).clamp(0., 1.);
        self.fov += (goal - self.fov) * towards(2.2, seconds);
        let sway = self.shake.ride(flight, rough, seconds);
        let (shift, turn) = (sway.shift * self.strength, sway.turn * self.strength);
        if self.inside {
            let seat = flight.at + flight.turn * vec3(0., 1.25, -long * 0.24);
            // There is little room in a cockpit.
            self.look(seat, nose, flight.up());
            self.view.eye += flight.turn * (shift * 0.16).clamp_length_max(0.22);
        } else {
            let tilt = self.up.lerp(flight.up(), 0.2);
            let back = long * (0.98 + 0.16 * boost);
            let mut eye = flight.at - d * back + self.up * (long * 0.235);
            eye.y = eye.y.max(ground + 2.5);
            self.look(eye, d - self.up * 0.02, tilt);
            // Forces act along the plane, not along the view.
            let mut eye = eye + flight.turn * shift;
            eye.y = eye.y.max(ground + 1.5);
            self.view.eye = eye;
        }
        self.view.turn(turn);
    }

    /// Watch a point from the side while circling it.
    pub fn circle(&mut self, at: Vec3, far: f32, angle: f32, high: f32, land: &Land, seconds: f32) {
        let tremble = self.shake.watch(seconds) * self.strength;
        self.fov += (0.9 - self.fov) * towards(3., seconds);
        let mut eye = at + vec3(angle.cos() * high.cos(), high.sin(), angle.sin() * high.cos()) * far;
        // Over whatever stands in the way.
        for k in 1..=8 {
            let between = at.lerp(eye, k as f32 / 8.);
            eye.y = eye.y.max(land.surface(between) + 9.);
        }
        let forward = (at - eye).normalize_or(Vec3::X);
        self.direction = forward;
        self.up = Vec3::Y;
        self.look(eye, forward + tremble, Vec3::Y);
    }

    /// Right behind a missile. `first` when it wasn't followed before.
    pub fn ride(&mut self, at: Vec3, way: Vec3, first: bool, seconds: f32) {
        let tremble = self.shake.watch(seconds) * self.strength;
        self.fov += (1.12 - self.fov) * towards(5., seconds);
        self.direction = if first { way } else { self.direction.lerp(way, towards(7., seconds)).normalize_or(way) };
        let d = self.direction;
        let side = d.cross(Vec3::Y).normalize_or(Vec3::X);
        self.up = Vec3::Y;
        self.look(at - d * 7.5 + side.cross(d) * 1.9 + side * 1.1, d + tremble, Vec3::Y);
    }

    /// Away from where the missile hit.
    pub fn back_off(&mut self, at: Vec3, way: Vec3, ground: f32, seconds: f32) {
        let tremble = self.shake.watch(seconds) * self.strength;
        let goal = at - way * 95. + Vec3::Y * 22.;
        let mut eye = self.view.eye.lerp(goal, towards(4.5, seconds));
        eye.y = eye.y.max(ground);
        self.look(eye, (at - eye).normalize_or(way) + tremble, Vec3::Y);
    }

    /// Exactly from here to there.
    pub fn film(&mut self, eye: Vec3, at: Vec3, fov: f32, seconds: f32) {
        let tremble = self.shake.watch(seconds) * self.strength;
        self.fov = fov;
        self.up = Vec3::Y;
        self.look(eye, (at - eye).normalize_or(Vec3::X) + tremble, Vec3::Y);
    }

    /// Hang behind somebody who still flies.
    pub fn chase(&mut self, at: Vec3, forward: Vec3, seconds: f32) {
        let tremble = self.shake.watch(seconds) * self.strength;
        self.fov += (0.85 - self.fov) * towards(2., seconds);
        let goal = at - forward * 34. + Vec3::Y * 8. + forward.cross(Vec3::Y).normalize_or(Vec3::X) * 9.;
        let eye =
            if self.view.eye.distance(goal) > 900. { goal } else { self.view.eye.lerp(goal, towards(3.5, seconds)) };
        self.up = Vec3::Y;
        self.look(eye, (at - eye).normalize_or(forward) + tremble, Vec3::Y);
    }
}
