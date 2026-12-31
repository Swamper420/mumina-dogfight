//! Missiles that follow their target.

use glam::{Quat, Vec3};

pub const DAMAGE: f32 = 72.;
/// It goes off this close to its target.
pub const FUSE: f32 = 13.;
pub const LIFE: f32 = 9.;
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
}

impl Missile {
    /// Fly on for a moment, towards `target` (where and how fast it is) as well as it can. False
    /// when it has lost it.
    pub fn step(&mut self, target: Option<(Vec3, Vec3)>, seconds: f32) -> bool {
        self.age += seconds;
        let speed = self.velocity.length().max(1.);
        let along = self.velocity / speed;
        let mut sees = true;
        let mut heading = along;
        if let Some((at, velocity)) = target
            && self.age > 0.25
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
        let gain = if self.age < 2.5 { 330. } else { -35. };
        self.velocity = heading * (speed + gain * seconds).min(TOP);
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

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::*;

    fn chase(turn: impl Fn(f32) -> Vec3) -> f32 {
        let mut target = vec3(0., 2000., -1800.);
        let mut missile = Missile { at: vec3(0., 2000., 0.), velocity: vec3(0., 0., -250.), age: 0. };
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
}
