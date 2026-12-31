//! What is left of a plane that blew up: a cloud of scraps that falls, spreads and thins out.

use glam::Vec3;

/// Seconds until the pieces are too far apart to matter.
pub const LIFE: f32 = 3.5;
/// One piece does this much, or up to twice as much.
pub const DAMAGE: f32 = 12.;
/// Pieces hit in a metre of flight, times the cube of the radius.
const THICK: f32 = 950.;

#[derive(Clone, Copy, Debug)]
pub struct Cloud {
    pub at: Vec3,
    pub velocity: Vec3,
    pub age: f32,
}

impl Cloud {
    #[must_use]
    pub fn new(at: Vec3, velocity: Vec3) -> Self {
        Self { at, velocity: velocity * 0.7, age: 0. }
    }

    /// False when it is gone.
    pub fn step(&mut self, seconds: f32) -> bool {
        self.age += seconds;
        self.velocity *= 0.72_f32.powf(seconds);
        self.velocity.y -= crate::flight::GRAVITY * seconds;
        self.at += self.velocity * seconds;
        self.age < LIFE
    }

    #[must_use]
    pub fn radius(&self) -> f32 {
        12. + 27. * self.age
    }

    /// How many pieces hit somebody who flies here for a moment, on average.
    #[must_use]
    pub fn hits(&self, at: Vec3, velocity: Vec3, seconds: f32) -> f32 {
        let radius = self.radius();
        if at.distance(self.at) > radius {
            return 0.;
        }
        (velocity - self.velocity).length() * seconds * THICK / radius.powi(3)
    }

    /// Whoever flies on like this gets into it: in how many seconds, and which way it is shorter to
    /// get around.
    #[must_use]
    pub fn ahead(&self, at: Vec3, velocity: Vec3) -> Option<(f32, Vec3)> {
        let (apart, closing) = (self.at - at, velocity - self.velocity);
        let time = apart.dot(closing) / closing.length_squared().max(1.);
        if time <= 0. || self.age + time > LIFE {
            return None;
        }
        let miss = closing * time - apart;
        let then = Self { age: self.age + time, ..*self };
        (miss.length() < then.radius()).then(|| (time, miss.normalize_or(Vec3::Y)))
    }
}

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::*;

    const SPEED: Vec3 = vec3(0., 0., -250.);

    /// Pieces that hit somebody this far behind who doesn't turn.
    fn follow(behind: f32, aside: f32) -> f32 {
        let mut cloud = Cloud::new(Vec3::ZERO, SPEED);
        let (mut at, mut hits) = (vec3(aside, 0., behind), 0.);
        while cloud.step(1. / 30.) {
            at += SPEED / 30.;
            hits += cloud.hits(at, SPEED, 1. / 30.);
        }
        hits
    }

    #[test]
    fn close_behind_is_dangerous_and_far_behind_or_aside_is_not() {
        let near = follow(60., 0.);
        assert!((1. ..5.).contains(&near), "{near}");
        assert!(follow(150., 0.) < near * 0.6);
        assert!(follow(700., 0.) < 0.05);
        assert!(follow(60., 160.) < 0.05);
    }

    #[test]
    fn it_warns_of_what_is_ahead_and_points_around_it() {
        let cloud = Cloud::new(Vec3::ZERO, SPEED);
        let (time, away) = cloud.ahead(vec3(10., 0., 90.), SPEED).unwrap();
        assert!((0.8..1.5).contains(&time) && away.x > 0.9, "{time} {away}");
        assert!(cloud.ahead(vec3(0., 0., -90.), SPEED).is_none(), "it is behind");
        assert!(cloud.ahead(vec3(300., 0., 90.), SPEED).is_none(), "it is far to the side");
    }
}
