//! What both halves of Dogfight have to agree on. Forward is -z, up is +y, and all is in metres,
//! seconds and radians.

pub mod flight;
pub mod land;
pub mod message;
pub mod missile;
pub mod planes;

use glam::{Vec3, vec3};

/// Where the sun is. The light on the land is baked, so `tools` has the same.
pub const SUN: Vec3 = vec3(-0.62, 0.36, 0.697);

/// Planes in the air at once, bots included.
pub const MOST_PLANES: usize = 16;
pub const HEALTH: f32 = 100.;

/// The battle takes place this far around the middle. Whoever goes on gets turned around.
pub const EDGE: f32 = 12_500.;
pub const CEILING: f32 = 6_000.;

pub mod gun {
    pub const SPEED: f32 = 1150.;
    pub const RANGE: f32 = 1500.;
    pub const DAMAGE: f32 = 3.2;
    /// Rounds each second.
    pub const RATE: f32 = 25.;
    /// Seconds of fire before it is too hot.
    pub const HEAT: f32 = 3.2;
}

/// One carrier for each team. Their own planes get repaired and rearmed around them.
pub const BASES: [Vec3; 2] = [vec3(-8600., 0., 2500.), vec3(6500., 0., -1700.)];
/// Which way the carriers point, as a turn around y.
pub const BASE_TURNS: [f32; 2] = [0.4, 2.7];
pub const BASE_REACH: f32 = 1100.;
/// The airfield helps everybody.
pub const FIELD: Vec3 = vec3(3300., 16., 5200.);
pub const FIELD_TURN: f32 = 0.35;

/// Does a plane at `at` get repaired there?
#[must_use]
pub fn repairs(at: Vec3, team: Option<u8>) -> bool {
    let near = |base: Vec3| at.y < 900. && at.with_y(0.).distance(base.with_y(0.)) < BASE_REACH;
    near(FIELD) || BASES.iter().enumerate().any(|(i, base)| near(*base) && team.is_none_or(|t| usize::from(t) == i))
}

/// Where something at `at` moving with `velocity` is once a round from `from` gets there.
#[must_use]
pub fn lead(from: Vec3, from_velocity: Vec3, at: Vec3, velocity: Vec3, speed: f32) -> Vec3 {
    let relative = velocity - from_velocity;
    let mut time = from.distance(at) / speed;
    for _ in 0..3 {
        time = from.distance(at + relative * time) / speed;
    }
    at + relative * time
}

/// From 0 to 1 while `x` goes from `a` to `b`.
#[must_use]
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A small generator of random numbers.
#[derive(Clone, Debug)]
pub struct Random(pub u64);

impl Random {
    /// From 0 to 1.
    pub fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1_u64 << 24) as f32
    }

    /// From -1 to 1.
    pub fn both(&mut self) -> f32 {
        self.roll() * 2. - 1.
    }

    /// Somewhere in a ball around zero.
    pub fn ball(&mut self) -> Vec3 {
        loop {
            let at = vec3(self.both(), self.both(), self.both());
            if at.length_squared() <= 1. {
                return at;
            }
        }
    }
}
