//! Missiles in the air.

use dogfight_rules::message::{MissileNow, RADAR_SITE, Slot, ToClient, Weapon};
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
        let to = if at == Some(RADAR_SITE) {
            let Some(strike) = self.strike else { return };
            let apart = self.settings.map.layout().radar() - seat.place(now);
            if !self.fighting()
                || seat.team != strike.attackers
                || strike.remaining == 0
                || apart.length() > missile::RANGE * 1.05
                || seat.flight.forward().angle_between(apart) > missile::CONE * 1.3
            {
                return;
            }
            at
        } else {
            to.map(|j| self.seats[j].slot)
        };
        let flight = &seat.flight;
        let (rack, _) = dogfight_rules::planes::plane(seat.plane).rack(seat.missiles as u8 - 1);
        let shot = Shot {
            id: self.next_shot,
            from: seat.slot,
            to,
            lure: None,
            missile: Missile::leaving(seat.place(now), flight.turn, flight.velocity, rack),
        };
        self.next_shot = self.next_shot.wrapping_add(1);
        self.shots.push(shot);
        let seat = &mut self.seats[i];
        seat.missiles -= 1.;
        seat.stats.missiles += 1;
        seat.launched_at = now;
    }

    pub(crate) fn move_shots(&mut self, seconds: f32) {
        let now = self.now;
        let mut hits = Vec::new();
        let mut shots = std::mem::take(&mut self.shots);
        shots.retain_mut(|shot| {
            let target = shot.to.and_then(|slot| self.seat(slot)).filter(|j| self.seats[*j].alive);
            let ground = shot.to == Some(RADAR_SITE);
            let place = if ground {
                Some((self.settings.map.layout().radar(), Vec3::ZERO))
            } else {
                target.map(|j| (self.seats[j].place(now), self.seats[j].flight.velocity))
            };
            let sees = shot.missile.step(place.or(shot.lure.map(|at| (at, Vec3::ZERO))), seconds);
            if !sees {
                shot.to = None;
                shot.lure = None;
            }
            let m = &shot.missile;
            if let Some((at, velocity)) = place
                && closest(m.at, m.velocity, at, velocity, seconds) < if ground { 25. } else { FUSE }
            {
                if ground
                    && let Some(strike) = &mut self.strike
                    && strike.remaining > 0
                {
                    strike.remaining -= 1;
                    if let Some(i) = self.seat(shot.from) {
                        self.seats[i].stats.radar_hits += 1;
                    }
                    self.news = true;
                }
                hits.push((shot.from, target, at));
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
