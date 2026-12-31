//! Missiles in the air.

use dogfight_rules::message::{MissileNow, Slot, ToClient, Weapon};
use dogfight_rules::missile::{self, FUSE, LIFE, Missile, PAUSE, closest};
use glam::Vec3;
use mumina_arcade_sdk::To;

use crate::{Dogfight, send};

pub struct Shot {
    pub id: u16,
    pub from: Slot,
    pub to: Option<Slot>,
    /// The flare it follows instead.
    pub lure: Option<Vec3>,
    pub missile: Missile,
}

impl Shot {
    pub fn now(&self) -> MissileNow {
        MissileNow { id: self.id, from: self.from, to: self.to, at: self.missile.at, velocity: self.missile.velocity }
    }
}

impl Dogfight {
    pub(crate) fn launch(&mut self, i: usize, at: Option<Slot>) {
        let now = self.now;
        let seat = &self.seats[i];
        if !seat.alive || seat.missiles < 1. || now < seat.launched_at + (PAUSE * 950.) as u32 {
            return;
        }
        // Without a proper lock it just flies straight.
        let to = at.and_then(|slot| self.seat(slot)).filter(|j| {
            let target = &self.seats[*j];
            let apart = target.place(now) - seat.place(now);
            target.alive
                && self.enemies(seat, target)
                && apart.length() < missile::RANGE * 1.15
                && seat.flight.forward().angle_between(apart) < missile::CONE * 1.7
        });
        let to = to.map(|j| self.seats[j].slot);
        let flight = &seat.flight;
        let side = if (seat.missiles as u8).is_multiple_of(2) { 1. } else { -1. };
        let shot = Shot {
            id: self.next_shot,
            from: seat.slot,
            to,
            lure: None,
            missile: Missile {
                at: seat.place(now) + flight.right() * 3. * side - flight.up() * 1.2,
                velocity: flight.velocity - flight.up() * 6.,
                age: 0.,
            },
        };
        self.next_shot = self.next_shot.wrapping_add(1);
        self.shots.push(shot);
        let seat = &mut self.seats[i];
        seat.missiles -= 1.;
        seat.launched_at = now;
    }

    pub(crate) fn move_shots(&mut self, seconds: f32) {
        let now = self.now;
        let mut hits = Vec::new();
        let mut shots = std::mem::take(&mut self.shots);
        shots.retain_mut(|shot| {
            let target = shot.to.and_then(|slot| self.seat(slot)).filter(|j| self.seats[*j].alive);
            let place = target.map(|j| (self.seats[j].place(now), self.seats[j].flight.velocity));
            let sees = shot.missile.step(place.or(shot.lure.map(|at| (at, Vec3::ZERO))), seconds);
            if !sees {
                shot.to = None;
                shot.lure = None;
            }
            let m = &shot.missile;
            if let (Some(j), Some((at, velocity))) = (target, place)
                && closest(m.at, m.velocity, at, velocity, seconds) < FUSE
            {
                hits.push((shot.from, Some(j), at));
                return false;
            }
            if self.land.surface(m.at) > m.at.y {
                hits.push((shot.from, None, m.at));
                return false;
            }
            m.age < LIFE
        });
        self.shots = shots;
        for (from, to, at) in hits {
            send(To::Everyone, &ToClient::Boom { at });
            if let (Some(to), Some(by)) = (to, self.seat(from)) {
                self.hurt(to, by, missile::DAMAGE, Weapon::Missile);
            }
        }
    }
}
