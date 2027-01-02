//! Pilots without a player.

use dogfight_rules::damage::bits;
use dogfight_rules::flight::{Env, Stick, steer};
use dogfight_rules::maneuver::{Maneuver, Status};
use dogfight_rules::message::{Mode, RADAR_SITE, SAM_A, SAM_B, STRIKE_LOCK_RANGE, Slot, WeatherKind, doing};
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
    /// Brief throttle cut right after popping flares so they decoy better.
    cool: f32,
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
            cool: 0.,
            error: Vec3::ZERO,
            burst: 0.,
        }
    }

    pub fn hurt(&mut self, by: Slot) {
        if self.breaking <= 0. {
            self.breaking = 1.5 + self.dice.roll() * 2.;
            let side = if self.dice.roll() < 0.5 { 1. } else { -1. };
            self.away = vec3(side, 0.25 + self.dice.roll() * 0.35, self.dice.both() * 0.4).normalize_or(Vec3::X);
        }
        if self.dice.roll() < 0.35 {
            self.target = Some(by);
        }
    }

    fn choose(&mut self, game: &Dogfight, i: usize) {
        let me = &game.seats[i];
        let forward = me.flight.forward();
        let defending = game.strike.is_some_and(|s| s.attackers != me.team);
        let radar = game.settings.map.layout().radar();
        let teams = game.settings.mode != Mode::Alone;
        let near = game.seats.iter().filter(|s| s.alive && game.enemies(me, s)).map(|s| {
            let apart = s.flight.at - me.flight.at;
            // Better in front than behind, and not all on the same one.
            let after = game.seats.iter().filter(|o| o.brain.as_ref().is_some_and(|b| b.target == Some(s.slot)));
            let mut cost = apart.length() * (1.4 - 0.6 * forward.dot(apart.normalize_or_zero()));
            cost += after.count() as f32 * 1400.;
            // Strike defenders prioritize enemy raiders closing on the radar site.
            if defending {
                let to_radar = radar - s.flight.at;
                let far = to_radar.length();
                let heading = s.flight.forward().dot(to_radar.normalize_or_zero()).max(0.);
                if far < 7000. {
                    cost -= (7000. - far) * (0.35 + 0.35 * heading);
                }
            }
            // Clear an enemy that recently hit a friendly teammate (wingman instinct).
            if teams
                && game.seats.iter().any(|ally| {
                    ally.alive
                        && ally.team == me.team
                        && ally.slot != me.slot
                        && ally.hurt_by.iter().any(|(who, at)| *who == s.slot && game.now < at + 5_000)
                })
            {
                cost -= 1300.;
            }
            (s.slot, cost)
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
        self.cool = (self.cool - seconds).max(0.);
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
        let mut locking: Option<Slot> = None;
        let mut want_maneuver: Option<f32> = None;

        // Somebody sits behind it and aims.
        let hunted = game.seats.iter().any(|s| {
            let apart = at - s.flight.at;
            s.alive
                && game.enemies(me, s)
                && apart.length() < 1000.
                && s.flight.forward().angle_between(apart) < 0.2
                && forward.dot(apart) > 0.
        });

        // The first two surviving attack bots with missiles fly the objective. Others cover them.
        let raid = game.strike.is_some_and(|s| s.attackers == me.team)
            && me.missiles >= 1.
            && !hunted
            && (target.is_none()
                || game.seats[..i]
                    .iter()
                    .filter(|s| s.alive && s.team == me.team && s.brain.is_some() && s.missiles >= 1.)
                    .count()
                    < 2);
        let damaged_badly = me.damage.has(bits::ENGINE) || me.damage.lost_surfaces() >= 2;
        let retreat =
            !raid && skill >= 1. && (me.health < 34. || (damaged_badly && me.health < 55.)) && self.breaking <= 0.;
        if raid {
            let strike = game.strike.unwrap();
            let layout = game.settings.map.layout();
            // Phase 1 (SEAD): knock out alive flanking SAM batteries first; Phase 2: Main Command Radar!
            let (site_slot, site) = if strike.shield_up() {
                let sams = layout.sam_sites();
                let mut best: Option<(Slot, Vec3, f32)> = None;
                for (idx, (slot, pos)) in [(SAM_A, sams[0]), (SAM_B, sams[1])].into_iter().enumerate() {
                    if strike.sams[idx] > 0 {
                        let d = pos.distance(at);
                        if best.is_none_or(|b| d < b.2) {
                            best = Some((slot, pos, d));
                        }
                    }
                }
                best.map_or((RADAR_SITE, layout.radar()), |(s, p, _)| (s, p))
            } else {
                (RADAR_SITE, layout.radar())
            };
            let delta = site - at;
            let far = delta.length();
            aim = (delta + Vec3::Y * 140.).normalize_or(forward);
            stick.boost = far > 4200.;
            if far < 1250. {
                // Extend past the runway to leave room for another pass.
                aim = forward.with_y(0.25).normalize_or(Vec3::Y);
            }
            if (850. ..STRIKE_LOCK_RANGE).contains(&far)
                && forward.angle_between(delta) < missile::CONE
                && game.land.visible(at, site)
            {
                self.site_lock += seconds;
                if self.site_lock > missile::LOCK_SECONDS && self.reload <= 0. && me.missiles >= 1. {
                    acts.missile = Some(site_slot);
                    self.reload = 2.6 - skill * 0.45;
                }
            } else {
                self.site_lock = 0.;
            }
            self.lock = 0.;
        } else if retreat {
            // Limp back toward a friendly base or shared airfield to repair.
            let layout = game.settings.map.layout();
            let home = if game.settings.mode == Mode::Alone {
                layout.field
            } else {
                let base = layout.bases[usize::from(me.team)];
                if at.distance(base) < at.distance(layout.field) { base } else { layout.field }
            };
            aim = (home + Vec3::Y * 380. - at).normalize_or(forward);
            stick.throttle = 1.;
            stick.boost = true;
            self.lock = 0.;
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
            let clear = game.land.visible(at, place);
            let straight = forward.angle_between(ahead - at);
            if far < gun::RANGE && straight < 0.075 && self.breaking <= 0. && clear {
                fire = true;
                // Closer, straighter and better pilots hit more.
                let chance = (1.2 - far / gun::RANGE).min(1.) * (1. - straight / 0.085) * (0.7 + 0.35 * skill);
                let rounds = gun::RATE * seconds * chance;
                self.burst = self.burst.max(0.) + rounds;
                if self.burst >= 1. {
                    acts.hit = Some((foe.slot, self.burst.floor()));
                    self.burst = self.burst.fract();
                }
            } else {
                self.burst = 0.;
            }
            let sight = place - at;
            let foe_plane = dogfight_rules::planes::plane(foe.plane);
            let foe_agl = (place.y - game.land.surface(place)).max(0.);
            let rate = missile::lock_rate(
                far,
                sight,
                foe.flight.forward(),
                foe.doing & doing::BOOST != 0,
                foe_plane.stealth,
                foe_agl,
                place.y,
            );
            if far > 500. && rate > 0. && forward.angle_between(sight) < missile::CONE && clear {
                self.lock += seconds * rate;
                if self.lock > 0.25 && me.missiles >= 1. {
                    locking = Some(foe.slot);
                }
                if self.lock > missile::LOCK_SECONDS + (2. - skill) * 0.5 && self.reload < 0. {
                    acts.missile = Some(foe.slot);
                    self.lock = 0.;
                    self.reload = missile::RELOAD + (2. - skill) * 3. + self.dice.roll() * 5.;
                }
            } else {
                self.lock = 0.;
            }
            // Skilled pilots can tap High-G drift in a close turning merge to swing their nose inside.
            if skill >= 1.
                && far < 900.
                && off > 0.75
                && me.flight.speed() > plane.stall_speed(at.y) * 1.45
                && self.breaking <= 0.
            {
                stick.brake = true;
            }
            // Skilled Sukhoi bots can pull a Cobra in a close merge.
            if skill >= 1.
                && plane.maneuver == Maneuver::Cobra
                && far < 700.
                && off < 0.5
                && self.dice.roll() < seconds * (0.15 * skill)
            {
                want_maneuver = Some(0.);
            }
        } else {
            self.lock = 0.;
            self.burst = 0.;
        }

        if hunted && self.breaking < -4. && self.dice.roll() < seconds * (0.25 + skill * 0.4) {
            self.breaking = 1.5 + self.dice.roll() * 2.5;
            let side = if self.dice.roll() < 0.5 { 1. } else { -1. };
            let perp = forward.cross(Vec3::Y).normalize_or(Vec3::X) * side;
            let climb = if at.y - game.land.surface(at) < 420. { 0.45 } else { self.dice.both() * 0.35 };
            self.away = (perp + Vec3::Y * climb).normalize_or(Vec3::X);
            if skill >= 1. && matches!(plane.maneuver, Maneuver::Roll | Maneuver::Break) {
                want_maneuver = Some(side);
            }
        }

        let threat = game.shots.iter().filter(|s| s.to == Some(me.slot));
        let threat = threat.map(|s| s.missile.at).min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)));
        if let Some(from) = threat {
            let far = from.distance(at);
            // The good ones wait until it is close, then notch perpendicular to the missile.
            if far < 1500. - skill * 250. {
                let fresh = self.breaking <= 0.;
                self.breaking = self.breaking.max(0.45);
                if fresh {
                    let sign = if self.dice.roll() < 0.5 { 1. } else { -1. };
                    let beam = (at - from).cross(Vec3::Y).normalize_or(Vec3::X) * sign;
                    let lift = if at.y - game.land.surface(at) < 420. { 0.45 } else { 0.15 };
                    self.away = (beam + Vec3::Y * lift).normalize_or(Vec3::X);
                    if skill >= 1. && plane.maneuver == Maneuver::Break && far < 1150. {
                        want_maneuver = Some(sign);
                    }
                }
            }
            if far < 900. && self.calm < 0. {
                self.calm = 1.;
                acts.flare = self.dice.roll() < 0.25 + 0.18 * skill;
                if acts.flare {
                    self.cool = 0.6;
                }
            }
        }
        if self.breaking > 0. {
            let away = self.away.with_y(self.away.y * 0.55);
            aim = (away - forward * away.dot(forward) * 0.6 + forward * 0.15).normalize_or(forward);
            stick.throttle = if self.cool > 0. { 0.35 } else { 1. };
            stick.boost = self.cool <= 0.;
            fire = false;
        }
        if self.cool > 0. {
            stick.boost = false;
            stick.throttle = stick.throttle.min(0.4);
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
        if energy < 0.95 && self.cool <= 0. {
            stick.brake = false;
            stick.throttle = 1.;
            stick.boost = true;
        }
        steer(&me.flight, aim, &mut stick);
        let limit = (0.72 + 0.12 * skill) * smooth(0.42, 0.82, energy) + danger;
        stick.pitch = stick.pitch.clamp(-limit, limit);
        let height = (at.y - game.land.surface(at)).max(0.);
        let sky = game.settings.sky(game.round);
        let turbulence = if sky.weather == WeatherKind::Storm { 0.45 } else { 0.05 };
        let env = Env { agl: height, turbulence };
        let seat = &mut game.seats[i];
        seat.flight.damage = seat.damage;
        if danger > 0.2 && seat.flight.status(plane, height, 22.) == Status::Active {
            // Abort maneuver immediately if getting close to terrain.
            seat.flight.toggle(plane, height, 22., 0.);
        } else if let Some(side) = want_maneuver
            && danger < 0.05
            && seat.flight.status(plane, height, 22.) == Status::Ready
        {
            seat.flight.toggle(plane, height, 22., side);
        }
        let mut boosts = stick.boost;
        let mut braking = stick.brake;
        // Two steps keep it steady when the server is slow.
        for _ in 0..2 {
            let applied = seat.flight.step_env(plane, &stick, env, seconds / 2.);
            boosts = applied.boost;
            braking = applied.brake;
        }
        let maneuvering = seat.flight.status(plane, height, 22.) == Status::Active;
        let high_g = seat.flight.high_g() > 0.25;
        if maneuvering || high_g {
            seat.maneuver_until = game.now + 2_500;
        }
        seat.load = seat.flight.load();
        seat.locking = locking;
        seat.heard_at = game.now;
        seat.throttle = (seat.flight.power.min(1.) * 100.) as u8;
        seat.doing = (u8::from(boosts) * doing::BOOST)
            | (u8::from(fire) * doing::FIRE)
            | (u8::from(braking) * doing::BRAKE)
            | (u8::from(maneuvering) * doing::MANEUVER)
            | (u8::from(high_g) * doing::HIGH_G);
        acts
    }
}
