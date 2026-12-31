//! How aircraft fly: more fun than physics, but speed, height and tight turns still cost each
//! other.

use glam::{Quat, Vec3};

use crate::planes::Plane;
use crate::{CEILING, smooth};

const GRAVITY: f32 = 9.8;
/// Below this the wings stop carrying.
pub const STALL: f32 = 75.;

/// What the pilot does. All from -1 to 1, or 0 to 1 for the throttle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stick {
    /// Nose up.
    pub pitch: f32,
    /// Right wing down.
    pub roll: f32,
    /// Nose to the right.
    pub yaw: f32,
    pub throttle: f32,
    pub boost: bool,
    pub brake: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Flight {
    pub at: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
    /// Pitch, yaw and roll in radians per second.
    pub rates: Vec3,
    /// How hard the engines push, from 0 to 1, and to 2 with the afterburner.
    pub power: f32,
}

impl Flight {
    #[must_use]
    pub fn new(at: Vec3, towards: Vec3, speed: f32) -> Self {
        let turn = look(towards, Vec3::Y);
        Self { at, turn, velocity: turn * Vec3::NEG_Z * speed, rates: Vec3::ZERO, power: 0.8 }
    }

    #[must_use]
    pub fn forward(&self) -> Vec3 {
        self.turn * Vec3::NEG_Z
    }

    #[must_use]
    pub fn up(&self) -> Vec3 {
        self.turn * Vec3::Y
    }

    #[must_use]
    pub fn right(&self) -> Vec3 {
        self.turn * Vec3::X
    }

    #[must_use]
    pub fn speed(&self) -> f32 {
        self.velocity.length()
    }

    /// How many times its weight the pilot feels.
    #[must_use]
    pub fn load(&self) -> f32 {
        self.up().y + self.rates.x * self.speed() / GRAVITY * 0.45
    }

    pub fn step(&mut self, plane: &Plane, stick: &Stick, seconds: f32) {
        let speed = self.speed().max(1.);
        // Sluggish when slow, best at about 200 m/s, stiff when very fast.
        let grip = smooth(30., 190., speed) * (1. - 0.38 * smooth(230., 460., speed));
        let hold = if stick.brake { 1.12 } else { 1. };
        let pull = if stick.pitch < 0. { 0.6 } else { 1. };
        let wanted = Vec3::new(
            stick.pitch.clamp(-1., 1.) * plane.pitch * pull * grip * hold,
            -stick.yaw.clamp(-1., 1.) * 0.42 * grip,
            -stick.roll.clamp(-1., 1.) * plane.roll * (0.35 + 0.65 * grip),
        );
        let quick = |rate: f32| 1. - (-rate * seconds).exp();
        self.rates.x += (wanted.x - self.rates.x) * quick(4.6);
        self.rates.y += (wanted.y - self.rates.y) * quick(3.5);
        self.rates.z += (wanted.z - self.rates.z) * quick(7.);
        let mut rates = self.rates;
        // The nose falls when nothing carries it any more.
        let carried = smooth(STALL * 0.55, STALL * 1.25, speed);
        let drop = self.turn.inverse() * Vec3::NEG_Y * (1. - carried) * 0.9;
        rates.x += drop.y;
        rates.y -= drop.x;
        self.turn = (self.turn * Quat::from_scaled_axis(rates * seconds)).normalize();

        // Thin air above.
        let air = 1. - 0.65 * smooth(CEILING * 0.7, CEILING * 1.1, self.at.y);
        let power = stick.throttle.clamp(0., 1.) + if stick.boost { 1. } else { 0. };
        self.power += (power - self.power) * quick(2.4);
        let push = self.power.min(1.);
        let boost = (self.power - 1.).max(0.);
        let goal = (70. + (plane.cruise - 70.) * push + (plane.top - plane.cruise) * boost) * air;
        let mut gain = (goal - speed) * (0.16 + 0.12 * boost) * plane.thrust;
        if gain < 0. {
            gain = (goal - speed) * 0.075;
        }
        if stick.brake {
            gain -= 14. + speed * 0.22;
        }
        let bend = self.rates.x.abs() / plane.pitch;
        gain -= bend * bend * speed * 0.085;

        // The wings turn the way it flies towards the way it points.
        let forward = self.forward();
        gain -= forward.y * GRAVITY * 1.15;
        let along = self.velocity.normalize_or(forward);
        let new = along.lerp(forward, quick(3.4 * carried + 0.25)).normalize_or(forward);
        self.velocity = new * (speed + gain * seconds).max(18.);
        self.velocity.y -= GRAVITY * 1.6 * (1. - carried) * seconds;
        self.at += self.velocity * seconds;
    }
}

/// A turn that looks along `towards` with `up` up.
#[must_use]
pub fn look(towards: Vec3, up: Vec3) -> Quat {
    let back = -towards.normalize_or(Vec3::NEG_Z);
    let right = up.cross(back).normalize_or(back.any_orthonormal_vector());
    Quat::from_mat3(&glam::Mat3::from_cols(right, back.cross(right), back)).normalize()
}

/// Turn the nose towards `aim`: banks into the turn, and levels the wings once it is there. Fills
/// in pitch, roll and yaw.
pub fn steer(flight: &Flight, aim: Vec3, stick: &mut Stick) {
    let local = flight.turn.inverse() * aim.normalize_or(flight.forward());
    let angle = flight.forward().angle_between(aim);
    // Behind it the sideways parts get small, but it is still a long way to go.
    let side = glam::vec2(local.x, local.y);
    let side = if local.z > 0. { side.normalize_or(glam::Vec2::Y) } else { side };
    let turning = smooth(0.02, 0.17, angle);
    let level = {
        let right = flight.right();
        // Upside down it has to come around first.
        let tilt = if flight.up().y < 0. { right.y.signum() * (1. - right.y.abs() + 1.) } else { right.y };
        // Pointing straight up or down there is no level.
        tilt * (1. - flight.forward().y.abs()).clamp(0., 0.4) * 2.5
    };
    // A target above needs no bank, one at the side a lot, one below a push.
    let bank = side.x * 5.;
    stick.roll = (bank * turning + level * 1.4 * (1. - turning)).clamp(-1., 1.);
    stick.pitch = (side.y * 6.5 + side.x.abs() * 0.5).clamp(-0.8, 1.);
    stick.yaw = (side.x * 4.).clamp(-1., 1.);
}

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::*;
    use crate::planes::PLANES;

    fn fly(flight: &mut Flight, plane: &Plane, stick: Stick, seconds: f32) {
        for _ in 0..(seconds * 60.) as u32 {
            flight.step(plane, &stick, 1. / 60.);
        }
    }

    #[test]
    fn every_plane_reaches_its_speeds() {
        for plane in &PLANES {
            let mut flight = Flight::new(vec3(0., 1000., 0.), Vec3::X, 200.);
            let mut stick = Stick { throttle: 1., ..Stick::default() };
            fly(&mut flight, plane, stick, 60.);
            assert!((flight.speed() - plane.cruise).abs() < 8., "{} {}", plane.name, flight.speed());
            stick.boost = true;
            fly(&mut flight, plane, stick, 60.);
            assert!((flight.speed() - plane.top).abs() < 8., "{} {}", plane.name, flight.speed());
        }
    }

    #[test]
    fn controls_do_what_they_say() {
        let start = Flight::new(vec3(0., 1000., 0.), Vec3::NEG_Z, 200.);
        let after = |stick| {
            let mut flight = start;
            fly(&mut flight, &PLANES[0], stick, 0.4);
            flight
        };
        assert!(after(Stick { pitch: 1., ..Stick::default() }).forward().y > 0.1);
        assert!(after(Stick { yaw: 1., ..Stick::default() }).forward().x > 0.02);
        assert!(after(Stick { roll: 1., ..Stick::default() }).right().y < -0.4);
    }

    #[test]
    fn the_nose_gets_anywhere() {
        for (i, aim) in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::Y, Vec3::NEG_Y, vec3(1., -1., 1.), vec3(-0.2, 0.1, -1.)]
            .into_iter()
            .enumerate()
        {
            let mut flight = Flight::new(vec3(0., 3000., 0.), Vec3::NEG_Z, 220.);
            let mut stick = Stick { throttle: 1., ..Stick::default() };
            for _ in 0..600 {
                steer(&flight, aim, &mut stick);
                flight.step(&PLANES[0], &stick, 1. / 60.);
                assert!(flight.at.is_finite() && flight.turn.is_finite());
            }
            let off = flight.forward().angle_between(aim).to_degrees();
            assert!(off < 6., "aim {i}: still {off} degrees off");
        }
    }

    #[test]
    fn hard_turns_cost_speed() {
        let mut flight = Flight::new(vec3(0., 3000., 0.), Vec3::X, 260.);
        fly(&mut flight, &PLANES[0], Stick { pitch: 1., throttle: 1., ..Stick::default() }, 8.);
        assert!(flight.speed() < 215., "{}", flight.speed());
        assert!(flight.speed() > 90., "{}", flight.speed());
    }
}
