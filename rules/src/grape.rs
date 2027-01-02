//! Miku grape bombing (`2`): drops a giant mother Miku canister that bursts midair into a
//! cluster ("bunch of grapes") of Miku bomblets raining down in a carpet-bombing pattern.

use std::f32::consts::TAU;

use glam::{Quat, Vec3, vec3};

use crate::Random;
use crate::flight::look;
use crate::land::Land;
use crate::message::Slot;

/// Reload cooldown between Miku grape bomb drops, in milliseconds.
pub const COOLDOWN_MS: u32 = 10_000;
/// Seconds before the mother Miku splits into bomblets (or earlier when close to ground).
pub const SPLIT_TIME: f32 = 0.52;
/// Altitude above terrain below which the mother Miku bursts immediately into a carpet.
pub const SPLIT_AGL: f32 = 135.;
/// Number of Miku submunitions per cluster drop.
pub const BOMBLETS: usize = 10;
/// Crisp arcade bomb gravity (m/s²).
pub const GRAVITY: f32 = 38.;
/// Blast radius for each Miku bomblet against planes (m).
pub const BLAST_RADIUS: f32 = 36.;
/// Damage dealt per Miku bomblet hit.
pub const BLAST_DAMAGE: f32 = 42.;

/// One falling Miku submunition after the cluster bursts.
#[derive(Clone, Copy, Debug)]
pub struct Bomblet {
    pub at: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    pub alive: bool,
}

impl Bomblet {
    #[must_use]
    pub fn turn(&self) -> Quat {
        look(self.velocity.normalize_or(Vec3::NEG_Y), Vec3::Y)
    }
}

/// Lifecycle stage of a dropped Miku grape bomb.
#[derive(Clone, Debug)]
pub enum GrapeStage {
    /// Giant mother Miku falling before midair cluster split.
    Carrier { at: Vec3, velocity: Vec3, age: f32 },
    /// Scattered Miku bomblets raining down.
    Cluster(Vec<Bomblet>),
}

/// Events emitted while advancing a [`GrapeCluster`].
#[derive(Clone, Copy, Debug)]
pub enum GrapeEvent {
    /// The mother Miku burst open at this position.
    Split(Vec3),
    /// A Miku bomblet impacted terrain or water at this position.
    Impact(Vec3),
}

/// One active Miku grape bomb drop, simulated deterministically on server and clients.
#[derive(Clone, Debug)]
pub struct GrapeCluster {
    pub owner: Slot,
    pub seed: u32,
    pub stage: GrapeStage,
}

impl GrapeCluster {
    #[must_use]
    pub fn drop(owner: Slot, at: Vec3, velocity: Vec3, seed: u32) -> Self {
        Self { owner, seed, stage: GrapeStage::Carrier { at, velocity, age: 0. } }
    }

    #[must_use]
    pub fn done(&self) -> bool {
        matches!(&self.stage, GrapeStage::Cluster(list) if list.iter().all(|b| !b.alive))
    }

    /// Advance the carrier or its bomblets by `seconds`, collecting burst and impact events.
    pub fn step(&mut self, land: &Land, seconds: f32, events: &mut Vec<GrapeEvent>) {
        match &mut self.stage {
            GrapeStage::Carrier { at, velocity, age } => {
                *age += seconds;
                velocity.y -= GRAVITY * seconds;
                *velocity *= (1. - 0.08 * seconds).max(0.5);
                *at += *velocity * seconds;
                let surface = land.surface(*at);
                if *age >= SPLIT_TIME || at.y - surface <= SPLIT_AGL {
                    let burst_at = at.with_y(at.y.max(surface + 6.));
                    let base_vel = *velocity;
                    let bomblets = Self::burst(burst_at, base_vel, self.seed);
                    self.stage = GrapeStage::Cluster(bomblets);
                    events.push(GrapeEvent::Split(burst_at));
                }
            }
            GrapeStage::Cluster(bomblets) => {
                for b in bomblets.iter_mut().filter(|b| b.alive) {
                    b.age += seconds;
                    b.velocity.y -= GRAVITY * seconds;
                    b.velocity *= (1. - 0.12 * seconds).max(0.5);
                    b.at += b.velocity * seconds;
                    let surface = land.surface(b.at);
                    if b.at.y <= surface || b.age >= 15. {
                        b.at.y = surface;
                        b.alive = false;
                        events.push(GrapeEvent::Impact(b.at));
                    }
                }
            }
        }
    }

    fn burst(at: Vec3, base_vel: Vec3, seed: u32) -> Vec<Bomblet> {
        let mut rng = Random((u64::from(seed) << 32) ^ 0x9E37_79B9_7F4A_7C15);
        let fwd = base_vel.with_y(0.).normalize_or(Vec3::NEG_Z);
        let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
        let mut out = Vec::with_capacity(BOMBLETS);
        for i in 0..BOMBLETS {
            let (ring_side, ring_fwd, down_kick) = if i < 2 {
                // Inner pair drops tight along the flight line.
                let sign = if i == 0 { -1. } else { 1. };
                (sign * 10., sign * 14., -8.)
            } else {
                // Outer ring of 8 fans out into a grape-cluster carpet.
                let angle = (i - 2) as f32 / 8. * TAU + rng.both() * 0.18;
                let radius = 34. + rng.roll() * 14.;
                (angle.cos() * radius, angle.sin() * radius * 1.15, -4. - rng.roll() * 12.)
            };
            let jitter = vec3(rng.both() * 4., rng.both() * 3., rng.both() * 4.);
            let velocity = base_vel + right * ring_side + fwd * ring_fwd + Vec3::Y * down_kick + jitter;
            let offset = right * (ring_side * 0.08) + fwd * (ring_fwd * 0.08);
            out.push(Bomblet { at: at + offset, velocity, age: 0., alive: true });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::Map;

    #[test]
    fn grape_bomb_splits_into_miku_cluster_and_impacts_ground() {
        let land = Map::Island.coarse();
        let mut cluster = GrapeCluster::drop(0, vec3(0., 700., 0.), vec3(0., -15., -220.), 1337);
        let mut splits = 0;
        let mut impacts = Vec::new();
        for _ in 0..600 {
            let mut events = Vec::new();
            cluster.step(&land, 1. / 30., &mut events);
            for ev in events {
                match ev {
                    GrapeEvent::Split(_) => splits += 1,
                    GrapeEvent::Impact(at) => impacts.push(at),
                }
            }
            if cluster.done() {
                break;
            }
        }
        assert_eq!(splits, 1, "mother Miku should burst once");
        assert_eq!(impacts.len(), BOMBLETS, "every Miku bomblet should impact");
        let spread = impacts.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max)
            - impacts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        assert!(spread > 80., "bomblets should fan out into a carpet: {spread}");
    }
}
