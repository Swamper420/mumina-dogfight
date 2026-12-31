//! Planes that blew up, and those who fly through what is left of them.

use dogfight_rules::debris::{Cloud, DAMAGE};
use dogfight_rules::message::{Slot, ToClient, Weapon};
use glam::Vec3;
use mumina_arcade_sdk::To;

use crate::{Dogfight, send};

pub struct Wreck {
    pub of: Slot,
    /// Who shot it down.
    by: Option<Slot>,
    pub cloud: Cloud,
}

impl Wreck {
    pub fn new(of: Slot, by: Option<Slot>, at: Vec3, velocity: Vec3) -> Self {
        Self { of, by, cloud: Cloud::new(at, velocity) }
    }
}

impl Dogfight {
    pub(crate) fn move_wrecks(&mut self, seconds: f32) {
        let now = self.now;
        let mut wrecks = std::mem::take(&mut self.wrecks);
        wrecks.retain_mut(|w| w.cloud.step(seconds) && w.cloud.at.y > self.land.surface(w.cloud.at));
        for wreck in &wrecks {
            for i in 0..self.seats.len() {
                let seat = &self.seats[i];
                if !seat.alive || seat.slot == wreck.of {
                    continue;
                }
                let velocity = seat.flight.velocity;
                let hits = wreck.cloud.hits(seat.place(now), velocity, seconds);
                if hits > 0. && self.dice.roll() < hits {
                    let hard = ((velocity - wreck.cloud.velocity).length() / 200.).clamp(0.75, 1.5);
                    let amount = DAMAGE * (1. + self.dice.roll()) * hard;
                    self.scrap(i, wreck.by, amount);
                }
            }
        }
        // Whoever went down just now left another one.
        wrecks.append(&mut self.wrecks);
        self.wrecks = wrecks;
    }

    /// A piece hits a plane. Only an enemy who made the wreck gets anything for it.
    fn scrap(&mut self, i: usize, by: Option<Slot>, amount: f32) {
        if !self.fighting() {
            return;
        }
        let by = by.and_then(|by| self.seat(by)).filter(|by| self.enemies(&self.seats[*by], &self.seats[i]));
        let by = by.or_else(|| self.blamed(i));
        let seat = &mut self.seats[i];
        seat.health -= amount * dogfight_rules::planes::plane(seat.plane).armor;
        let health = seat.health.max(0.).ceil() as u8;
        if let Some(id) = seat.player {
            send(To::One(id), &ToClient::Hurt { by: None, health, weapon: Weapon::Debris });
        }
        if seat.health <= 0. {
            self.down(i, by, Weapon::Debris);
        }
    }
}
