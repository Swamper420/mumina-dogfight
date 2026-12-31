//! A local, cosmetic encounter. The flock crosses the flight path and breaks formation.
use dogfight_rules::{land::Land, smooth};
use glam::Vec3;

use crate::gfx::{self, Thing, assets::GOOSE};

pub struct Flock {
    wait: f32,
    age: f32,
    at: Vec3,
    direction: Vec3,
    startled: Option<f32>,
}

impl Default for Flock {
    fn default() -> Self {
        Self { wait: 5., age: 0., at: Vec3::ZERO, direction: Vec3::X, startled: None }
    }
}

impl Flock {
    /// True just once when the plane flies near enough to scatter them.
    pub fn step(&mut self, land: &Land, at: Vec3, velocity: Vec3, seconds: f32) -> bool {
        if self.wait > 0. {
            self.wait -= seconds;
            if self.wait > 0. {
                return false;
            }
            let crossing = at + velocity * 2.6;
            if velocity.y.abs() > 45. || crossing.y > 2200. || crossing.y < land.surface(crossing) + 60. {
                self.wait = 3.;
                return false;
            }
            self.direction = velocity.cross(Vec3::Y).normalize_or(Vec3::X) * if at.x > 0. { 1. } else { -1. };
            self.at = crossing - self.direction * 48. + Vec3::Y * 7.;
            self.age = 0.;
            self.startled = None;
        }
        self.age += seconds;
        self.at += self.direction * (18. * seconds);
        if self.startled.is_none() && self.at.distance(at) < 225. {
            self.startled = Some(self.age);
            return true;
        }
        if self.age > 7. {
            self.wait = 25. + (at.z * 0.01).sin() * 7.;
        }
        false
    }

    pub fn paint(&self, land: &Land, things: &mut Vec<(usize, Thing)>) {
        if self.wait > 0. {
            return;
        }
        let across = self.direction.cross(Vec3::Y);
        let elapsed = self.startled.map_or(0., |start| self.age - start);
        let scatter = smooth(0., 1.4, elapsed);
        for i in -7..=7 {
            let k = i as f32;
            let phase = k * 5.3;
            let turn = across * (k.signum() * 0.6 + 0.3 * phase.sin()) + Vec3::Y * (0.25 + phase.cos());
            let mut p = self.at + across * k * 6. - self.direction * k.abs() * 4.5;
            p += turn * (elapsed * scatter * 12.);
            let flap = (self.age * 19. + phase).sin();
            p.y += phase.sin() * 2. - flap * 0.12;
            p.y = p.y.max(land.surface(p) + 7.);
            let heading = (self.direction + turn * scatter * 0.8).normalize();
            let mut bird = Thing::new(p, gfx::towards(heading), Vec3::splat(1.25), Vec3::ONE);
            bird.controls[0] = flap * (0.56 + scatter * 0.44);
            things.push((GOOSE, bird));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;

    #[test]
    fn one_pass_scatters_the_flock_only_once() {
        let land = dogfight_rules::land::Map::Island.coarse();
        let mut flock = Flock::default();
        let mut startled = 0;
        let mut things = Vec::new();
        for frame in 0..420 {
            let velocity = vec3(240., 0., 0.);
            let at = vec3(-8000., 1200., 9000.) + velocity * (frame as f32 / 30.);
            startled += u8::from(flock.step(&land, at, velocity, 1. / 30.));
            things.clear();
            flock.paint(&land, &mut things);
            if frame == 200 {
                assert_eq!(things.len(), 15);
            }
            assert!(things.iter().all(|(_, t)| t.at.y > land.surface(t.at)));
        }
        assert_eq!(startled, 1);
        assert!(things.is_empty());
    }
}
