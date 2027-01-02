//! Missiles in the air.

use dogfight_rules::message::{
    Bonus, MissileNow, RADAR_SITE, SAM_A, SAM_B, STRIKE_LOCK_RANGE, Slot, Strike, ToClient, Weapon,
};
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
    pub portal_cooldown_until: u32,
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
        // Without a proper lock or clear line of sight it just flies straight.
        let origin = seat.place(now);
        let to = at.and_then(|slot| self.seat(slot)).filter(|j| {
            let target = &self.seats[*j];
            let target_at = target.place(now);
            let apart = target_at - origin;
            let stealth = dogfight_rules::planes::plane(target.plane).stealth;
            target.alive
                && self.enemies(seat, target)
                && apart.length() < missile::lock_range(stealth) * 1.15
                && seat.flight.forward().angle_between(apart) < missile::CONE * 1.7
                && self.land.visible(origin, target_at)
        });
        let to = if at.is_some_and(Strike::is_site) {
            let slot = at.unwrap();
            let Some(strike) = self.strike else { return };
            // Main Command Radar is shielded while either flanking SAM battery is still active!
            let alive_target = match slot {
                RADAR_SITE => !strike.shield_up() && strike.remaining > 0,
                SAM_A => strike.sams[0] > 0,
                SAM_B => strike.sams[1] > 0,
                _ => false,
            };
            let Some(site) = self.settings.map.layout().strike_target(slot) else { return };
            let apart = site - origin;
            if !self.fighting()
                || seat.team != strike.attackers
                || !alive_target
                || apart.length() > STRIKE_LOCK_RANGE * 1.08
                || seat.flight.forward().angle_between(apart) > missile::CONE * 1.3
                || !self.land.visible(origin, site)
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
            portal_cooldown_until: 0,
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
        let mut evaded: Vec<usize> = Vec::new();
        let mut shots = std::mem::take(&mut self.shots);
        shots.retain_mut(|shot| {
            let target = shot.to.and_then(|slot| self.seat(slot)).filter(|j| self.seats[*j].alive);
            let ground_slot = shot.to.filter(|s| Strike::is_site(*s));
            let ground = ground_slot.is_some();
            let place = if let Some(slot) = ground_slot {
                self.settings.map.layout().strike_target(slot).map(|at| (at, Vec3::ZERO))
            } else {
                target.map(|j| (self.seats[j].place(now), self.seats[j].flight.velocity))
            };
            let dist_before = place.map_or(f32::MAX, |(at, _)| shot.missile.at.distance(at));
            // Diving behind a mountain ridge breaks the seeker's line of sight.
            let masked = !ground
                && shot.missile.age > missile::DROP + 0.12
                && place.is_some_and(|(at, _)| !self.land.visible(shot.missile.at, at));
            if masked {
                shot.to = None;
                if let Some(j) = target
                    && dist_before < 1600.
                {
                    evaded.push(j);
                }
            }
            let guided = if masked { None } else { place };
            let sees = shot.missile.step(guided.or(shot.lure.map(|at| (at, Vec3::ZERO))), seconds);
            // Missiles flying through an active portal pair emerge from the linked portal.
            if now >= shot.portal_cooldown_until {
                for pair in &self.portals {
                    let Some(air_at) = pair.air_at else { continue };
                    let speed = shot.missile.velocity.length().max(250.);
                    if shot.missile.at.distance(air_at) < 32. {
                        shot.missile.at = pair.ground_at + pair.ground_dir * 38.;
                        shot.missile.velocity = pair.ground_dir * speed;
                        shot.portal_cooldown_until = now + 1_200;
                        break;
                    } else if shot.missile.at.distance(pair.ground_at) < 32. {
                        shot.missile.at = air_at + pair.air_dir * 38.;
                        shot.missile.velocity = pair.air_dir * speed;
                        shot.portal_cooldown_until = now + 1_200;
                        break;
                    }
                }
            }
            if !sees {
                if let Some(j) = target
                    && !masked
                    && dist_before < 1100.
                {
                    evaded.push(j);
                }
                shot.to = None;
                shot.lure = None;
            }
            let m = &shot.missile;
            if let Some((at, velocity)) = place
                && closest(m.at, m.velocity, at, velocity, seconds) < if ground { 28. } else { FUSE }
            {
                if let (Some(site_slot), Some(strike)) = (ground_slot, &mut self.strike) {
                    let hit_left = match site_slot {
                        RADAR_SITE if !strike.shield_up() && strike.remaining > 0 => {
                            strike.remaining -= 1;
                            Some(strike.remaining)
                        }
                        SAM_A if strike.sams[0] > 0 => {
                            strike.sams[0] -= 1;
                            Some(strike.sams[0])
                        }
                        SAM_B if strike.sams[1] > 0 => {
                            strike.sams[1] -= 1;
                            Some(strike.sams[1])
                        }
                        _ => None,
                    };
                    if let Some(left) = hit_left {
                        if let Some(i) = self.seat(shot.from) {
                            self.seats[i].stats.radar_hits += 1;
                            self.seats[i].score += 75;
                            if let Some(id) = self.seats[i].player {
                                send(
                                    To::One(id),
                                    &ToClient::Hurting { who: site_slot, health: left, weapon: Weapon::Missile },
                                );
                                send(To::One(id), &ToClient::Bonus { kind: Bonus::RadarHit, points: 75 });
                            }
                        }
                        self.news = true;
                    }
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
        for j in evaded {
            self.award_evaded(j);
        }
        for (from, to, at) in hits {
            send(To::Everyone, &ToClient::Boom { at });
            if let Some(to) = to {
                if let Some(by) = self.seat(from) {
                    self.hurt(to, by, missile::DAMAGE, Weapon::Missile, Some(at));
                } else if Strike::is_site(from) {
                    // Defensive SAM battery impact!
                    let dmg = missile::DAMAGE * 0.72;
                    let seat = &mut self.seats[to];
                    seat.health -= dmg * dogfight_rules::planes::plane(seat.plane).armor;
                    let seed = self.dice.roll().to_bits() ^ self.now ^ u32::from(seat.slot);
                    let to_hit = (at - seat.place(self.now)).normalize_or(Vec3::NEG_Z);
                    let local_dir = (seat.flight.turn.inverse() * to_hit).normalize_or(Vec3::NEG_Z);
                    let newly_broken = seat.damage.inflict(local_dir, seat.health, true, seed);
                    seat.flight.damage = seat.damage;
                    let health = seat.health.max(0.).ceil() as u8;
                    let damage = seat.damage.bits;
                    if let Some(id) = seat.player {
                        send(
                            To::One(id),
                            &ToClient::Hurt {
                                by: None,
                                health,
                                damage,
                                newly_broken,
                                weapon: Weapon::Missile,
                                from: Some(at),
                            },
                        );
                    }
                    if seat.health <= 0. {
                        self.down(to, None, Weapon::Missile);
                    }
                }
            }
        }
    }
}
