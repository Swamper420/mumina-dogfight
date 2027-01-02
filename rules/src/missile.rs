//! Guided missiles with proportional-navigation kinematics, aspect/stealth/NOE seeker logic,
//! and energy-aware countermeasure defeat mechanics.

use glam::{Quat, Vec3};

use crate::flight::GRAVITY;
use crate::smooth;

pub const DAMAGE: f32 = 72.;
/// Proximity fuse detonation radius in metres.
pub const FUSE: f32 = 13.;
pub const LIFE: f32 = 9.;
/// Seconds it falls clear of the plane before its motor lights, and that the motor burns.
pub const DROP: f32 = 0.32;
pub const BURN: f32 = 2.5;
/// How hard the rack pushes it away, in metres per second.
const PUSH: f32 = 6.5;
/// Baseline seeker range, cone half-angle (radians), and lock duration.
pub const RANGE: f32 = 4_200.;
pub const CONE: f32 = 0.34;
pub const LOCK_SECONDS: f32 = 1.3;
/// Seconds between two shots, and until a used one is replaced.
pub const PAUSE: f32 = 0.7;
pub const RELOAD: f32 = 9.;
/// Seconds until a used flare is replaced.
pub const FLARE_RELOAD: f32 = 13.;
/// Nap-of-the-earth altitude threshold (AGL) below which ground clutter degrades radar/IR locks.
pub const NOE_ALTITUDE: f32 = 115.;
const TOP: f32 = 820.;
const TURN: f32 = 0.35;

#[derive(Clone, Copy, Debug)]
pub struct Missile {
    pub at: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    /// The part of its velocity that comes from the rack push and initial drop.
    pub fall: Vec3,
}

impl Missile {
    /// Just off its rack, under a plane at `at` that flies like this.
    #[must_use]
    pub fn leaving(at: Vec3, turn: Quat, velocity: Vec3, rack: Vec3) -> Self {
        let fall = turn * Vec3::NEG_Y * PUSH;
        Self { at: at + turn * rack, velocity: velocity + fall, age: 0., fall }
    }

    /// Fly on for a moment, towards `target` (where and how fast it is) using energy-aware
    /// proportional lead guidance. Returns false when the seeker loses track.
    pub fn step(&mut self, target: Option<(Vec3, Vec3)>, seconds: f32) -> bool {
        self.age += seconds;
        if self.age < DROP {
            let pull = Vec3::NEG_Y * GRAVITY * seconds;
            self.velocity += pull;
            self.fall += pull;
        } else {
            // Once the motor lights, fins bite and damp out the drop velocity.
            let bite = self.fall * (1. - (-4.5 * seconds).exp());
            self.velocity -= bite;
            self.fall -= bite;
        }
        let speed = self.velocity.length().max(1.);
        let along = self.velocity / speed;
        let mut sees = true;
        let mut heading = along;
        let mut turn_drag = 0_f32;
        if let Some((at, velocity)) = target
            && self.age > DROP + 0.08
        {
            let rel = at - self.at;
            let dist = rel.length().max(1.);
            let aim = crate::lead(self.at, Vec3::ZERO, at, velocity, speed) - self.at;
            let angle = along.angle_between(aim);
            // Turning away hard or beaming at close range breaks the seeker's gimbal limit.
            sees = angle < 1.25;
            if sees && angle > 1e-4 {
                // Proportional navigation boost for crisp high-aspect intercepts, bounded by fin energy.
                let los = rel / dist;
                let omega = los.cross(velocity - self.velocity) / dist;
                let pro_nav = omega.cross(along) * 3.6;
                let steer_vec = (aim.normalize_or(along) + pro_nav * 0.14).normalize_or(along);
                let steer_angle = along.angle_between(steer_vec);
                let axis = along.cross(steer_vec).normalize_or(Vec3::Y);
                let energy = (speed / 720.).clamp(0.45, 1.0);
                // Cap maximum fin G-load above 720 m/s so Mach 2.4 missiles widen their turn radius
                // realistically and remain dodgeable with a well-timed late break.
                let high_speed_radius = (720. / speed.max(720.)).powi(2);
                let most = TURN * seconds * energy * high_speed_radius * (1. - 0.30 * (self.age / LIFE));
                let applied = steer_angle.min(most);
                heading = Quat::from_axis_angle(axis, applied) * along;
                // Hard missile turns bleed kinetic energy (induced fin drag).
                turn_drag = (applied / seconds.max(1e-4)) * 55.;
            }
        }
        if self.age >= DROP {
            let motor = if self.age < DROP + BURN { 340. } else { -36. };
            let next_speed = (speed + (motor - turn_drag) * seconds).clamp(110., TOP);
            self.velocity = heading * next_speed;
        }
        self.at += self.velocity * seconds;
        sees
    }
}

/// How close two moving points get within the last `seconds`.
#[must_use]
pub fn closest(a: Vec3, a_velocity: Vec3, b: Vec3, b_velocity: Vec3, seconds: f32) -> f32 {
    let (apart, moving) = (b - a, b_velocity - a_velocity);
    let back = (apart.dot(moving) / moving.length_squared().max(1e-3)).clamp(0., seconds);
    (apart - moving * back).length()
}

/// Effective maximum lock range against an aircraft with a given `stealth` rating (`0..=0.45`).
#[must_use]
pub fn lock_range(target_stealth: f32) -> f32 {
    RANGE * (1. - 0.24 * target_stealth.clamp(0., 0.6))
}

/// Seeker lock acquisition speed multiplier (`0.0` out of range, otherwise `~0.38..=1.85`).
/// Rewards getting behind the target's hot tailpipe, catching afterburners, and punishes
/// locking stealth jets, cloud-hidden aircraft, or nap-of-the-earth terrain skimmers.
#[must_use]
pub fn lock_rate(
    distance: f32,
    to_target: Vec3,
    target_forward: Vec3,
    target_boosting: bool,
    target_stealth: f32,
    target_agl: f32,
    target_altitude: f32,
) -> f32 {
    if distance > lock_range(target_stealth) {
        return 0.;
    }
    let dir = to_target.normalize_or_zero();
    // +1 chasing tailpipe (rear aspect), -1 head-on.
    let tail_aspect = dir.dot(target_forward);
    let aspect = 0.80 + 0.50 * smooth(-0.4, 0.85, tail_aspect);
    let heat = if target_boosting { 1.38 } else { 1.0 };
    // Stealth shines at medium/long range; close-in visual/IR dogfights still lock briskly.
    let stealth = 1. - 0.55 * target_stealth.clamp(0., 0.6) * smooth(900., 3200., distance);
    // Ground clutter slows locks against nap-of-the-earth terrain skimmers.
    let noe = 1. - 0.34 * smooth(NOE_ALTITUDE, 25., target_agl.max(0.));
    // Cloud deck (1650..2950 m) softens IR/optical tracking slightly.
    let cloud = 1. - 0.20 * smooth(1600., 1850., target_altitude) * smooth(3050., 2750., target_altitude);
    (aspect * heat * stealth * noe * cloud).clamp(0.38, 1.85)
}

/// True when a locked target is inside the high-probability kill envelope ("SHOOT" cue).
#[must_use]
pub fn in_envelope(distance: f32, to_target: Vec3, target_forward: Vec3, closing_speed: f32) -> bool {
    let tail = to_target.normalize_or_zero().dot(target_forward);
    let max_good = 2500. + 450. * smooth(0., 1., tail) + 350. * smooth(20., 140., closing_speed);
    (380. ..max_good).contains(&distance)
}

/// Probability that deploying flares decoys a tracking missile at `distance` metres.
/// Cutting afterburner (`!boosting`) and pulling hard (`load` in G) dramatically improve decoy odds.
#[must_use]
pub fn flare_chance(distance: f32, boosting: bool, load: f32) -> f32 {
    flare_chance_env(distance, boosting, load, 500.)
}

/// Flare decoy probability including nap-of-the-earth ground clutter bonus.
#[must_use]
pub fn flare_chance_env(distance: f32, boosting: bool, load: f32, agl: f32) -> f32 {
    if !(90. ..2500.).contains(&distance) {
        return 0.;
    }
    let sweet = smooth(90., 260., distance) * smooth(2500., 1650., distance);
    let heat_penalty = if boosting { 0.30 } else { 0. };
    let evasive_bonus = smooth(2.0, 6.5, load.abs()) * 0.18;
    let clutter_bonus = smooth(NOE_ALTITUDE, 25., agl.max(0.)) * 0.08;
    (0.66 + 0.16 * sweet - heat_penalty + evasive_bonus + clutter_bonus).clamp(0.22, 0.97)
}

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::*;

    fn chase(turn: impl Fn(f32) -> Vec3) -> f32 {
        let mut target = vec3(0., 2000., -1800.);
        let mut missile = Missile { at: vec3(0., 2000., 0.), velocity: vec3(0., 0., -250.), age: 0., fall: Vec3::ZERO };
        let mut best = f32::MAX;
        for k in 0..(LIFE * 60.) as u32 {
            let velocity = turn(k as f32 / 60.);
            target += velocity / 60.;
            if !missile.step(Some((target, velocity)), 1. / 60.) {
                break;
            }
            best = best.min(closest(missile.at, missile.velocity, target, velocity, 1. / 60.));
        }
        best
    }

    #[test]
    fn it_falls_clear_before_the_motor_lights() {
        for turn in [Quat::IDENTITY, Quat::from_rotation_z(3.), Quat::from_rotation_z(1.4)] {
            let velocity = turn * vec3(0., 0., -250.);
            let mut missile = Missile::leaving(Vec3::Y * 2000., turn, velocity, vec3(3., -0.5, 1.));
            let mut plane = Vec3::Y * 2000.;
            let own = |missile: &Missile, plane: Vec3| turn.inverse() * (missile.at - plane);
            while missile.age < DROP {
                missile.step(None, 1. / 60.);
                plane += velocity / 60.;
            }
            let place = own(&missile, plane);
            assert!(place.y < -1.9 && place.z.abs() < 2., "{place}");
            for _ in 0..60 {
                missile.step(None, 1. / 60.);
                plane += velocity / 60.;
            }
            let place = own(&missile, plane);
            assert!(place.z < -100. && place.y > -8., "{place}");
        }
    }

    #[test]
    fn it_hits_who_flies_on_and_misses_who_breaks_late() {
        assert!(chase(|_| vec3(0., 0., -260.)) < FUSE);
        assert!(chase(|_| vec3(230., 0., -60.)) < FUSE);
        let missed = |start: f32| {
            chase(|t| {
                let turn = ((t - start) * 1.05).clamp(0., 1.9);
                vec3(turn.sin() * 230., turn.sin() * 80., -turn.cos() * 240.)
            })
        };
        let all: Vec<f32> = (0..12).map(|k| missed(k as f32 * 0.3)).collect();
        assert!(all.iter().any(|m| *m > FUSE), "{all:?}");
        assert!(all[0] < FUSE, "{all:?}");
    }

    #[test]
    fn flare_effectiveness_rewards_cutting_boost_and_pulling() {
        assert_eq!(flare_chance(50., false, 1.), 0.);
        assert_eq!(flare_chance(3000., false, 1.), 0.);
        let hot_straight = flare_chance(600., true, 1.);
        let cool_straight = flare_chance(600., false, 1.);
        let cool_breaking = flare_chance(600., false, 7.);
        assert!(cool_straight > hot_straight + 0.25, "{hot_straight} -> {cool_straight}");
        assert!(cool_breaking > cool_straight + 0.12, "{cool_straight} -> {cool_breaking}");
        assert!(cool_breaking >= 0.90);
        assert!(flare_chance_env(600., false, 2., 30.) > flare_chance_env(600., false, 2., 500.));
    }

    #[test]
    fn seeker_rewards_rear_aspect_and_respects_stealth_and_noe() {
        let rear_hot = lock_rate(2000., Vec3::NEG_Z, Vec3::NEG_Z, true, 0., 800., 800.);
        let rear_cool = lock_rate(2000., Vec3::NEG_Z, Vec3::NEG_Z, false, 0., 800., 800.);
        let head_on = lock_rate(2000., Vec3::NEG_Z, Vec3::Z, false, 0., 800., 800.);
        let stealth = lock_rate(2500., Vec3::NEG_Z, Vec3::NEG_Z, false, 0.45, 800., 800.);
        let noe = lock_rate(2000., Vec3::NEG_Z, Vec3::NEG_Z, false, 0., 30., 30.);
        assert!(rear_hot > rear_cool && rear_cool > head_on);
        assert!(stealth < rear_cool && noe < rear_cool);
        assert_eq!(lock_rate(4000., Vec3::NEG_Z, Vec3::NEG_Z, false, 0.45, 800., 800.), 0.);
    }
}
