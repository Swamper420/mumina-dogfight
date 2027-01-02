//! Modern 6-DoF Fly-By-Wire fighter flight model, shared by players and bots.
//!
//! Easy to learn, hard to master:
//! - Digital fly-by-wire (FBW) keeps normal flight crisp, coordinated, and protected against
//!   unintentional spins, letting pilots focus on dogfighting.
//! - Holding Airbrake + Pitch engages **High-G / AoA-Drift** turns: bleeding speed into corner
//!   speed and relaxing the AoA limiter (with post-stall vectoring on TVC jets) to snap the nose
//!   inside tight one-circle fights.
//! - Structural and subsystem [`Damage`] physically affects lift, drag, roll trim, yaw stability,
//!   pitch authority, hydraulics, and engine thrust—while FBW fights to keep a crippled jet
//!   flyable enough to limp home or score one last kill.
//! - Ground effect cushions low-altitude skimming, variable-sweep wings reshape the F-14's
//!   envelope, and pilot G-tolerance rewards unloading between sustained high-G pulls.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3, vec3};

use crate::damage::Damage;
use crate::planes::Plane;
use crate::{CEILING, smooth};

pub const GRAVITY: f32 = 9.80665;
/// Sideways, with the rudder all the way.
const RUDDER_G: f32 = 1.35;
/// The most a rudder turns the nose out of the wind, in radians.
pub const SLIP: f32 = 0.20;
/// Induced drag as a fraction of weight at the one-g stall.
const INDUCED: f32 = 0.16;
/// Side force for each radian of slip, compared to the most lift the wings can make.
const KEEL: f32 = 0.58;
/// Longest physics substep in seconds.
const STEP: f32 = 1. / 120.;

/// Standard atmosphere below the tropopause.
fn temperature_ratio(height: f32) -> f32 {
    1. - 0.00002256 * height.clamp(0., 11_000.)
}

#[must_use]
pub fn sound_speed(height: f32) -> f32 {
    340.3 * temperature_ratio(height).sqrt()
}

/// Approximate tropospheric density relative to sea level.
fn density(height: f32) -> f32 {
    temperature_ratio(height).powf(4.256)
}

/// Smooth aerodynamic lift curve: attached lift up to stall (`|part| == 1`),
/// followed by post-stall vortex/flat-plate separation.
fn lift(part: f32, angle: f32, canards: bool) -> f32 {
    let holds = part.clamp(-1., 1.);
    // Exact cubic matches `part_for` so hands-off 1G trim is spotless on every airframe.
    let shape = 1.5 * holds - 0.5 * holds.powi(3);
    let loose = stalled(part);
    // Close-coupled canards re-energize the boundary layer for stronger post-stall vortex lift.
    let post = if canards { 0.82 } else { 0.72 } * (2. * angle).sin();
    shape * (1. - loose) + post * loose
}

/// Inverse of the attached lift curve below stall.
fn part_for(lift: f32) -> f32 {
    2. * (lift.clamp(-1., 1.).asin() / 3.).sin()
}

/// How much of the airflow has separated from the wings (0 attached .. 1 deep stall).
fn stalled(part: f32) -> f32 {
    smooth(1.06, 2.05, part.abs())
}

/// Light transonic wave-drag bump around Mach 1 (keeps crossing the sound barrier punchy, not sluggish).
fn wave(mach: f32) -> f32 {
    1. + 0.14 * smooth(0.92, 1.06, mach)
}

/// Environmental conditions around the aircraft for a physics step.
#[derive(Clone, Copy, Debug)]
pub struct Env {
    /// Clearance above local terrain or sea surface, in metres.
    pub agl: f32,
    /// Atmospheric turbulence intensity (`0.0` calm .. `1.0` storm/cloud gusts).
    pub turbulence: f32,
}

impl Default for Env {
    fn default() -> Self {
        Self { agl: 1000., turbulence: 0. }
    }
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
    /// Angular velocity around the aircraft's own axes (pitch, yaw, roll), in rad/s.
    pub rates: Vec3,
    /// Engine spool: 0..=1 dry military thrust, 1..=2 afterburner.
    pub power: f32,
    /// Live airframe structural & subsystem damage state.
    pub damage: Damage,
    /// Flight-path curvature around body axes, in rad/s.
    pub(crate) bend: Vec3,
    normal: f32,
    strain: f32,
    clock: f32,
    /// Pilot positive-G stamina (1.0 fresh .. 0.0 blackout/G-LOC).
    g_tolerance: f32,
    /// Remaining unconscious G-LOC blackout duration in seconds (controls go slack until recovered).
    gloc_timer: f32,
    /// Pilot negative-G redout intensity (0.0 none .. 1.0 severe).
    redout: f32,
    /// High-G / G-Limiter Override engagement (0.0 normal FBW .. 1.0 active paddle-switch over-pull).
    high_g: f32,
    /// Airframe structural over-G fatigue accumulation (0.0 .. 1.0).
    over_g_stress: f32,
    /// Latched event when structural over-G fatigue triggers airframe stress damage.
    over_g_event: bool,
    /// Variable-sweep wing factor for the F-14 (0.0 forward .. 1.0 swept back).
    sweep: f32,
    /// Smoothed airspeed trend (m/s²), positive when accelerating, negative when bleeding energy.
    energy_rate: f32,
    /// Ground-effect cushion factor (0.0 free air .. 1.0 skimming surface).
    ground_effect: f32,
    /// Live engine sputter intensity (0.0 smooth .. 1.0 coughing).
    sputter: f32,
    /// Cached aero buffet intensity (0..1) from high-AoA, High-G, turbulence, and damage.
    buffet: f32,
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
            damage: Damage::PRISTINE,
            bend: Vec3::ZERO,
            normal: (turn * Vec3::Y).y,
            strain: 0.,
            clock: 0.,
            g_tolerance: 1.,
            gloc_timer: 0.,
            redout: 0.,
            high_g: 0.,
            over_g_stress: 0.,
            over_g_event: false,
            sweep: 0.,
            energy_rate: 0.,
            ground_effect: 0.,
            sputter: 0.,
            buffet: 0.,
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

    /// Angle of attack: how far the nose is above the flight path, in radians.
    #[must_use]
    pub fn alpha(&self) -> f32 {
        let way = self.turn.inverse() * self.along();
        (-way.y).atan2(-way.z)
    }

    /// Sideslip: how far the nose is to the left of the flight path, in radians.
    #[must_use]
    pub fn slip(&self) -> f32 {
        (self.turn.inverse() * self.along()).x.clamp(-1., 1.).asin()
    }

    /// Angle of attack compared to the maximum-lift angle. Wings buffet approaching 1.
    #[must_use]
    pub fn strain(&self) -> f32 {
        self.strain
    }

    /// How quickly the flight path turns, in radians per second.
    #[must_use]
    pub fn turning(&self) -> f32 {
        self.bend.length()
    }

    /// Pilot positive-G stamina remaining (`1.0` fresh .. `0.0` blackout).
    #[must_use]
    pub fn g_tolerance(&self) -> f32 {
        self.g_tolerance
    }

    /// True while the pilot is unconscious from G-LOC (controls go slack until recovery).
    #[must_use]
    pub fn gloc(&self) -> bool {
        self.gloc_timer > 0.
    }

    /// Airframe structural over-G fatigue level (`0.0` safe .. `1.0` structural crack).
    #[must_use]
    pub fn over_g_stress(&self) -> f32 {
        self.over_g_stress
    }

    /// Consumes a latched structural over-G fatigue event (true once per overload threshold).
    pub fn take_over_g_event(&mut self) -> bool {
        std::mem::take(&mut self.over_g_event)
    }

    /// Positive-G grey-out / tunnel-vision / full pitch-black G-LOC veil (`0.0` clear .. `1.0` pitch black).
    #[must_use]
    pub fn blackout(&self) -> f32 {
        if self.gloc_timer > 0. {
            return (0.88 + 0.12 * smooth(0., 0.45, self.gloc_timer)).clamp(0., 1.);
        }
        let immediate = smooth(8.4, 12.6, self.normal) * 0.34;
        let sustained = smooth(0.55, 0.0, self.g_tolerance) * 0.88;
        immediate.max(sustained).clamp(0., 0.90)
    }

    /// Negative-G redout veil (`0.0` clear .. `1.0` severe redout).
    #[must_use]
    pub fn redout(&self) -> f32 {
        self.redout
    }

    /// High-G / AoA-Drift engagement (`0.0` .. `1.0`).
    #[must_use]
    pub fn high_g(&self) -> f32 {
        self.high_g
    }

    /// Live airspeed rate of change in m/s² (for HUD energy/speed trend).
    #[must_use]
    pub fn energy_rate(&self) -> f32 {
        self.energy_rate
    }

    /// Live variable-sweep wing position (`0.0` forward .. `1.0` swept).
    #[must_use]
    pub fn sweep(&self) -> f32 {
        self.sweep
    }

    /// Ground-effect intensity (`0.0` free air .. `1.0` skimming low).
    #[must_use]
    pub fn ground_effect(&self) -> f32 {
        self.ground_effect
    }

    /// Engine compressor sputter intensity (`0.0` smooth .. `1.0` coughing).
    #[must_use]
    pub fn sputter(&self) -> f32 {
        self.sputter
    }

    /// Combined aerodynamic + structural damage buffet (`0.0` .. `1.0`).
    #[must_use]
    pub fn buffet(&self) -> f32 {
        self.buffet
    }

    /// Apply a physical ballistic or explosion shock impulse to the aircraft.
    /// `vel_kick` is in world m/s; `rate_kick` is in local body rad/s (pitch, yaw, roll).
    pub fn impulse(&mut self, vel_kick: Vec3, rate_kick: Vec3) {
        self.velocity += vel_kick.clamp_length_max(32.);
        self.rates = (self.rates + rate_kick.clamp_length_max(2.6)).clamp_length_max(6.);
    }

    /// Time to impact at which to warn about a dive. Accounts for current damage to lift/roll.
    #[must_use]
    pub fn pull_up_time(&self, plane: &Plane) -> f32 {
        let sink = -self.velocity.y;
        if sink <= 0. {
            return 2.4;
        }
        let fx = self.damage.effects(plane.fbw);
        let speed = self.speed();
        let lift = ((speed / plane.stall_speed(self.at.y)).powi(2) * fx.lift_scale).min(plane.max_g);
        let horizontal = self.velocity.with_y(0.).length() / speed.max(1.);
        let roll_rate = (plane.roll * fx.roll_left.min(fx.roll_right)).max(0.8);
        let roll = self.right().y.atan2(self.up().y).abs() / roll_rate;
        let pull = sink / (GRAVITY * (lift - 1.).max(0.5) * (1. + horizontal));
        (1. + roll + pull).clamp(2.4, 10.)
    }

    /// The plane as it would be with its nose exactly where it goes.
    #[must_use]
    pub fn path(&self) -> Quat {
        (Quat::from_rotation_arc(self.forward(), self.along()) * self.turn).normalize()
    }

    /// Advance the flight model in clean, high-altitude air.
    pub fn step(&mut self, plane: &Plane, input: &Stick, seconds: f32) -> Stick {
        self.step_env(plane, input, Env::default(), seconds)
    }

    /// Advance the flight model with local altitude clearance and turbulence.
    /// Returns the controls actually applied (including any active maneuver).
    pub fn step_env(&mut self, plane: &Plane, input: &Stick, env: Env, seconds: f32) -> Stick {
        let parts = (seconds / STEP).ceil().max(1.);
        let dt = seconds / parts;
        let mut stick = *input;
        for _ in 0..parts as u32 {
            stick = self.commands(input);
            self.fly(plane, &stick, env, dt);
        }
        stick
    }

    fn fly(&mut self, plane: &Plane, stick: &Stick, env: Env, seconds: f32) {
        let quick = |rate: f32| 1. - (-rate * seconds).exp();
        let speed = self.speed();
        let along = self.along();
        let (alpha, slip) = (self.alpha(), self.slip());
        let air = density(self.at.y);
        let sound = sound_speed(self.at.y);
        let mach = speed / sound;
        self.clock += seconds;

        let fx = self.damage.effects(plane.fbw);

        // ---- Variable-sweep wings (F-14 Tomcat) ----
        let sweep_goal = if plane.sweep { smooth(0.58, 0.94, mach) } else { 0. };
        self.sweep += (sweep_goal - self.sweep) * quick(2.8);
        // Unswept wings add low-speed lift; swept wings slice through transonic shock drag.
        let sweep_lift = if plane.sweep { 1.04 - 0.09 * self.sweep } else { 1. };
        let sweep_wave = if plane.sweep { 1. - 0.28 * self.sweep } else { 1. };

        // ---- Ground effect (skimming within ~2.2 wingspans of terrain/sea) ----
        let span = (plane.tip.x * 2.).max(8.);
        let ge = smooth(span * 2.2, span * 0.22, env.agl.max(0.)) * smooth(45., 110., speed);
        self.ground_effect = ge;
        let ge_lift = 1. + 0.14 * ge;
        let ge_induced = 1. - 0.30 * ge;

        // ---- High-G Turn / G-Limiter Override (Paddle Switch) ----
        // Holding Airbrake + strong Pitch pull/push overrides the standard FBW G-limiter (+36% G
        // authority, up to ~12+ G on 9 G jets) and relaxes the AoA limiter at the cost of rapid
        // speed bleed, intense pilot blackout/redout, and structural over-G stress!
        let wants_high_g = self.run.is_none()
            && self.gloc_timer <= 0.
            && stick.brake
            && stick.pitch.abs() > 0.35
            && speed > plane.stall_speed(self.at.y) * 1.10;
        let high_g_goal = f32::from(u8::from(wants_high_g));
        self.high_g += (high_g_goal - self.high_g) * quick(if wants_high_g { 7.5 } else { 5.5 });

        let most_alpha = plane.alpha.to_radians();
        let part = alpha / most_alpha;
        self.strain = part.abs();

        // ---- Dynamic pressure & light transonic lift shift ----
        let q = air * (speed / plane.stall).powi(2);
        let transonic_lift = 1. - 0.08 * sweep_wave * smooth(0.95, 1.25, mach);
        let wings = q * transonic_lift * sweep_lift * ge_lift * fx.lift_scale;

        // ---- Engine spool, afterburner detent & damage sputter ----
        let dry_cmd = stick.throttle.clamp(0., 1.);
        let want_power = if stick.boost { 1. + fx.boost_scale } else { dry_cmd };
        // Afterburner lights crisply; dry spool is smooth and weighty.
        let spool_rate = if want_power > self.power { if want_power > 1. { 3.8 } else { 2.7 } } else { 3.1 };
        self.power += (want_power - self.power) * quick(spool_rate);

        // Damaged engines cough intermittently, briefly dipping thrust & flickering flames.
        let sputter_wave = ((self.clock * 11.3).sin() * (self.clock * 4.7 + 1.1).sin()).max(0.);
        let sputter = fx.sputter_chance * smooth(0.32, 0.85, sputter_wave) * smooth(0.15, 0.8, self.power);
        self.sputter = sputter;

        let wave_mod = |m: f32| 1. + (wave(m) - 1.) * sweep_wave;
        // Arcade-consistent speed & acceleration: sea-level vs high-altitude air density never
        // hampers thrust, acceleration, or top speed across the combat envelope!
        let parasite =
            |v: f32| plane.thrust * (v / plane.top).powi(2) * wave_mod(v / sound) / wave_mod(plane.top / sound);
        let level = |v: f32| parasite(v) + INDUCED / (air * (v / plane.stall).powi(2));
        let dry_thrust = level(plane.cruise);
        let raw_thrust = dry_thrust * self.power.min(1.) + (level(plane.top) - dry_thrust) * (self.power - 1.).max(0.);
        // Only choke thrust near/above ceiling while climbing or flying level; pointing the nose
        // down in a dive from max elevation immediately restores full engine authority.
        let ceiling_climb = smooth(-0.20, 0.10, self.forward().y);
        let altitude_falloff = 1. - smooth(CEILING * 0.92, CEILING * 1.18, self.at.y) * ceiling_climb;
        let thrust = raw_thrust * altitude_falloff * fx.thrust_scale * (1. - 0.38 * sputter);

        // ---- Aerodynamic forces (in multiples of aircraft weight) ----
        let right = self.right();
        let lift_way = right.cross(along).normalize_or(self.up());
        let side_way = along.cross(lift_way);
        let wing = wings * lift(part, alpha, plane.canards);
        let loose = stalled(part);

        // Induced drag scales with lift², aspect-ratio damage, canard vortex drag, and ground effect.
        let canard_drag = if plane.canards { 1. + 0.10 * smooth(0.6, 1.0, part.abs()) } else { 1. };
        let induced = INDUCED * wing.powi(2) * (1. - loose) * fx.induced_scale * ge_induced * canard_drag / q.max(0.01);
        let door = 0.85 * q * alpha.sin().powi(2) * loose + 1.1 * q * slip.sin().powi(2);
        // Airbrake adds strong clean deceleration; High-G drift amplifies aerodynamic energy bleed.
        let brake = if stick.brake { air * (speed / 215.).powi(2) * (1. + 0.35 * self.high_g) } else { 0. };
        let damage_drag = fx.drag_extra * air * (speed / plane.cruise).powi(2) * plane.thrust;
        // Diving through thinner high-altitude air cuts parasite drag and lets gravity rocket
        // airspeed well past level top speed.
        let dive = (-along.y).max(0.);
        let dive_thin = 1. - dive * (1. - air) * 0.65;
        let drag = parasite(speed) * dive_thin + induced + door + brake + damage_drag;

        // Keel side force shrinks when vertical tail fins are sheared off.
        let keel_force = KEEL * fx.yaw_stability * q * slip.sin();
        let force = lift_way * wing - side_way * keel_force + self.forward() * thrust - along * drag;
        self.normal = force.dot(self.up());

        let dive_gravity =
            if self.run.is_none() { along * (dive * 1.75 * GRAVITY * smooth(15., 60., speed)) } else { Vec3::ZERO };
        let pull = (force - Vec3::Y) * GRAVITY + dive_gravity;
        let bend = self.turn.inverse() * (along.cross(pull) / speed.max(20.));
        self.bend = bend;

        // ---- Pilot G-Tolerance, True G-LOC Blackout, Redout & Airframe Over-G Stress ----
        // Generous arcade G-suit tolerance: normal 7-9 G dogfighting stays sharp and clear;
        // only sustained extreme High-G pulls push into tunnel vision and brief G-LOC.
        if self.gloc_timer > 0. {
            self.gloc_timer = (self.gloc_timer - seconds).max(0.);
            // Unloaded aircraft lets blood return quickly during G-LOC recovery.
            self.g_tolerance = (self.g_tolerance + 0.52 * seconds).min(1.);
        } else if self.run.is_none() {
            if self.normal > 7.4 {
                let excess = (self.normal - 7.4) / 3.8;
                let drain = (0.025 + 0.095 * excess * excess) * seconds;
                self.g_tolerance = (self.g_tolerance - drain).max(0.);
                if self.g_tolerance <= 0. {
                    // Brief G-induced Loss of Consciousness: controls ease off until blood returns.
                    self.gloc_timer = 1.05;
                }
            } else if self.normal < 5.5 {
                let recover = (0.48 + 0.36 * smooth(5.5, 1.2, self.normal)) * seconds;
                self.g_tolerance = (self.g_tolerance + recover).min(1.);
            }
        }
        if self.normal < -2.4 && self.run.is_none() {
            let neg = (-2.4 - self.normal) / 2.2;
            self.redout = (self.redout + (0.18 + 0.34 * neg * neg) * seconds).min(1.);
        } else {
            self.redout = (self.redout - 0.95 * seconds).max(0.);
        }

        // Sustained pulls well past the airframe's rated max_g accumulate structural over-G fatigue.
        if self.normal > plane.max_g + 1.1 && self.run.is_none() {
            let over = (self.normal - plane.max_g - 1.1) / (plane.max_g * 0.42).max(1.);
            let dmg_mult = 1. + (1. - self.damage.integrity) * 1.2;
            self.over_g_stress += (0.15 + 0.34 * over) * dmg_mult * seconds;
            if self.over_g_stress >= 1.0 {
                self.over_g_event = true;
                self.over_g_stress = 0.40;
            }
        } else {
            self.over_g_stress = (self.over_g_stress - 0.60 * seconds).max(0.);
        }

        // During G-LOC the pilot's hands go slack so the FBW unloads toward 1 G straight flight.
        let conscious = f32::from(u8::from(self.gloc_timer <= 0.));
        let gloc_cap = if self.run.is_some() { 1. } else { 0.84 + 0.16 * smooth(0.0, 0.20, self.g_tolerance) };
        let redout_cap = 0.70 + 0.30 * smooth(0.95, 0.55, self.redout);

        // ---- Digital Fly-By-Wire (FBW) Flight Computer ----
        let override_pos = plane.max_g * (1. + 0.36 * self.high_g);
        let override_neg = plane.min_g * (1. + 0.30 * self.high_g);
        let max_g = (wings.min(override_pos) * gloc_cap).max(wings.min(2.5));
        let min_g = ((-0.65 * wings).max(override_neg) * redout_cap).min(-0.5 * wings.min(2.));

        // Hands-off trim: holds level 1G flight when upright, fades to 0G when inverted so the
        // plane never pulls into the ground upside-down, and unloads smoothly below stall.
        let upright = smooth(-0.35, 0.15, self.up().y);
        let low_unload = smooth(0.25, 1.30, wings);
        let trim = along.with_y(0.).length().min(0.8 * max_g) * upright * low_unload;
        let pitch_in = stick.pitch.clamp(-1., 1.) * conscious;

        // High-speed G-command: maps stick pitch cleanly to normal load factor (G).
        let demand = trim + pitch_in * if pitch_in >= 0. { max_g - trim } else { trim - min_g };
        let demand = (demand - thrust * alpha.sin()).clamp(min_g, max_g);
        let g_part = part_for(demand / wings.max(0.01));

        // Low-speed AoA-command: below ~1.5x stall speed, blend smoothly from G-command into
        // direct AoA-command so pitch-up and pitch-down stay progressive, balanced, and free
        // of the stall-edge sensitivity spike.
        let net_trim = (trim - thrust * alpha.sin()).clamp(min_g, max_g);
        let trim_part = part_for((net_trim / wings.max(0.01)).clamp(-0.92, 0.92));
        let aoa_part = if pitch_in >= 0. {
            trim_part + pitch_in * (1.0 - trim_part).max(0.)
        } else {
            trim_part + pitch_in * (trim_part + 0.55).max(0.)
        };
        let aoa_blend = smooth(2.6, 1.15, wings);

        let (rears, rearing) = self.rearing(seconds);
        let base_alpha = (g_part * (1. - aoa_blend) + aoa_part * aoa_blend) * most_alpha;

        // High-G / AoA-Drift unlocks extra nose-pointing AoA at sub-corner & corner speeds!
        // Thrust-vectoring jets (F-22, Su-35S, Su-57) can drift deep into post-stall alpha!
        let drift_envelope = smooth(plane.corner_speed(self.at.y) * 1.12, plane.corner_speed(self.at.y) * 0.72, speed);
        let extra_alpha = if plane.vectors {
            0.85
        } else if plane.canards {
            0.42
        } else {
            0.28
        };
        let drift_alpha = self.high_g * drift_envelope * most_alpha * extra_alpha * pitch_in.max(0.);

        let wanted = base_alpha + drift_alpha + rears;
        let off = (wanted - alpha + PI).rem_euclid(TAU) - PI;

        // Aerodynamic control-surface authority builds smoothly with dynamic pressure;
        // TVC nozzles retain low-speed pitch/yaw authority while engines are spooled up.
        let bite = q / (q + 0.85);
        let vector_bite = if plane.vectors { 0.58 * (thrust / plane.thrust.max(0.1)).min(1.) } else { 0. };
        let pitch_bite = bite.max(vector_bite);
        let yaw_bite = bite.max(vector_bite * 0.78);
        let roll_bite = bite.max(vector_bite * 0.40);

        let pitch_gain = if rearing != 0. || rears > 0. {
            16.
        } else {
            let base = if plane.canards { 6.0 } else { 5.4 };
            // When the pilot releases the stick in normal flight, settle back to trim smoothly
            // instead of snapping the nose back like an autoleveling spring.
            let hands_off = 1. - smooth(0.02, 0.25, pitch_in.abs());
            let settling = if alpha.abs() < most_alpha { 1. - 0.30 * hands_off } else { 1. };
            base * settling * (0.55 + 0.45 * pitch_bite) * (1. + 0.30 * self.high_g) * fx.pitch_authority
        };
        let rate_scale = (0.38 + 0.62 * pitch_bite) * fx.pitch_authority;
        // Weathercock pitch stability helps a deep-stalled or tail-sliding jet nose back into the wind.
        let stall_restore = if off * alpha < 0. { smooth(most_alpha * 1.1, most_alpha * 2.2, alpha.abs()) } else { 0. };
        let max_pitch_up = (1.35 + 0.50 * self.high_g) * rate_scale + 1.1 * stall_restore;
        let max_pitch_down = (1.00 + 0.35 * self.high_g) * rate_scale + 1.1 * stall_restore;
        let mut nose_up = (off * pitch_gain).clamp(-max_pitch_down, max_pitch_up) + rearing;

        // ---- Yaw & Dutch-Roll Instability from Tailfin Damage ----
        let most_slip = (RUDDER_G / (KEEL * q.max(0.01))).min(SLIP) * fx.yaw_authority;
        // Coordinated turns damp adverse slip crisply; missing tail fins cause Dutch-roll wag.
        let yaw_restore =
            4.6 * (0.45 + 0.55 * yaw_bite) * fx.yaw_stability.max(if plane.vectors { 0.60 } else { 0.35 });
        let mut nose_right = yaw_restore * (slip + stick.yaw.clamp(-1., 1.) * conscious * most_slip);
        if fx.yaw_stability < 0.95 {
            let fin_loss = 1. - fx.yaw_stability;
            let wag = (self.clock * 3.8).sin() + 0.45 * (self.clock * 6.4).sin();
            nose_right += fin_loss * wag * 0.24 * smooth(50., 180., speed);
        }

        // ---- Roll Authority Across All Speeds & Turns ----
        let supple = smooth(0.25, 3.8, q) * (1. - 0.14 * smooth(400., 660., speed));
        let roll_floor = if plane.vectors { 0.24 } else { 0.18 };
        let roll_cmd = stick.roll.clamp(-1., 1.) * conscious;
        let roll_dmg = if roll_cmd >= 0. { fx.roll_right } else { fx.roll_left };
        let roll_rate = plane.roll
            * (roll_floor + (1. - roll_floor) * supple)
            * (1. - 0.32 * smooth(0.55, 1.05, part.abs()))
            * roll_dmg;
        let mut roll = -roll_cmd * roll_rate;

        // Missing wingtip creates roll torque toward the broken wing (stronger when pulling G!).
        if fx.roll_asymmetry.abs() > 1e-4 {
            let aero_load = (wing.abs().max(0.45) * smooth(40., 140., speed)).min(6.5);
            // Negative rates.z rolls right wing down; positive roll_asymmetry means right wingtip missing.
            roll -= fx.roll_asymmetry * aero_load * 0.52;
        }
        // Missing one stabilizer couples a gentle roll when pulling hard on the stick.
        if fx.pitch_roll_couple.abs() > 1e-4 {
            roll -= fx.pitch_roll_couple * pitch_in.abs() * smooth(60., 180., speed) * 0.9;
        }

        // Mild wing-rock cue on older airframes near stall (never fights the pilot's aim).
        let rocks = plane.rocks * 0.45 * smooth(0.86, 1.04, part) * smooth(2.4, 1.2, part);
        roll += rocks * ((self.clock * 5.1).sin() + 0.5 * (self.clock * 8.7).sin());

        // ---- Atmospheric Turbulence & Structural Buffet ----
        let dmg_buffet = fx.buffet * smooth(70., 280., speed);
        let over_g_shudder =
            smooth(plane.max_g + 0.5, plane.max_g + 3.0, self.normal) * 0.65 + self.over_g_stress * 0.45;
        let stall_buffet = smooth(0.72, 1.12, self.strain) * 0.55 * smooth(35., 110., speed);
        let high_g_buffet = self.high_g * 0.35 * smooth(60., 180., speed);
        let aero_buffet = stall_buffet + high_g_buffet;
        self.buffet = (dmg_buffet + aero_buffet * 0.55 + over_g_shudder + env.turbulence * 0.35).clamp(0., 1.);

        if env.turbulence > 0.01 || dmg_buffet > 0.05 {
            let gust = env.turbulence * 0.08 * smooth(60., 220., speed) + dmg_buffet * 0.08;
            roll += ((self.clock * 4.3).sin() + 0.6 * (self.clock * 9.1).sin()) * gust;
            nose_up += ((self.clock * 3.1 + 1.4).sin() * 0.45) * gust;
        }

        // ---- Integrate Angular Rates (Smooth Digital FBW Actuators) ----
        let around = -(self.turn.inverse() * along);
        let goal = (bend + around * roll + vec3(nose_up, -nose_right, 0.)).clamp_length_max(6.4);
        let act = fx.actuator_scale;
        let pitch_act = if rearing != 0. || rears > 0. { 16. } else { 13.0 };
        let responsiveness = vec3(pitch_act * pitch_bite * act, 9.5 * yaw_bite * act, 13.5 * roll_bite * act);
        self.rates +=
            (goal - self.rates) * vec3(quick(responsiveness.x), quick(responsiveness.y), quick(responsiveness.z));

        self.advance(seconds);
        self.turn = (self.turn * Quat::from_scaled_axis(self.rates * seconds)).normalize();
        let next_velocity = self.velocity + pull * seconds;
        let new_speed = next_velocity.length();
        let accel = (new_speed - speed) / seconds.max(1e-4);
        self.energy_rate += (accel - self.energy_rate) * quick(4.5);
        self.at += (self.velocity + next_velocity) * (0.5 * seconds);
        self.velocity = next_velocity;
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
    use crate::damage::bits;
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
        let wings = density(1000.) * (speed / plane.stall).powi(2);
        f.turn *= Quat::from_rotation_x(part_for(load / wings) * plane.alpha.to_radians());
        f
    }

    #[test]
    fn level_turns_match_the_load_and_airspeed() {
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
            assert!((peak / ideal - 1.).abs() < 0.12, "{} {peak} {ideal}", plane.name);
            assert!(at_speed(0.75) < peak && at_speed(1.3) < peak, "{}", plane.name);
        }
    }

    #[test]
    fn the_nose_leads_and_the_plane_follows() {
        let plane = &PLANES[0];
        let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 200.);
        fly(&mut f, plane, Stick { throttle: 1., ..Stick::default() }, 2.);
        let level = f.alpha().to_degrees();
        assert!((1. ..4.).contains(&level), "{level}");
        assert!(f.velocity.normalize().y.abs() < 0.02 && (f.load() - 1.).abs() < 0.1);
        fly(&mut f, plane, Stick { throttle: 1., pitch: 1., ..Stick::default() }, 0.5);
        assert!(f.forward().y > f.velocity.normalize().y + 0.15);
        assert!(f.strain() < 1.05, "the computer keeps it from stalling: {}", f.strain());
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
            let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, plane.corner_speed(1000.));
            fly(&mut f, plane, Stick { throttle: 0.6, ..Stick::default() }, 1.);
            let mut wait = 0.;
            while f.load() < plane.max_g * 0.9 && wait < 3. {
                f.step(plane, &Stick { pitch: 1., ..boost }, 1. / 120.);
                wait += 1. / 120.;
            }
            let peak = f.turning().to_degrees();
            let alpha = f.alpha().to_degrees();
            let mut best = (0., 0.);
            for v in (90..340).step_by(5) {
                let v = v as f32;
                let wings = density(1000.) * (v / plane.stall).powi(2);
                for n in 10..(wings.min(plane.max_g) * 10.) as i32 {
                    let n = n as f32 / 10.;
                    let mut f = turning(plane, v, n.max(1.01));
                    f.power = 2.;
                    f.fly(plane, &boost, Env::default(), 0.001);
                    let before = f.speed();
                    f.fly(plane, &boost, Env::default(), 0.001);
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
        let mut f = Flight::new(Vec3::Y * 3000., Vec3::Y, 20.);
        fly(&mut f, &PLANES[0], Stick::default(), 3.);
        assert!(f.velocity.y < 0. && f.forward().dot(f.velocity.normalize()) < 0.9);
        fly(&mut f, &PLANES[0], Stick::default(), 6.);
        assert!(f.velocity.y < -15. && f.at.y < 3000.);
        assert!(f.forward().dot(f.velocity.normalize()) > 0.9, "{}", f.alpha().to_degrees());
    }

    #[test]
    fn airbrake_sheds_speed_and_g_override_unlocks_high_g_and_blackout() {
        let plane = &PLANES[8]; // F-22 (9 G normal limit)
        let start = Flight::new(Vec3::Y * 3000., Vec3::NEG_Z, 500.);
        // Clean airbrake alone sheds speed without inflating lift.
        let (mut clean_level, mut brake_level) = (start, start);
        fly(&mut clean_level, plane, Stick::default(), 1.);
        fly(&mut brake_level, plane, Stick { brake: true, ..Stick::default() }, 1.);
        assert!(clean_level.speed() - brake_level.speed() > 10.);
        assert!((clean_level.load() - brake_level.load()).abs() < 0.4);

        // Airbrake + full pitch engages G-Limiter Override: pulls > 10.5 G, bleeds energy fast,
        // and eventually triggers G-LOC blackout + airframe over-G stress if held relentlessly!
        let (mut clean, mut over) = (start, start);
        let mut peak_clean = 0_f32;
        let mut peak_over = 0_f32;
        let mut hit_gloc = false;
        let mut hit_stress = false;
        for _ in 0..480 {
            clean.step(plane, &Stick { pitch: 1., throttle: 1., boost: true, ..Stick::default() }, 1. / 60.);
            over.step(
                plane,
                &Stick { pitch: 1., brake: true, throttle: 1., boost: true, ..Stick::default() },
                1. / 60.,
            );
            peak_clean = peak_clean.max(clean.load());
            peak_over = peak_over.max(over.load());
            hit_gloc |= over.gloc();
            hit_stress |= over.take_over_g_event();
        }
        assert!(peak_clean <= plane.max_g + 0.4, "normal FBW respects 9 G limit: {peak_clean}");
        assert!(peak_over > plane.max_g + 1.5, "G-override should push past 10.5 G: {peak_over}");
        assert!(hit_gloc, "holding 11-12 G should trigger full G-LOC blackout");
        assert!(hit_stress, "sustained over-G should accumulate structural stress");
        assert!(clean.speed() - over.speed() > 20., "G-override should bleed heavy energy");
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
        // MiG-31 is the undisputed fastest jet and reaches full top speed at both low and high altitude.
        let mig31 = &PLANES[9];
        assert!(PLANES.iter().all(|p| p.name == mig31.name || mig31.top > p.top + 100.));
        for alt in [400., 4000.] {
            let mut f = Flight::new(vec3(0., alt, 0.), Vec3::X, 250.);
            fly(&mut f, mig31, Stick { throttle: 1., boost: true, ..Stick::default() }, 120.);
            assert!((f.speed() - mig31.top).abs() < 10., "alt {alt}: {}", f.speed());
        }
    }

    #[test]
    fn controls_do_what_they_say() {
        let start = Flight::new(vec3(0., 1000., 0.), Vec3::NEG_Z, 200.);
        let after = |stick| {
            let mut flight = start;
            fly(&mut flight, &PLANES[0], stick, 0.45);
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

    #[test]
    fn damaged_wingtip_rolls_toward_missing_wing_and_engine_damage_cuts_speed() {
        let plane = &PLANES[1]; // F-14 has lower FBW compensation, making roll drift clear.
        let mut clean = Flight::new(Vec3::Y * 1500., Vec3::NEG_Z, 240.);
        let mut broken = clean;
        broken.damage = Damage { bits: bits::RIGHT_TIP, integrity: 0.72 };
        let stick = Stick { throttle: 1., ..Stick::default() };
        fly(&mut clean, plane, stick, 2.5);
        fly(&mut broken, plane, stick, 2.5);
        assert!(clean.right().y.abs() < 0.05, "clean jet flies level: {}", clean.right().y);
        assert!(broken.right().y < -0.15, "missing right wingtip should roll right wing down: {}", broken.right().y);

        // Engine damage slows acceleration and top speed.
        let mut healthy = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 200.);
        let mut engine_hit = healthy;
        engine_hit.damage = Damage { bits: bits::ENGINE, integrity: 0.5 };
        let boost = Stick { throttle: 1., boost: true, ..Stick::default() };
        fly(&mut healthy, &PLANES[0], boost, 8.);
        fly(&mut engine_hit, &PLANES[0], boost, 8.);
        assert!(healthy.speed() > engine_hit.speed() + 35., "{} vs {}", healthy.speed(), engine_hit.speed());
    }

    #[test]
    fn high_g_drift_gives_extra_aoa_authority_at_low_speed_and_drains_g_tolerance() {
        let raptor = &PLANES[8]; // F-22 with thrust vectoring
        let start = Flight::new(Vec3::Y * 1500., Vec3::NEG_Z, 155.);
        let (mut normal, mut drift) = (start, start);
        fly(&mut normal, raptor, Stick { pitch: 1., throttle: 1., ..Stick::default() }, 0.9);
        fly(&mut drift, raptor, Stick { pitch: 1., brake: true, throttle: 0.3, ..Stick::default() }, 0.9);
        assert!(drift.high_g() > 0.7, "high-g mode should engage: {}", drift.high_g());
        assert!(
            drift.alpha() > normal.alpha() + 0.12,
            "high-g drift should pull higher AoA: {:.1}° vs {:.1}°",
            drift.alpha().to_degrees(),
            normal.alpha().to_degrees()
        );

        // Sustained high-G drains pilot G-tolerance slowly, and unloading recovers it briskly.
        let mut g_test = Flight::new(Vec3::Y * 2000., Vec3::NEG_Z, 290.);
        fly(
            &mut g_test,
            &PLANES[0],
            Stick { pitch: 1., brake: true, throttle: 1., boost: true, ..Stick::default() },
            3.5,
        );
        assert!(g_test.g_tolerance() < 0.85, "sustained high-G should drain tolerance: {}", g_test.g_tolerance());
        let drained = g_test.g_tolerance();
        fly(&mut g_test, &PLANES[0], Stick { throttle: 1., ..Stick::default() }, 1.5);
        assert!(g_test.g_tolerance() > drained + 0.25, "unloading should recover tolerance");
    }

    #[test]
    fn ground_effect_cushions_low_skimming_flight() {
        let plane = &PLANES[0];
        // Same altitude density so we isolate pure ground effect cleanly while flying slow.
        let mut high = Flight::new(Vec3::Y * 100., Vec3::NEG_Z, 120.);
        let mut low = Flight::new(Vec3::Y * 100., Vec3::NEG_Z, 120.);
        let stick = Stick { throttle: 0.35, ..Stick::default() };
        for _ in 0..120 {
            high.step_env(plane, &stick, Env { agl: 500., turbulence: 0. }, 1. / 60.);
            low.step_env(plane, &stick, Env { agl: 5., turbulence: 0. }, 1. / 60.);
        }
        assert!(low.ground_effect() > 0.7);
        assert!(
            low.speed() > high.speed() + 0.15,
            "ground effect should reduce induced drag: {} vs {}",
            low.speed(),
            high.speed()
        );
        assert!(low.alpha() < high.alpha(), "ground effect should require lower AoA for 1G lift");
    }

    #[test]
    fn impact_impulse_physically_jolts_aircraft() {
        let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 220.);
        f.impulse(vec3(12., -4., 0.), vec3(0.4, 0.2, 1.2));
        assert!(f.velocity.x > 10. && f.rates.z > 1.0);
    }

    #[test]
    fn low_speed_handling_is_smooth_and_unloads_below_stall() {
        let f16 = &PLANES[0];
        let raptor = &PLANES[8]; // TVC

        // Just above stall: half-stick pitch up and down stay smooth and never snap violently.
        let slow = f16.stall_speed(1000.) * 1.12;
        let start = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, slow);
        let (mut up, mut down) = (start, start);
        let mut max_up_rate = 0_f32;
        let mut max_down_rate = 0_f32;
        for _ in 0..30 {
            up.step(f16, &Stick { pitch: 0.5, throttle: 0.7, ..Stick::default() }, 1. / 60.);
            down.step(f16, &Stick { pitch: -0.5, throttle: 0.7, ..Stick::default() }, 1. / 60.);
            max_up_rate = max_up_rate.max(up.rates.x.abs());
            max_down_rate = max_down_rate.max(down.rates.x.abs());
        }
        assert!(max_up_rate < 1.1, "low-speed pitch up too snappy: {max_up_rate}");
        assert!(max_down_rate < 1.0, "low-speed pitch down too snappy: {max_down_rate}");

        // Below stall with hands off: trim unloads toward 0 AoA so the nose dips to recover speed.
        let mut stalled = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, f16.stall_speed(1000.) * 0.65);
        stalled.turn *= Quat::from_rotation_x(0.32);
        fly(&mut stalled, f16, Stick { throttle: 0.6, ..Stick::default() }, 1.2);
        assert!(
            stalled.alpha().to_degrees() < 10.,
            "below-stall hands-off flight should unload AoA: {:.1}°",
            stalled.alpha().to_degrees()
        );

        // At very low speed with engines spooled up, TVC jets retain stronger pitch authority.
        let mut conv = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, f16.stall_speed(1000.) * 0.75);
        let mut tvc = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, raptor.stall_speed(1000.) * 0.75);
        conv.power = 1.6;
        tvc.power = 1.6;
        let pull = Stick { pitch: 1., throttle: 1., boost: true, ..Stick::default() };
        fly(&mut conv, f16, pull, 0.35);
        fly(&mut tvc, raptor, pull, 0.35);
        assert!(
            tvc.alpha() > conv.alpha() + 0.03,
            "TVC should retain stronger low-speed nose authority: {:.1}° vs {:.1}°",
            tvc.alpha().to_degrees(),
            conv.alpha().to_degrees()
        );
    }

    #[test]
    fn pitch_down_is_gentler_than_pitch_up() {
        let plane = &PLANES[0];
        let start = Flight::new(Vec3::Y * 1500., Vec3::NEG_Z, 240.);
        let (mut up, mut down) = (start, start);
        let mut peak_up = 0_f32;
        let mut peak_down = 0_f32;
        for _ in 0..30 {
            up.step(plane, &Stick { pitch: 1., throttle: 1., ..Stick::default() }, 1. / 60.);
            down.step(plane, &Stick { pitch: -1., throttle: 1., ..Stick::default() }, 1. / 60.);
            peak_up = peak_up.max(up.rates.x);
            peak_down = peak_down.max(-down.rates.x);
        }
        assert!(peak_up < 1.5, "normal pitch-up rate should stay controlled: {peak_up}");
        assert!(peak_down < peak_up, "pitch-down ({peak_down}) should be gentler than pitch-up ({peak_up})");
    }

    #[test]
    fn inverted_hands_off_flight_does_not_pull_into_the_ground() {
        let plane = &PLANES[0];
        let mut f = Flight::new(Vec3::Y * 2000., Vec3::NEG_Z, 240.);
        f.turn = Quat::from_rotation_z(PI);
        fly(&mut f, plane, Stick { throttle: 1., ..Stick::default() }, 1.0);
        // Should stay near 0G (free-fall arc) rather than pulling +1G toward the earth.
        assert!(f.load().abs() < 0.25, "inverted hands-off load should stay near 0G, got {}", f.load());
    }

    #[test]
    fn diving_from_ceiling_accelerates_strongly_with_gravity() {
        let plane = &PLANES[0]; // F-16C (top 510 m/s)
        let mut dive_ab = Flight::new(Vec3::Y * CEILING, Vec3::NEG_Y, 220.);
        let mut level_ab = Flight::new(Vec3::Y * 2000., Vec3::NEG_Z, 220.);
        let ab = Stick { throttle: 1., boost: true, ..Stick::default() };
        fly(&mut dive_ab, plane, ab, 6.0);
        fly(&mut level_ab, plane, ab, 6.0);
        assert!(
            dive_ab.speed() > level_ab.speed() + 120.,
            "vertical dive with AB ({:.1} m/s) should massively out-accelerate level AB ({:.1} m/s)",
            dive_ab.speed(),
            level_ab.speed()
        );
        // Even engine-off (flameout) diving straight down accelerates sharply from gravity alone.
        let mut glide_dive = Flight::new(Vec3::Y * CEILING, Vec3::NEG_Y, 180.);
        glide_dive.power = 0.;
        fly(&mut glide_dive, plane, Stick::default(), 5.0);
        assert!(
            glide_dive.speed() > 280.,
            "engine-off vertical dive should accelerate strongly from gravity, got {:.1} m/s",
            glide_dive.speed()
        );
    }
}
