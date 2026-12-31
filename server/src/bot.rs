//! Pilots without a player.

use dogfight_rules::flight::{Stick, steer};
use dogfight_rules::message::{RADAR_SITE, Slot, doing};
use dogfight_rules::planes::plane;
use dogfight_rules::{Random, gun, lead, missile, smooth};
use glam::{Vec3, vec3};

use crate::Dogfight;

pub struct Brain {
    dice: Random,
    target: Option<Slot>,
    /// Until it picks a new target.
    bored: f32,
    /// Seconds left of turning away, and where to.
    breaking: f32,
    away: Vec3,
    /// Seconds with the target in the missile's sight.
    lock: f32,
    site_lock: f32,
    reload: f32,
    /// Until it notices a missile again.
    calm: f32,
    /// Its aim wanders around the right spot.
    error: Vec3,
    burst: f32,
}

#[derive(Default)]
pub struct Acts {
    pub flare: bool,
    pub missile: Option<Slot>,
    /// Who got hit by how many rounds.
    pub hit: Option<(Slot, f32)>,
}

impl Brain {
    pub fn new(dice: &mut Random) -> Self {
        Self {
            dice: Random(dice.roll().to_bits().into()),
            target: None,
            bored: 0.,
            breaking: 0.,
            away: Vec3::X,
            lock: 0.,
            site_lock: 0.,
            reload: 6.,
            calm: 0.,
            error: Vec3::ZERO,
            burst: 0.,
        }
    }

    pub fn hurt(&mut self, by: Slot) {
        if self.breaking <= 0. {
            self.breaking = 1.5 + self.dice.roll() * 2.;
            self.away = self.dice.ball();
        }
        if self.dice.roll() < 0.3 {
            self.target = Some(by);
        }
    }

    fn choose(&mut self, game: &Dogfight, i: usize) {
        let me = &game.seats[i];
        let forward = me.flight.forward();
        let near = game.seats.iter().filter(|s| s.alive && game.enemies(me, s)).map(|s| {
            let apart = s.flight.at - me.flight.at;
            // Better in front than behind, and not all on the same one.
            let after = game.seats.iter().filter(|o| o.brain.as_ref().is_some_and(|b| b.target == Some(s.slot)));
            let cost = apart.length() * (1.4 - 0.6 * forward.dot(apart.normalize_or_zero()));
            (s.slot, cost + after.count() as f32 * 1400.)
        });
        self.target = near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(slot, _)| slot);
        self.bored = 10. + self.dice.roll() * 8.;
    }

    pub fn think(&mut self, game: &mut Dogfight, i: usize, seconds: f32) -> Acts {
        let mut acts = Acts::default();
        let skill = f32::from(game.settings.skill);
        self.bored -= seconds;
        self.breaking -= seconds;
        self.reload -= seconds;
        self.calm -= seconds;
        let target = self.target.and_then(|slot| game.seat(slot)).filter(|j| game.seats[*j].alive);
        if target.is_none() || self.bored < 0. {
            self.choose(game, i);
        }
        let target = self.target.and_then(|slot| game.seat(slot)).filter(|j| game.seats[*j].alive);

        let me = &game.seats[i];
        let plane = plane(me.plane);
        let (at, forward) = (me.flight.at, me.flight.forward());
        let mut stick = Stick { throttle: 0.85, ..Stick::default() };
        let mut aim = forward.with_y(0.).normalize_or(Vec3::X);
        let mut fire = false;

        // The first two surviving attack bots fly the objective. Others cover them.
        let raid = game.strike.is_some_and(|s| s.attackers == me.team)
            && (target.is_none()
                || game.seats[..i].iter().filter(|s| s.alive && s.team == me.team && s.brain.is_some()).count() < 2);
        if raid {
            let delta = game.settings.map.layout().radar() - at;
            let far = delta.length();
            aim = (delta + Vec3::Y * 180.).normalize_or(forward);
            stick.boost = far > 4700.;
            if far < 1450. {
                // Extend past the runway to leave room for another pass.
                aim = forward.with_y(0.25).normalize_or(Vec3::Y);
            }
            if (1000. ..missile::RANGE).contains(&far) && forward.angle_between(delta) < missile::CONE {
                self.site_lock += seconds;
                if self.site_lock > missile::LOCK_SECONDS && self.reload <= 0. && me.missiles >= 1. {
                    acts.missile = Some(RADAR_SITE);
                    self.reload = 2.8 - skill * 0.45;
                }
            } else {
                self.site_lock = 0.;
            }
        } else if let Some(j) = target {
            let foe = &game.seats[j];
            let place = foe.place(game.now);
            let far = place.distance(at);
            let ahead = lead(at, me.flight.velocity, place, foe.flight.velocity, gun::SPEED);
            self.error += (self.dice.ball() * (22. - skill * 8.) - self.error) * (seconds * 1.6);
            let spot = if far < 1800. { ahead + self.error * (far / 700.).min(1.5) } else { place };
            aim = (spot - at).normalize_or(forward);
            let off = forward.angle_between(aim);
            // Catch up, but don't fly past.
            stick.boost = far > 1500. && off < 0.6;
            let closing = me.flight.speed() - foe.flight.speed();
            if far < 700. && off < 0.7 && closing > 25. {
                stick.throttle = 0.3;
                stick.brake = far < 420.;
            }
            let straight = forward.angle_between(ahead - at);
            self.burst = if self.burst > 0. { self.burst - seconds } else { self.burst };
            if far < gun::RANGE && straight < 0.075 && self.breaking <= 0. {
                fire = true;
                // Closer, straighter and better pilots hit more.
                let chance = (1.2 - far / gun::RANGE).min(1.) * (1. - straight / 0.085) * (0.7 + 0.35 * skill);
                let rounds = gun::RATE * seconds * chance;
                self.burst = self.burst.max(0.) + rounds;
                if self.burst >= 1. {
                    acts.hit = Some((foe.slot, self.burst.floor()));
                    self.burst = self.burst.fract();
                }
            }
            let sight = place - at;
            if far > 500. && far < missile::RANGE && forward.angle_between(sight) < missile::CONE {
                self.lock += seconds;
                if self.lock > missile::LOCK_SECONDS + (2. - skill) * 0.5 && self.reload < 0. {
                    acts.missile = Some(foe.slot);
                    self.lock = 0.;
                    self.reload = missile::RELOAD + (2. - skill) * 3. + self.dice.roll() * 5.;
                }
            } else {
                self.lock = 0.;
            }
            // Somebody sits behind it and aims.
            let hunted = game.seats.iter().any(|s| {
                let apart = at - s.flight.at;
                s.alive
                    && game.enemies(me, s)
                    && apart.length() < 1000.
                    && s.flight.forward().angle_between(apart) < 0.2
                    && forward.dot(apart) > 0.
            });
            if hunted && self.breaking < -4. && self.dice.roll() < seconds * (0.25 + skill * 0.4) {
                self.breaking = 1.5 + self.dice.roll() * 2.5;
                self.away = self.dice.ball();
            }
        }

        let threat = game.shots.iter().filter(|s| s.to == Some(me.slot));
        let threat = threat.map(|s| s.missile.at).min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)));
        if let Some(from) = threat {
            let far = from.distance(at);
            // The good ones wait until it is close.
            if far < 1500. - skill * 250. {
                self.breaking = self.breaking.max(0.4);
                self.away = (at - from).cross(vec3(0.3, 1., 0.2)).normalize_or(Vec3::X);
            }
            if far < 900. && self.calm < 0. {
                self.calm = 1.;
                acts.flare = self.dice.roll() < 0.22 + 0.16 * skill;
            }
        }
        if self.breaking > 0. {
            let away = self.away.with_y(self.away.y * 0.5);
            aim = (away - forward * away.dot(forward) * 0.7 + forward * 0.15).normalize_or(forward);
            stick.throttle = 1.;
            stick.boost = true;
            fire = false;
        }

        // Around the scraps of whoever just blew up. Beginners don't see them coming.
        if skill > 0. {
            let clouds = game.wrecks.iter().filter(|w| w.of != me.slot);
            let first = clouds.filter_map(|w| w.cloud.ahead(at, me.flight.velocity));
            if let Some((time, away)) = first.min_by(|a, b| a.0.total_cmp(&b.0)) {
                aim = aim
                    .lerp((forward + away).normalize_or(forward), smooth(2.4, 1.2, time) * 0.8)
                    .normalize_or(forward);
            }
        }

        // Stay in the battle, below the ceiling and above all, above the ground.
        if Dogfight::outside(at) {
            aim = (vec3(0., 1500., 0.) - at).normalize_or(Vec3::Y);
        }
        aim.y -= smooth(3300., 4600., at.y) * 0.8;
        let velocity = me.flight.velocity;
        let mut danger: f32 = 0.;
        for ahead in [0.7_f32, 1.5, 2.6, 4., 5.5] {
            let there = at + velocity * ahead;
            let room = there.y - game.land.surface(there);
            danger = danger.max(smooth(260., 60., room) * (1.15 - ahead * 0.06));
        }
        if danger > 0. {
            let up = (forward.with_y(0.).normalize_or(Vec3::X) * 0.5 + Vec3::Y).normalize();
            aim = aim.normalize_or(up).lerp(up, danger.min(1.));
            stick.brake = false;
            stick.boost = stick.boost && danger < 0.4;
        }

        // Trade some turn rate for speed before the wings run out of lift.
        let energy = me.flight.speed() / plane.corner_speed(at.y);
        if energy < 0.95 {
            stick.brake = false;
            stick.throttle = 1.;
            stick.boost = true;
        }
        steer(&me.flight, aim, &mut stick);
        let limit = (0.72 + 0.12 * skill) * smooth(0.42, 0.82, energy) + danger;
        stick.pitch = stick.pitch.clamp(-limit, limit);
        let boosts = stick.boost;
        let braking = stick.brake;
        let seat = &mut game.seats[i];
        // Two steps keep it steady when the server is slow.
        for _ in 0..2 {
            seat.flight.step(plane, &stick, seconds / 2.);
        }
        seat.heard_at = game.now;
        seat.throttle = (seat.flight.power.min(1.) * 100.) as u8;
        seat.doing =
            (u8::from(boosts) * doing::BOOST) | (u8::from(fire) * doing::FIRE) | (u8::from(braking) * doing::BRAKE);
        acts
    }
}
