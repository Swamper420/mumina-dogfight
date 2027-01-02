//! The others, a moment ago: smooth movement out of what the server says thirty times a second.

use std::collections::VecDeque;

use dogfight_rules::flight::GRAVITY;
use dogfight_rules::message::{MissileNow, Now, Slot, World};
use glam::{Quat, Vec3};

/// How far behind the others are drawn, in ms. Hides messages that come late.
const DELAY: f64 = 105.;
const KEPT: usize = 24;

#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub slot: Slot,
    pub at: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
    /// How it turns around its own axes, in radians per second.
    pub rates: Vec3,
    pub load: f32,
    pub doing: u8,
    pub throttle: u8,
    pub health: u8,
    pub damage: u8,
    /// On their racks.
    pub missiles: u8,
}

impl Seen {
    pub fn forward(&self) -> Vec3 {
        self.turn * Vec3::NEG_Z
    }
}

#[derive(Default)]
pub struct Sync {
    worlds: VecDeque<World>,
    /// Clock of the server minus ours, in ms.
    ahead: Option<f64>,
}

impl Sync {
    pub fn hear(&mut self, world: World, now: f64) {
        let ahead = f64::from(world.now_ms) - now;
        // The quickest message tells the time best. Clocks drift, so forget slowly.
        self.ahead = Some(match self.ahead {
            Some(old) if (ahead - old).abs() < 1500. => old.max(ahead) - 0.05,
            _ => ahead,
        });
        if self.worlds.back().is_some_and(|last| last.now_ms >= world.now_ms) {
            // A new round, or out of order.
            self.worlds.clear();
        }
        self.worlds.push_back(world);
        if self.worlds.len() > KEPT {
            self.worlds.pop_front();
        }
    }

    pub fn server_now(&self, now: f64) -> f64 {
        now + self.ahead.unwrap_or(0.)
    }

    pub fn latest(&self) -> Option<&World> {
        self.worlds.back()
    }

    /// The two states around the moment to draw, how far between them, and seconds past the last.
    fn around(&self, now: f64) -> Option<(&World, &World, f32, f32)> {
        let at = self.server_now(now) - DELAY;
        let next = self.worlds.iter().position(|w| f64::from(w.now_ms) >= at);
        match next {
            Some(0) => {
                let first = &self.worlds[0];
                Some((first, first, 0., 0.))
            }
            Some(i) => {
                let (a, b) = (&self.worlds[i - 1], &self.worlds[i]);
                let long = f64::from(b.now_ms - a.now_ms).max(1.);
                Some((a, b, ((at - f64::from(a.now_ms)) / long) as f32, 0.))
            }
            None => {
                let last = self.worlds.back()?;
                let late = ((at - f64::from(last.now_ms)) / 1000.).min(0.3) as f32;
                Some((last, last, 0., late))
            }
        }
    }

    pub fn planes(&self, now: f64) -> Vec<Seen> {
        let Some((a, b, t, late)) = self.around(now) else {
            return Vec::new();
        };
        let long = (f64::from(b.now_ms.saturating_sub(a.now_ms)).max(20.) / 1000.) as f32;
        let mix = |to: &Now| {
            let from = a.planes.iter().find(|p| p.slot == to.slot).unwrap_or(to);
            // Who took off again didn't fly there.
            let from = if from.pose.at.distance(to.pose.at) > 400. { to } else { from };
            let velocity = from.pose.velocity.lerp(to.pose.velocity, t);
            let (before, after) = (from.pose.turn(), to.pose.turn());
            let after = if before.dot(after) < 0. { -after } else { after };
            let turn = before.slerp(after, t);
            // The nose can pitch up without the flight path following it.
            let force = (to.pose.velocity - from.pose.velocity) / (long * GRAVITY) + Vec3::Y;
            Seen {
                slot: to.slot,
                at: from.pose.at.lerp(to.pose.at, t) + velocity * late,
                turn,
                load: force.dot(turn * Vec3::Y),
                velocity,
                rates: (before.inverse() * after).to_scaled_axis() / long,
                doing: to.doing,
                throttle: to.throttle,
                health: to.health,
                damage: to.damage,
                missiles: to.missiles,
            }
        };
        b.planes.iter().map(mix).collect()
    }

    pub fn missiles(&self, now: f64) -> Vec<MissileNow> {
        let Some((a, b, t, late)) = self.around(now) else {
            return Vec::new();
        };
        let mix = |to: &MissileNow| {
            let from = a.missiles.iter().find(|m| m.id == to.id).unwrap_or(to);
            let velocity = from.velocity.lerp(to.velocity, t);
            MissileNow { at: from.at.lerp(to.at, t) + velocity * late, velocity, ..*to }
        };
        b.missiles.iter().map(mix).collect()
    }
}

#[cfg(test)]
mod tests {
    use dogfight_rules::message::Pose;

    use super::*;

    fn world(now_ms: u32) -> World {
        let at = Vec3::X * now_ms as f32 * 0.2;
        World {
            now_ms,
            planes: vec![Now {
                slot: 3,
                pose: Pose::new(at, Quat::IDENTITY, Vec3::X * 200.),
                doing: 0,
                throttle: 100,
                health: 100,
                damage: 0,
                missiles: 4,
            }],
            missiles: Vec::new(),
            portals: Vec::new(),
        }
    }

    #[test]
    fn a_remote_cobra_does_not_turn_pitch_rate_into_g_force() {
        let mut sync = Sync::default();
        for (t, angle) in [(0, 0.), (33, 0.1)] {
            let mut frame = world(t);
            frame.planes[0].pose = Pose::new(Vec3::ZERO, Quat::from_rotation_x(angle), Vec3::NEG_Z * 160.);
            sync.hear(frame, f64::from(t));
        }
        let p = sync.planes(DELAY + 16.)[0];
        assert!(p.rates.x > 2. && (p.load - 1.).abs() < 0.01);
    }

    #[test]
    fn planes_move_evenly_though_messages_dont_come_evenly() {
        let mut sync = Sync::default();
        for k in 0..12_u32 {
            let late = f64::from(k % 3) * 20.;
            sync.hear(world(5000 + k * 33), f64::from(k) * 33. + late);
        }
        let place = |now| sync.planes(now)[0].at.x;
        let step = place(320.) - place(310.);
        assert!((step - 2.).abs() < 0.05, "{step}");
        // And a little further than the last message.
        assert!(place(600.) > place(400.));
        assert!(place(5000.) - place(400.) < 80.);
    }
}
