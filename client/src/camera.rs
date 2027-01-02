//! Follows the plane, a little late and never quite still.

use dogfight_rules::flight::Flight;
use dogfight_rules::land::Land;
use dogfight_rules::smooth;
use glam::{Quat, Vec3, vec3};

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
    /// Smooth pilot head anticipation (pitch-up glance into turns & subtle bank lean).
    glance_pitch: f32,
    glance_roll: f32,
    fov_kick: f32,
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
            glance_pitch: 0.,
            glance_roll: 0.,
            fov_kick: 0.,
        }
    }

    pub fn punch(&mut self, amount: f32) {
        self.fov_kick = self.fov_kick.max(amount.min(0.22));
    }

    fn look(&mut self, eye: Vec3, forward: Vec3, up: Vec3) {
        let forward = forward.normalize_or(Vec3::NEG_Z);
        let right = forward.cross(up).normalize_or(forward.any_orthonormal_vector());
        self.view.eye = eye;
        self.view.forward = forward;
        self.view.up = right.cross(forward);
        self.view.fov = (self.fov + self.fov_kick).min(1.55);
        self.steady = self.view;
        self.steady.fov = self.fov;
    }

    /// Right behind the plane from the start.
    pub fn jump(&mut self, flight: &Flight) {
        self.direction = flight.forward();
        self.up = Vec3::Y;
        self.glance_pitch = 0.;
        self.glance_roll = 0.;
        self.fov_kick = 0.;
        self.shake.calm();
    }

    pub fn follow(&mut self, flight: &Flight, long: f32, ground: f32, rough: Rough, seconds: f32) {
        // Watch a Cobra from the rear quarter, following the momentum
        // instead of swinging through the vertical with the nose.
        let path = flight.path();
        let alpha = flight.alpha();
        let swing = (alpha - 0.6).max(0.) * 0.67;
        // Otherwise look nearly where the nose and the gun point. What is left shows how hard the
        // wings work: the plane rears up in turns, and the world slides past below it.
        let lean = alpha.clamp(-0.3, 0.6) * 0.72 * (1. - smooth(0.6, 1.1, alpha));
        let aside = flight.slip().clamp(-0.3, 0.3) * 0.72;
        let path = path * Quat::from_rotation_y(aside) * Quat::from_rotation_x(lean);
        let chase = path * vec3(-swing.sin(), 0., -swing.cos());
        self.direction = self.direction.lerp(chase, towards(5.2, seconds)).normalize_or(chase);
        let d = self.direction;
        let vertical = path * Vec3::Y;
        let up = (self.up - d * self.up.dot(d)).normalize_or(vertical);
        // A little late, so that rolling can be seen.
        self.up = up.lerp(vertical, towards(7.5, seconds)).normalize_or(vertical);
        let boost = (flight.power - 1.).max(0.);
        let high_g = flight.high_g();
        let speed_frac = ((flight.speed() - 250.) / 430.).clamp(0., 1.);
        let goal = if self.inside {
            0.88 + 0.08 * boost + 0.04 * high_g + 0.08 * speed_frac
        } else {
            1.02 + 0.18 * boost + 0.08 * high_g + 0.18 * speed_frac
        };
        self.fov += (goal - self.fov) * towards(2.5, seconds);
        self.fov_kick *= (-5.5 * seconds).exp();
        let sway = self.shake.ride(flight, rough, seconds);
        let (shift, turn) = (sway.shift * self.strength, sway.turn * self.strength);
        if self.inside {
            let g_pull = ((flight.load() - 1.) / 7.).clamp(-0.2, 1.);
            let target_pitch = (alpha.max(0.) * 0.25 + high_g * 0.06 + g_pull.max(0.) * 0.055).clamp(-0.02, 0.105);
            let bank = flight.right().y.atan2(flight.up().y);
            let target_roll = (-bank.sin() * 0.055 * (0.35 + 0.65 * g_pull.max(0.))).clamp(-0.06, 0.06);
            let damp = towards(5.5, seconds);
            self.glance_pitch += (target_pitch - self.glance_pitch) * damp;
            self.glance_roll += (target_roll - self.glance_roll) * damp;
            let head = flight.turn * Quat::from_rotation_x(self.glance_pitch) * Quat::from_rotation_z(self.glance_roll);
            let seat = flight.at + flight.turn * vec3(0., 1.25, -long * 0.24);
            // Smooth pilot head anticipation; steady stays shake-free for accurate aiming.
            self.look(seat, head * Vec3::NEG_Z, head * Vec3::Y);
            // Strictly clamped head-shake shift so camera never clips cockpit geometry.
            self.view.eye += flight.turn * (shift * 0.12).clamp_length_max(0.14);
        } else {
            let damp = towards(5.5, seconds);
            self.glance_pitch *= 1. - damp;
            self.glance_roll *= 1. - damp;
            let tilt = self.up.lerp(vertical, 0.2);
            let back = long * (0.98 + 0.16 * boost + 0.14 * high_g + 0.53 * swing);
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
        self.fov_kick *= (-5.5 * seconds).exp();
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
    /// `high` looks over the back of Miku instead of along a missile.
    pub fn ride(&mut self, at: Vec3, way: Vec3, high: bool, first: bool, seconds: f32) {
        let tremble = self.shake.watch(seconds) * self.strength;
        self.fov += (1.12 - self.fov) * towards(5., seconds);
        self.fov_kick *= (-5.5 * seconds).exp();
        self.direction = if first { way } else { self.direction.lerp(way, towards(7., seconds)).normalize_or(way) };
        let d = self.direction;
        let side = d.cross(Vec3::Y).normalize_or(Vec3::X);
        self.up = Vec3::Y;
        let over = side.cross(d);
        if high {
            let eye = at - d * 9.5 + over * 3.2 + side * 0.25;
            self.look(eye, (at + d * 18. - eye).normalize_or(d) + tremble, Vec3::Y);
        } else {
            let eye = at - d * 13.5 + over * 1.65 + side * 0.15;
            self.look(eye, (at + d * 28. - eye).normalize_or(d) + tremble, Vec3::Y);
        }
    }

    /// Away from where the missile hit.
    pub fn back_off(&mut self, at: Vec3, way: Vec3, ground: f32, seconds: f32) {
        let tremble = self.shake.watch(seconds) * self.strength;
        self.fov_kick *= (-5.5 * seconds).exp();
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
        self.fov_kick *= (-5.5 * seconds).exp();
        let goal = at - forward * 34. + Vec3::Y * 8. + forward.cross(Vec3::Y).normalize_or(Vec3::X) * 9.;
        let eye =
            if self.view.eye.distance(goal) > 900. { goal } else { self.view.eye.lerp(goal, towards(3.5, seconds)) };
        self.up = Vec3::Y;
        self.look(eye, (at - eye).normalize_or(forward) + tremble, Vec3::Y);
    }
}
