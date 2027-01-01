//! Missiles that follow their target.

use glam::{Quat, Vec3};

use crate::flight::GRAVITY;

pub const DAMAGE: f32 = 72.;
/// It goes off this close to its target.
pub const FUSE: f32 = 13.;
pub const LIFE: f32 = 9.;
/// Seconds it falls clear of the plane before its motor lights, and that the motor burns.
pub const DROP: f32 = 0.32;
pub const BURN: f32 = 2.5;
/// How hard the rack pushes it away, in metres per second.
const PUSH: f32 = 6.5;
/// A lock needs the target this close and this near to the nose (radians), for this long.
pub const RANGE: f32 = 4_200.;
pub const CONE: f32 = 0.34;
pub const LOCK_SECONDS: f32 = 1.3;
/// Seconds between two shots, and until a used one is replaced.
pub const PAUSE: f32 = 0.7;
pub const RELOAD: f32 = 9.;
/// Seconds until a used flare is replaced.
pub const FLARE_RELOAD: f32 = 13.;
const TOP: f32 = 720.;
const TURN: f32 = 0.33;

#[derive(Clone, Copy, Debug)]
pub struct Missile {
    pub at: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    /// The part of its velocity that comes from the push and the fall.
    pub fall: Vec3,
}

impl Missile {
    /// Just off its rack, under a plane at `at` that flies like this.
    #[must_use]
    pub fn leaving(at: Vec3, turn: Quat, velocity: Vec3, rack: Vec3) -> Self {
        let fall = turn * Vec3::NEG_Y * PUSH;
        Self { at: at + turn * rack, velocity: velocity + fall, age: 0., fall }
    }

    /// Fly on for a moment, towards `target` (where and how fast it is) as well as it can. False
    /// when it has lost it.
    pub fn step(&mut self, target: Option<(Vec3, Vec3)>, seconds: f32) -> bool {
        self.age += seconds;
        if self.age < DROP {
            let pull = Vec3::NEG_Y * GRAVITY * seconds;
            self.velocity += pull;
            self.fall += pull;
        } else {
            // With speed from the motor the fins bite, and it flies where it points.
            let bite = self.fall * (1. - (-4.5 * seconds).exp());
            self.velocity -= bite;
            self.fall -= bite;
        }
        let speed = self.velocity.length().max(1.);
        let along = self.velocity / speed;
        let mut sees = true;
        let mut heading = along;
        if let Some((at, velocity)) = target
            && self.age > DROP + 0.08
        {
            let aim = crate::lead(self.at, Vec3::ZERO, at, velocity, speed) - self.at;
            let angle = along.angle_between(aim);
            // Turning away in time gets rid of it.
            sees = angle < 1.25;
            if sees && angle > 1e-4 {
                let axis = along.cross(aim).normalize_or(Vec3::Y);
                let most = TURN * seconds * (1. - 0.35 * (self.age / LIFE));
                heading = Quat::from_axis_angle(axis, angle.min(most)) * along;
            }
        }
        if self.age >= DROP {
            let gain = if self.age < DROP + BURN { 330. } else { -35. };
            self.velocity = heading * (speed + gain * seconds).min(TOP);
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

/// Probability that deploying flares decoys a tracking missile at `distance` metres.
/// Cutting afterburner (`!boosting`) and pulling hard (`load` in G) dramatically improve decoy odds.
#[must_use]
pub fn flare_chance(distance: f32, boosting: bool, load: f32) -> f32 {
    if !(90. ..2500.).contains(&distance) {
        return 0.;
    }
    let sweet = crate::smooth(90., 260., distance) * crate::smooth(2500., 1650., distance);
    let heat_penalty = if boosting { 0.30 } else { 0. };
    let evasive_bonus = crate::smooth(2.0, 6.5, load.abs()) * 0.18;
    (0.66 + 0.16 * sweet - heat_penalty + evasive_bonus).clamp(0.22, 0.96)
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
        // Also upside down, and in a hard turn.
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
        // A hard turn helps, but only in the last second or so.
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
    }
}
