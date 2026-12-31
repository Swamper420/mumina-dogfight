//! How planes fly, for players and bots alike. The nose and the way a plane goes are two things: air
//! that meets the wings at an angle makes lift, and only that bends the way it goes. The stick asks a
//! flight computer for g, or when slow for an angle, and the computer moves the nose to get it.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3, vec3};

use crate::planes::Plane;
use crate::{CEILING, smooth};

pub const GRAVITY: f32 = 9.80665;
/// Sideways, with the rudder all the way.
const RUDDER_G: f32 = 0.95;
/// The most a rudder turns the nose out of the wind, in radians.
pub const SLIP: f32 = 0.16;
/// Induced drag as a fraction of weight at the one-g stall.
const INDUCED: f32 = 0.16;
/// Side force for each radian of slip, compared to the most lift the wings can make.
const KEEL: f32 = 0.55;
/// Longest step in seconds. Angles change quickly.
const STEP: f32 = 1. / 110.;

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

/// Lift compared to the most there can be, for an angle compared to the one that gives it. Past that
/// the air lets go, and the wings only work like a plank.
fn lift(part: f32, angle: f32) -> f32 {
    let holds = part.clamp(-1., 1.);
    let holds = 1.5 * holds - 0.5 * holds.powi(3);
    let loose = stalled(part);
    holds * (1. - loose) + 0.7 * (2. * angle).sin() * loose
}

/// The other way round, below the stall.
fn part_for(lift: f32) -> f32 {
    2. * (lift.clamp(-1., 1.).asin() / 3.).sin()
}

/// How much of the air has let go of the wings.
fn stalled(part: f32) -> f32 {
    smooth(1.05, 2., part.abs())
}

/// Near the speed of sound the air resists more.
fn wave(mach: f32) -> f32 {
    1. + 0.35 * smooth(0.9, 1.08, mach)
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
    /// How the plane turns around its own axes, in radians per second.
    pub rates: Vec3,
    /// How hard the engines push, from 0 to 1, and to 2 with the afterburner.
    pub power: f32,
    /// How the way it goes bends, around the same axes.
    pub(crate) bend: Vec3,
    normal: f32,
    strain: f32,
    clock: f32,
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
            bend: Vec3::ZERO,
            normal: (turn * Vec3::Y).y,
            strain: 0.,
            clock: 0.,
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

    /// Which way it goes.
    fn along(&self) -> Vec3 {
        if self.velocity.length_squared() > 1. { self.velocity.normalize() } else { self.forward() }
    }

    /// Angle of attack: how far the nose is above the way it goes, in radians.
    #[must_use]
    pub fn alpha(&self) -> f32 {
        let way = self.turn.inverse() * self.along();
        (-way.y).atan2(-way.z)
    }

    /// Sideslip: how far the nose is to the left of the way it goes.
    #[must_use]
    pub fn slip(&self) -> f32 {
        (self.turn.inverse() * self.along()).x.clamp(-1., 1.).asin()
    }

    /// Angle of attack compared to the one with the most lift. The wings shake shortly before 1.
    #[must_use]
    pub fn strain(&self) -> f32 {
        self.strain
    }

    /// How quickly the way it goes changes, in radians per second.
    #[must_use]
    pub fn turning(&self) -> f32 {
        self.bend.length()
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
        (1. + roll + pull).clamp(2.4, 10.)
    }

    /// The plane as it would be with its nose exactly where it goes.
    #[must_use]
    pub fn path(&self) -> Quat {
        (Quat::from_rotation_arc(self.forward(), self.along()) * self.turn).normalize()
    }

    /// Return the controls actually used, including any maneuver inputs.
    pub fn step(&mut self, plane: &Plane, input: &Stick, seconds: f32) -> Stick {
        let parts = (seconds / STEP).ceil().max(1.);
        let mut stick = *input;
        for _ in 0..parts as u32 {
            stick = self.commands(input);
            self.fly(plane, &stick, seconds / parts);
        }
        stick
    }

    fn fly(&mut self, plane: &Plane, stick: &Stick, seconds: f32) {
        let quick = |rate: f32| 1. - (-rate * seconds).exp();
        let speed = self.speed();
        let along = self.along();
        let (alpha, slip) = (self.alpha(), self.slip());
        let air = density(self.at.y);
        let mach = speed / sound_speed(self.at.y);
        let most_alpha = plane.alpha.to_radians();
        let part = alpha / most_alpha;
        self.clock += seconds;
        self.strain = part.abs();

        // Dynamic pressure relative to the one-g stall. Below corner speed
        // the wings run out of lift before the airframe reaches its g limit.
        let q = air * (speed / plane.stall).powi(2);
        // Shocks on the wings take some of the lift.
        let wings = q * (1. - 0.22 * smooth(0.92, 1.25, mach));

        // Calibrate drag against level speeds.
        let power = if stick.boost { 2. } else { stick.throttle.clamp(0., 1.) };
        self.power += (power - self.power) * quick(2.4);
        let sound = sound_speed(self.at.y);
        let parasite =
            |v: f32| plane.thrust * air * (v / plane.top).powi(2) * wave(v / sound) / wave(plane.top / sound);
        let level = |v: f32| parasite(v) + INDUCED / (air * (v / plane.stall).powi(2));
        let dry = level(plane.cruise);
        let thrust = dry * self.power.min(1.) + (level(plane.top) - dry) * (self.power - 1.).max(0.);
        let thrust = thrust * (1. - smooth(CEILING * 0.8, CEILING * 1.15, self.at.y));

        // ---- Forces, in multiples of the weight ----
        let right = self.right();
        let lift_way = right.cross(along).normalize_or(self.up());
        let side_way = along.cross(lift_way);
        let wing = wings * lift(part, alpha);
        let loose = stalled(part);
        // Drag rises with lift squared, and like that of a barn door once the air lets go.
        let induced = INDUCED * wing.powi(2) * (1. - loose) / q.max(0.01);
        let door = 0.85 * q * alpha.sin().powi(2) * loose + 1.1 * q * slip.sin().powi(2);
        let brake = if stick.brake { air * (speed / 220.).powi(2) } else { 0. };
        let drag = parasite(speed) + induced + door + brake;
        let force = lift_way * wing - side_way * (KEEL * q * slip.sin()) + self.forward() * thrust - along * drag;
        self.normal = force.dot(self.up());
        let pull = (force - Vec3::Y) * GRAVITY;
        let bend = self.turn.inverse() * (along.cross(pull) / speed.max(20.));
        self.bend = bend;

        // ---- What the flight computer wants ----
        let max = wings.min(plane.max_g);
        let min = (-0.55 * wings).max(plane.min_g);
        // With the stick let go it flies straight on, and lowers its nose before it stalls.
        let trim = along.with_y(0.).length().min(0.8 * max);
        let pitch = stick.pitch.clamp(-1., 1.);
        let demand = trim + pitch * if pitch >= 0. { max - trim } else { trim - min };
        // The engines carry a part of it when the nose is high.
        let demand = (demand - thrust * alpha.sin()).clamp(min, max);
        let (rears, rearing) = self.rearing(seconds);
        let wanted = part_for(demand / wings.max(0.01)) * most_alpha + rears;
        let off = (wanted - alpha + PI).rem_euclid(TAU) - PI;

        // Rudders need air to work with. Nozzles that turn only need thrust.
        let bite = q / (q + 0.8);
        let bite = if plane.vectors { bite.max(0.55 * (thrust / plane.thrust).min(1.)) } else { bite };
        let turning = if rearing != 0. || rears > 0. { 16. } else { 6.5 };
        let nose_up = (off * turning).clamp(-1.5, 1.5) + rearing;

        // A pilot only slips as far as the plane can take.
        let most_slip = (RUDDER_G / (KEEL * q.max(0.01))).min(SLIP);
        let nose_right = 4. * (slip + stick.yaw.clamp(-1., 1.) * most_slip);

        // Rolls around the way it goes, not around its own length, so that the angle stays what it is.
        // The harder the wings work, the slower.
        let supple = smooth(0., 5., q) * (1. - 0.32 * smooth(260., 450., speed));
        let roll = plane.roll * (0.25 + 0.75 * supple) * (1. - 0.5 * smooth(0.45, 1., part.abs()));
        let mut roll = -stick.roll.clamp(-1., 1.) * roll;
        // Older ones rock from wing to wing near the stall.
        let rocks = plane.rocks * smooth(0.82, 1.02, part) * smooth(2.5, 1.2, part);
        roll += rocks * ((self.clock * 5.1).sin() + 0.5 * (self.clock * 8.7).sin());

        let around = -(self.turn.inverse() * along);
        let goal = bend + around * roll + vec3(nose_up, -nose_right, 0.);
        let goal = goal.clamp_length_max(6.);
        // Without air or thrust the plane goes on tumbling as it was.
        let slow = vec3(13., 8., 11.) * bite;
        self.rates += (goal - self.rates) * vec3(quick(slow.x), quick(slow.y), quick(slow.z));

        self.advance(seconds);
        self.turn = (self.turn * Quat::from_scaled_axis(self.rates * seconds)).normalize();
        let velocity = self.velocity + pull * seconds;
        self.at += (self.velocity + velocity) * (0.5 * seconds);
        self.velocity = velocity;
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
    use super::*;
    use crate::planes::PLANES;

    fn fly(flight: &mut Flight, plane: &Plane, stick: Stick, seconds: f32) {
        for _ in 0..(seconds * 60.) as u32 {
            flight.step(plane, &stick, 1. / 60.);
        }
    }

    /// Banked so that this load holds the height.
    fn turning(plane: &Plane, speed: f32, load: f32) -> Flight {
        let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, speed);
        f.turn = Quat::from_rotation_z(-(1. / load).acos());
        // As if it had been turning for a while.
        let wings = density(1000.) * (speed / plane.stall).powi(2);
        f.turn *= Quat::from_rotation_x(part_for(load / wings) * plane.alpha.to_radians());
        f
    }

    #[test]
    fn level_turns_match_the_load_and_airspeed() {
        // At 60 degrees of bank, two g hold altitude and sqrt(3) g turn the plane.
        let plane = &PLANES[0];
        let mut f = turning(plane, 250., 2.);
        let stick = Stick { throttle: 1., pitch: 1. / (plane.max_g - 1.), ..Stick::default() };
        fly(&mut f, plane, stick, 2.);
        let expected = 2. * GRAVITY * 3_f32.sqrt() / 250.;
        let way = f.velocity.with_y(0.).normalize();
        assert!((way.angle_between(Vec3::NEG_Z) - expected).abs() < 0.03, "{}", way.angle_between(Vec3::NEG_Z));
        assert!(way.x > 0. && (f.at.y - 1000.).abs() < 12., "{}", f.at.y);
    }

    #[test]
    fn corner_speed_gives_the_peak_rate_on_every_airframe() {
        for plane in &PLANES {
            let at_speed = |fraction: f32| {
                let speed = plane.corner_speed(1000.) * fraction;
                let n = (density(1000.) * (speed / plane.stall).powi(2)).min(plane.max_g);
                let mut f = turning(plane, speed, n);
                let mut most = 0_f32;
                for _ in 0..30 {
                    f.step(plane, &Stick { pitch: 1., throttle: 1., ..Stick::default() }, 1. / 60.);
                    most = most.max(f.turning());
                }
                most
            };
            let peak = at_speed(1.);
            let ideal = GRAVITY * (plane.max_g.powi(2) - 1.).sqrt() / plane.corner_speed(1000.);
            assert!((peak / ideal - 1.).abs() < 0.10, "{} {peak} {ideal}", plane.name);
            assert!(at_speed(0.75) < peak && at_speed(1.3) < peak, "{}", plane.name);
        }
    }

    #[test]
    fn the_nose_leads_and_the_plane_follows() {
        let plane = &PLANES[0];
        let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 200.);
        fly(&mut f, plane, Stick { throttle: 1., ..Stick::default() }, 2.);
        // Slow planes hold their noses higher in level flight.
        let level = f.alpha().to_degrees();
        assert!((1. ..4.).contains(&level), "{level}");
        assert!(f.velocity.normalize().y.abs() < 0.02 && (f.load() - 1.).abs() < 0.1);
        fly(&mut f, plane, Stick { throttle: 1., pitch: 1., ..Stick::default() }, 0.5);
        assert!(f.forward().y > f.velocity.normalize().y + 0.15);
        assert!(f.strain() < 1.05, "the computer keeps it from stalling: {}", f.strain());
        // The rudder turns the nose at once and the flight path later.
        let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 200.);
        fly(&mut f, plane, Stick { throttle: 1., yaw: 1., ..Stick::default() }, 0.8);
        assert!(f.forward().x > f.velocity.normalize().x + 0.05 && f.velocity.x > 0.);
    }

    #[test]
    fn stalls_and_negative_g_respect_the_envelope() {
        for plane in &PLANES {
            let mut f = Flight::new(Vec3::Y * 5000., Vec3::NEG_Z, plane.stall);
            assert!(plane.stall_speed(f.at.y) > 1.25 * plane.stall);
            fly(&mut f, plane, Stick { pitch: 1., ..Stick::default() }, 1.);
            assert!(f.velocity.y < -2. && f.load() < 1.);
            let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, plane.cruise);
            let mut least = 0_f32;
            for _ in 0..60 {
                f.step(plane, &Stick { pitch: -1., ..Stick::default() }, 1. / 60.);
                least = least.min(f.load());
            }
            assert!((least - plane.min_g).abs() < 0.4, "{} {least}", plane.name);
        }
    }

    #[test]
    fn it_flies_the_same_at_any_frame_rate() {
        let after = |rate: u32| {
            let mut f = Flight::new(Vec3::Y * 2000., Vec3::NEG_Z, 240.);
            for i in 0..4 * rate {
                let t = i as f32 / rate as f32;
                let stick = Stick {
                    pitch: 0.8,
                    roll: if t < 0.5 { 1. } else { 0. },
                    throttle: 1.,
                    boost: true,
                    ..Stick::default()
                };
                f.step(&PLANES[0], &stick, 1. / rate as f32);
            }
            f
        };
        let (slow, fast) = (after(24), after(240));
        assert!(slow.at.distance(fast.at) < 25., "{}", slow.at.distance(fast.at));
        assert!(slow.forward().angle_between(fast.forward()) < 0.06);
    }

    #[test]
    #[ignore = "prints how the planes do"]
    fn planes_in_numbers() {
        for plane in &PLANES {
            let boost = Stick { throttle: 1., boost: true, ..Stick::default() };
            // Seconds until 90% of the load.
            let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, plane.corner_speed(1000.));
            fly(&mut f, plane, Stick { throttle: 0.6, ..Stick::default() }, 1.);
            let mut wait = 0.;
            while f.load() < plane.max_g * 0.9 && wait < 3. {
                f.step(plane, &Stick { pitch: 1., ..boost }, 1. / 120.);
                wait += 1. / 120.;
            }
            let peak = f.turning().to_degrees();
            let alpha = f.alpha().to_degrees();
            // The best turn it can go on with.
            let mut best = (0., 0.);
            for v in (90..340).step_by(5) {
                let v = v as f32;
                let wings = density(1000.) * (v / plane.stall).powi(2);
                for n in 10..(wings.min(plane.max_g) * 10.) as i32 {
                    let n = n as f32 / 10.;
                    let mut f = turning(plane, v, n.max(1.01));
                    f.power = 2.;
                    f.fly(plane, &boost, 0.001);
                    let before = f.speed();
                    f.fly(plane, &boost, 0.001);
                    let rate = GRAVITY * (n * n - 1.).max(0.).sqrt() / v;
                    if f.speed() >= before && rate > best.0 {
                        best = (rate, v);
                    }
                }
            }
            let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 150.);
            f.power = 2.;
            let mut speeds = 0.;
            while f.speed() < 300. && speeds < 60. {
                f.step(plane, &boost, 1. / 60.);
                speeds += 1. / 60.;
            }
            let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, plane.corner_speed(1000.) * 1.15);
            fly(&mut f, plane, Stick { pitch: 1., ..boost }, 6.);
            println!(
                "{:18} onset {wait:.2} s, peak {peak:.1} deg/s at {alpha:.0} deg, sustained {:.1} deg/s at {:.0} m/s, 150-300 in {speeds:.1} s, 6 s of pulling leave {:.0} of {:.0} m/s",
                plane.name,
                best.0.to_degrees(),
                best.1,
                f.speed(),
                plane.corner_speed(1000.) * 1.15,
            );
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
        // It slides down on its tail first, and the air turns it around once there is enough of it.
        let mut f = Flight::new(Vec3::Y * 3000., Vec3::Y, 20.);
        fly(&mut f, &PLANES[0], Stick::default(), 3.);
        assert!(f.velocity.y < 0. && f.forward().dot(f.velocity.normalize()) < 0.9);
        fly(&mut f, &PLANES[0], Stick::default(), 6.);
        assert!(f.velocity.y < -15. && f.at.y < 3000.);
        assert!(f.forward().dot(f.velocity.normalize()) > 0.9, "{}", f.alpha().to_degrees());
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
        assert!((clean.load() - braking.load()).abs() < 0.8, "{} {}", clean.load(), braking.load());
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
