//! Lift-limited flight shared by players and bots.

use glam::{Quat, Vec3};

use crate::planes::Plane;
use crate::{CEILING, smooth};

pub const GRAVITY: f32 = 9.80665;
pub const RUDDER_G: f32 = 0.95;
/// Induced drag as a fraction of weight at the one-g stall.
const INDUCED: f32 = 0.16;

/// Standard atmosphere below the tropopause.
fn temperature_ratio(height: f32) -> f32 {
    1. - 0.00002256 * height.clamp(0., 11000.)
}

#[must_use]
pub fn sound_speed(height: f32) -> f32 {
    340.3 * temperature_ratio(height).sqrt()
}

/// Approximate tropospheric density relative to sea level.
fn density(height: f32) -> f32 {
    temperature_ratio(height).powf(4.256)
}

impl Plane {
    #[must_use]
    pub fn stall_speed(&self, height: f32) -> f32 {
        self.stall / density(height).sqrt()
    }

    /// True airspeed for the fastest instantaneous level turn.
    #[must_use]
    pub fn corner_speed(&self, height: f32) -> f32 {
        self.stall_speed(height) * self.max_g.sqrt()
    }

    #[must_use]
    pub fn peak_turn_rate(&self) -> f32 {
        GRAVITY * (self.max_g.powi(2) - 1.).sqrt() / self.corner_speed(0.)
    }
}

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
    /// Flight-path pitch, yaw and roll in radians per second.
    pub rates: Vec3,
    /// How hard the engines push, from 0 to 1, and to 2 with the afterburner.
    pub power: f32,
    lift: f32,
    normal: f32,
    side: f32,
    pub(crate) run: Option<crate::maneuver::Run>,
    pub(crate) rest: f32,
}

impl Flight {
    #[must_use]
    pub fn new(at: Vec3, towards: Vec3, speed: f32) -> Self {
        let turn = look(towards, Vec3::Y);
        Self {
            at,
            turn,
            velocity: turn * Vec3::NEG_Z * speed,
            rates: Vec3::ZERO,
            power: 0.8,
            lift: (turn * Vec3::Y).y,
            normal: (turn * Vec3::Y).y,
            side: 0.,
            run: None,
            rest: 0.,
        }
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

    /// Normal force in multiples of the aircraft's weight.
    #[must_use]
    pub fn load(&self) -> f32 {
        self.normal
    }

    /// Time to impact at which to warn about a dive. Estimate the height
    /// lost in a circular pullout, plus time to react and roll upright.
    #[must_use]
    pub fn pull_up_time(&self, plane: &Plane) -> f32 {
        let sink = -self.velocity.y;
        if sink <= 0. {
            return 2.4;
        }
        let speed = self.speed();
        let lift = (speed / plane.stall_speed(self.at.y)).powi(2).min(plane.max_g);
        let horizontal = self.velocity.with_y(0.).length() / speed;
        let roll = self.right().y.atan2(self.up().y).abs() / plane.roll;
        // radius * (1 - cos(dive)) / sink, rearranged for shallow dives.
        let pull = sink / (GRAVITY * (lift - 1.).max(0.5) * (1. + horizontal));
        (0.8 + roll + pull).clamp(2.4, 10.)
    }

    /// Orientation of the flight path, excluding post-stall nose rotation.
    #[must_use]
    pub fn path(&self) -> Quat {
        self.turn * Quat::from_rotation_x(-self.alpha())
    }

    /// Return the controls actually used, including any maneuver inputs.
    pub fn step(&mut self, plane: &Plane, input: &Stick, seconds: f32) -> Stick {
        let stick = self.commands(input);
        let path = self.path();
        let alpha = self.alpha();
        let speed = self.speed();
        let air = density(self.at.y);
        let quick = |rate: f32| 1. - (-rate * seconds).exp();

        // Dynamic pressure relative to the one-g stall. Below corner speed
        // the wings run out of lift before the airframe reaches its g limit.
        let q = air * (speed / plane.stall).powi(2);
        let max = q.min(plane.max_g);
        let min = (-0.55 * q).max(plane.min_g);
        let forward = path * Vec3::NEG_Z;
        let trim = forward.with_y(0.).length().min(max);
        let pitch = stick.pitch.clamp(-1., 1.);
        let demand = trim + pitch * if pitch >= 0. { max - trim } else { trim - min };
        let demand = demand * (1. - smooth(0.2, 1.1, alpha));
        self.lift = (self.lift + (demand - self.lift) * quick(5.)).clamp(min, max);

        // A coordinated point-mass model. The axes follow the flight path.
        // Banking redirects lift. Gravity acts in all three local axes.
        let grip = smooth(0., 5., q) * (1. - 0.32 * smooth(260., 450., speed));
        let rudder = stick.yaw.clamp(-1., 1.) * grip * RUDDER_G;
        self.side += (rudder - self.side) * quick(5.);
        let roll = -stick.roll.clamp(-1., 1.) * plane.roll * (0.25 + 0.75 * grip);
        self.rates.z += (roll - self.rates.z) * quick(7.);
        let g_over_v = GRAVITY / speed.max(1.);
        self.rates.x = (self.lift - (path * Vec3::Y).y) * g_over_v;
        self.rates.y = (self.right().y - self.side) * g_over_v;
        let next_path = (path * Quat::from_scaled_axis(self.rates * seconds)).normalize();
        self.advance(seconds);
        self.turn = next_path * Quat::from_rotation_x(self.alpha());

        // Calibrate parasite drag against level speeds. Induced drag rises
        // with lift squared and falls with dynamic pressure.
        let power = if stick.boost { 2. } else { stick.throttle.clamp(0., 1.) };
        self.power += (power - self.power) * quick(2.4);
        let level = |v: f32| plane.thrust * air * (v / plane.top).powi(2) + INDUCED / (air * (v / plane.stall).powi(2));
        let dry = level(plane.cruise);
        let thrust = dry * self.power.min(1.) + (level(plane.top) - dry) * (self.power - 1.).max(0.);
        let ceiling = 1. - smooth(CEILING * 0.8, CEILING * 1.15, self.at.y);
        let drag = (speed / plane.top).powi(2);
        let induced = INDUCED * (self.lift.powi(2) + self.side.powi(2)) / q.max(0.01);
        let brake = if stick.brake { air * (speed / 220.).powi(2) } else { 0. };
        // Broadside drag and the shrinking forward component of thrust
        // bleed airspeed while momentum carries the aircraft forward.
        let broadside = 0.00022 * air * (speed * alpha.sin()).powi(2);
        let gain = thrust * ceiling * alpha.cos() - plane.thrust * air * drag - induced - brake - broadside;
        // In a Cobra, drag also presses the pilot into the seat.
        self.normal = self.lift * alpha.cos() - gain * alpha.sin();
        let next = next_path * Vec3::NEG_Z;
        let gravity = (forward.y + next.y) * 0.5;
        let speed = speed + GRAVITY * (gain - gravity) * seconds;
        // At the apex of an exactly vertical climb the flight path can reverse.
        if speed < 0. {
            self.turn *= Quat::from_rotation_x(std::f32::consts::PI);
        }
        let velocity = next * speed;
        self.at += (self.velocity + velocity) * (0.5 * seconds);
        self.velocity = velocity;
        stick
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
    let up = flight.turn.inverse() * Vec3::Y;
    // Keep pulling through a reversal. If exactly behind, break to the right.
    let mut error = local.truncate();
    if local.z > 0. {
        error = error.normalize_or(glam::Vec2::X);
    }
    // Point the lift vector into the turn, allowing one g for gravity.
    // Close to the target, use the rudder and level the wings.
    let demand = (error * 36.).clamp_length_max(8.);
    let bank = (demand.x + up.x).atan2((demand.y + up.y).max(0.1));
    let level = up.x.atan2(up.y);
    let turning = smooth(0.015, 0.14, error.length());
    let tilt = bank * turning + level * (1. - turning);
    stick.roll = (tilt * 1.6 + flight.rates.z * 0.16).clamp(-1., 1.);
    stick.pitch = (error.y * 6.5 + error.x.abs() * 0.3).clamp(-1., 1.);
    stick.yaw = (error.x * 14. + up.x).clamp(-1., 1.);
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
    fn level_turns_match_the_load_and_airspeed() {
        // At 60 degrees of bank, two g hold altitude and sqrt(3) g turn the plane.
        let plane = &PLANES[0];
        let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 250.);
        f.turn = Quat::from_rotation_z(-60_f32.to_radians());
        f.lift = 2.;
        let stick = Stick { throttle: 1., pitch: 1. / (plane.max_g - 1.), ..Stick::default() };
        fly(&mut f, plane, stick, 2.);
        let expected = 2. * GRAVITY * 3_f32.sqrt() / 250.;
        assert!((f.forward().angle_between(Vec3::NEG_Z) - expected).abs() < 0.002);
        assert!(f.forward().x > 0. && (f.at.y - 1000.).abs() < 0.1);
    }

    #[test]
    fn corner_speed_gives_the_peak_rate_on_every_airframe() {
        for plane in &PLANES {
            let at_speed = |fraction: f32| {
                let speed = plane.corner_speed(0.) * fraction;
                let mut f = Flight::new(Vec3::ZERO, Vec3::NEG_Z, speed);
                let n = (speed / plane.stall).powi(2).min(plane.max_g);
                f.turn = Quat::from_rotation_z(-(1. / n).acos());
                f.lift = plane.max_g;
                f.step(plane, &Stick { pitch: 1., ..Stick::default() }, 1. / 60.);
                assert!((f.load() - n).abs() < 0.001);
                assert!(f.forward().y.abs() < 0.0001);
                f.rates.truncate().length()
            };
            let peak = at_speed(1.);
            assert!((peak - plane.peak_turn_rate()).abs() < 0.001);
            assert!(at_speed(0.75) < peak && at_speed(1.25) < peak);
        }
    }

    #[test]
    fn stalls_and_negative_g_respect_the_envelope() {
        for plane in &PLANES {
            let mut f = Flight::new(Vec3::Y * 5000., Vec3::NEG_Z, plane.stall);
            assert!(plane.stall_speed(f.at.y) > 1.25 * plane.stall);
            fly(&mut f, plane, Stick { pitch: 1., ..Stick::default() }, 1.);
            assert!(f.velocity.y < -2. && f.load() < 1.);
            let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, plane.cruise);
            fly(&mut f, plane, Stick { pitch: -1., ..Stick::default() }, 2.);
            assert!((f.load() - plane.min_g).abs() < 0.01);
        }
    }

    #[test]
    fn fast_dives_and_lower_g_limits_need_earlier_warnings() {
        let dive = |speed| Flight::new(Vec3::Y * 3000., Vec3::new(0., -1., -1.), speed);
        let fast = dive(380.).pull_up_time(&PLANES[0]);
        assert!(fast > dive(240.).pull_up_time(&PLANES[0]));
        assert!(dive(380.).pull_up_time(&PLANES[9]) > fast);
    }

    #[test]
    fn releasing_the_stick_does_not_level_the_wings() {
        for plane in &PLANES {
            let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, plane.cruise);
            f.turn = Quat::from_rotation_z(-1.);
            fly(&mut f, plane, Stick::default(), 2.);
            assert!(f.right().y < -0.8 && f.forward().x > 0. && f.velocity.y < 0.);
        }
    }

    #[test]
    fn a_vertical_stall_falls_back_to_earth() {
        let mut f = Flight::new(Vec3::Y * 3000., Vec3::Y, 20.);
        fly(&mut f, &PLANES[0], Stick::default(), 5.);
        assert!(f.velocity.y < -15. && f.at.y < 3000.);
        assert!(f.forward().dot(f.velocity.normalize()) > 0.999);
    }

    #[test]
    fn the_airbrake_costs_energy_without_increasing_lift() {
        let plane = &PLANES[8];
        let start = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 280.);
        let (mut clean, mut braking) = (start, start);
        let stick = Stick { pitch: 1., ..Stick::default() };
        fly(&mut clean, plane, stick, 1.);
        fly(&mut braking, plane, Stick { brake: true, ..stick }, 1.);
        assert!(clean.speed() - braking.speed() > 10.);
        assert!((clean.load() - braking.load()).abs() < 0.01);
    }

    #[test]
    fn every_plane_reaches_its_speeds() {
        for plane in &PLANES {
            let mut flight = Flight::new(vec3(0., 1000., 0.), Vec3::X, 200.);
            let mut stick = Stick { throttle: 1., ..Stick::default() };
            fly(&mut flight, plane, stick, 150.);
            assert!((flight.speed() - plane.cruise).abs() < 8., "{} {}", plane.name, flight.speed());
            stick.boost = true;
            fly(&mut flight, plane, stick, 150.);
            assert!((flight.speed() - plane.top).abs() < 8., "{} {}", plane.name, flight.speed());
        }
    }

    #[test]
    fn controls_do_what_they_say() {
        let start = Flight::new(vec3(0., 1000., 0.), Vec3::NEG_Z, 200.);
        let after = |stick| {
            let mut flight = start;
            fly(&mut flight, &PLANES[0], stick, 0.7);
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
            // A reversal at altitude can take well over ten seconds.
            for _ in 0..1200 {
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
