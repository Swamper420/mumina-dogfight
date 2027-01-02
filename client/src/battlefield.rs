//! What goes on around the pilot, only to be seen, heard and felt: shells over the carriers, burning
//! towns, planes that rush past, and who says what about it.

use std::collections::HashMap;

use dogfight_rules::debris::Cloud;
use dogfight_rules::land::Land;
use dogfight_rules::message::{Mode, Stage, Winner, doing};
use dogfight_rules::{EDGE, Random, gun, lead, smooth};
use glam::{Vec3, vec3};

use crate::desk::{NEARS, Near};
use crate::game::Game;
use crate::scenery;
use crate::sound::{Cue, Say};
use crate::sync::Seen;

/// A carrier shoots at planes this close.
const FLAK: f32 = 2600.;

pub struct Battle {
    dice: Random,
    pub flock: crate::birds::Flock,
    /// Something burns there the whole time.
    fires: Vec<Vec3>,
    /// Scraps of planes that blew up in the air, to warn of them. The server does the damage.
    clouds: Vec<Cloud>,
    /// How far away others were, and whether they came closer. Missiles count from 1000.
    passing: HashMap<u32, (f32, bool)>,
    shells: f32,
    whiz: f32,
    /// From 0 to 1: the ears after a bang, water on the lens, light in the eyes, broken screens.
    pub deaf: f32,
    pub wet: f32,
    pub flash: f32,
    pub glitch: f32,
    /// What was true the last time, to speak up when it changes.
    health: f32,
    jammed: bool,
    warned: bool,
}

impl Battle {
    pub fn new(land: &Land) -> Self {
        let burns = |town: Vec3| {
            let at = town + vec3(66., 0., 52.);
            at.with_y(land.ground(at.x, at.z).max(0.) + 2.)
        };
        Self {
            flock: Default::default(),
            dice: Random(0x00F1_AC00_57A7),
            fires: scenery::towns(land).into_iter().step_by(2).map(burns).collect(),
            clouds: Vec::new(),
            passing: HashMap::new(),
            shells: 0.,
            whiz: 0.,
            deaf: 0.,
            wet: 0.,
            flash: 0.,
            glitch: 0.,
            health: 100.,
            jammed: false,
            warned: false,
        }
    }

    pub fn hurt(&mut self, hard: f32) {
        self.glitch = (self.glitch + 0.35 + hard * 0.03).min(1.);
        self.deaf = self.deaf.max((hard * 0.02).min(0.6));
    }

    pub fn wreck(&mut self, at: Vec3, velocity: Vec3) {
        self.clouds.push(Cloud::new(at, velocity));
    }

    /// We are about to fly into scraps, or already do.
    pub fn scraps_ahead(&self, at: Vec3, velocity: Vec3) -> bool {
        let soon = |c: &Cloud| c.ahead(at, velocity).is_some_and(|(time, _)| time < 2.);
        self.clouds.iter().any(|c| at.distance(c.at) < c.radius() || soon(c))
    }

    pub fn calm(&mut self) {
        (self.deaf, self.wet, self.flash, self.glitch) = (0., 0., 0., 0.);
        self.health = 100.;
        self.passing.clear();
        self.flock = Default::default();
    }
}

impl Game {
    /// An explosion pushes, dazzles and deafens those who are close.
    pub fn felt(&mut self, at: Vec3, size: f32) {
        let far = at.distance(self.camera.view.eye);
        let near = smooth(1500. * size, 30., far);
        let looking = (at - self.camera.view.eye)
            .normalize_or(self.camera.view.forward)
            .dot(self.camera.view.forward)
            .clamp(0., 1.);
        self.camera.shake.shock(near * 1.0);
        self.camera.punch(near * 0.16);
        self.battle.flash = self.battle.flash.max((near * near * (0.40 + 0.65 * looking) * 0.62).min(0.72));
        self.battle.deaf = self.battle.deaf.max(smooth(0.32, 1., near));
        if near > 0.08 {
            self.sounds.play(Cue::Deep, (near * 1.45).min(1.5));
        }
    }

    pub fn round_ends(&mut self, stage: Stage) {
        let Stage::Over { winner, .. } = stage else {
            return;
        };
        let team = self.pilot(self.me).map(|p| p.team);
        let (won, lost) = match winner {
            Winner::Team(t) => (Some(t) == team, Some(t) != team),
            Winner::Pilot(slot) => (slot == self.me, slot != self.me),
            Winner::Nobody => (false, false),
        };
        if won || lost {
            self.sounds.say(if won { Say::Won } else { Say::Lost }, self.now);
        }
    }

    pub fn happen(&mut self, seconds: f32) {
        let flying = self.aboard();
        for (at, size) in std::mem::take(&mut self.effects.bangs) {
            self.sounds.play_at(Cue::Crack, 1.8 * size, at, &self.camera.view);
            if size >= 0.45 {
                self.sounds.play_at(Cue::Boom, 1.25 * size, at, &self.camera.view);
                self.sounds.play_at(Cue::Far, 1.4 * size, at, &self.camera.view);
            }
            self.felt(at, size * 0.95);
        }
        self.sounds.voices = self.prefs.voices;
        self.battle.clouds.retain_mut(|cloud| cloud.step(seconds));
        self.burn();
        self.shell(seconds);
        self.pass(seconds);
        if flying {
            self.feel(seconds);
            self.talk();
            if self.stage.fighting()
                && self.battle.flock.step(&self.gfx.land, self.flight.at, self.flight.velocity, seconds)
            {
                self.tower("The geese have filed a complaint.");
            }
            self.tower_watch();
        } else {
            self.sounds.body(0., 0., 0., self.battle.deaf);
            self.sounds.aero(0., 0., 0., 0., 0.);
        }
        // Update acoustic perspective, terrain-aware valley reverb, storm rain, and low-AGL rush.
        let eye = self.camera.view.eye;
        let ground = self.gfx.land.surface(eye);
        let agl = (eye.y - ground).max(0.);
        let inside = f32::from(u8::from(self.inside()));
        let ride = f32::from(u8::from(self.ride.is_some()));
        let slowmo = f32::from(u8::from(self.replay.plays()));
        // Stronger canyon/mountain reflections when flying low near terrain, open at high altitude.
        let reverb = (0.24 + 0.72 * smooth(1600., 80., agl)).clamp(0.2, 0.96);
        let rain_raw = self.gfx.air.rim.w * smooth(2100., 1600., eye.y);
        let ground_rush = if flying && self.ride.is_none() {
            smooth(48., 6., agl) * smooth(75., 240., self.flight.speed())
        } else {
            0.
        };
        self.sounds.environment(inside, ride, slowmo, reverb, rain_raw, ground_rush);
        let battle = &mut self.battle;
        battle.deaf *= (-0.7 * seconds).exp();
        battle.wet *= (-0.45 * seconds).exp();
        battle.flash *= (-7. * seconds).exp();
        battle.glitch = (battle.glitch - 1.6 * seconds).max(0.);
    }

    /// Keep the fires near the eye going.
    fn burn(&mut self) {
        let eye = self.camera.view.eye;
        for at in &self.battle.fires {
            if at.distance(eye) < 9000. {
                self.effects.keep_burning(*at, 2.4);
            }
        }
    }

    /// Carriers fire at the planes of the other team. It never hits, missiles and guns do that.
    fn shell(&mut self, seconds: f32) {
        let fighting = self.settings.mode != Mode::Alone && self.stage.fighting();
        let battle = &mut self.battle;
        battle.shells += seconds;
        if !fighting || battle.shells < 0.17 {
            return;
        }
        battle.shells = 0.;
        let eye = self.camera.view.eye;
        for p in &self.planes {
            let Some(team) = self.pilots.iter().find(|q| q.slot == p.slot).map(|q| q.team) else {
                continue;
            };
            // Where it really is, not where the server saw it.
            let (at, velocity) =
                if p.slot == self.me { (self.flight.at, self.flight.velocity) } else { (p.at, p.velocity) };
            let base = self.gfx.land.map.layout().bases[usize::from(team == 0)];
            let far = at.distance(base);
            if far > FLAK || at.distance(eye) > 7000. || self.battle.dice.roll() > 0.75 {
                continue;
            }
            let dice = &mut self.battle.dice;
            if dice.roll() < 0.45 {
                let way = dice.ball().normalize_or(Vec3::Y);
                let burst = at + velocity * (0.9 + dice.roll() * 1.6) + way * (60. + dice.roll() * 130.);
                if burst.y > 40. {
                    self.effects.flak(burst);
                    self.sounds.play_at(Cue::Crack, 0.55, burst, &self.camera.view);
                    self.camera.shake.shock(smooth(170., 40., burst.distance(eye)) * 0.4);
                }
            } else {
                let from = base + vec3(dice.both() * 12., 24., dice.both() * 90.);
                let to = lead(from, Vec3::ZERO, at, velocity, gun::SPEED) + dice.ball() * far * 0.05;
                let way = (to - from).normalize_or(Vec3::Y);
                for k in 0..4 {
                    self.effects.shoot(from + way * k as f32 * 38., way * gun::SPEED, false, true);
                }
                self.effects.glow(from, Vec3::ZERO, 9., 0.08, vec3(9., 5.5, 2.4));
            }
        }
    }

    /// Others that come close can be heard, most of all when they rush past.
    fn pass(&mut self, seconds: f32) {
        let view = self.camera.view;
        let own = if self.aboard() { self.flight.velocity } else { Vec3::ZERO };
        let missiles = self.sync.missiles(self.now);
        let planes = self.planes.iter().filter(|p| p.slot != self.me);
        let planes = planes.map(|p| (u32::from(p.slot), p.at, p.velocity, p.doing & doing::BOOST != 0));
        let missiles = missiles.iter().filter(|m| m.from != self.me);
        let missiles = missiles.map(|m| (u32::from(m.id) + 1000, m.at, m.velocity, true));
        let mut nears = [Near::default(); NEARS];
        let mut now = HashMap::new();
        let mut rush = Vec::new();
        for (key, at, velocity, loud) in planes.chain(missiles) {
            let apart = at - view.eye;
            let far = apart.length().max(1.);
            let (before, closing) = self.battle.passing.get(&key).copied().unwrap_or((far, false));
            // One frame may be too short to tell.
            let closer = if (far - before).abs() < 0.02 { closing } else { far < before };
            now.insert(key, (far, closer));
            let relative = velocity - own;
            let pan = apart.dot(view.right()) / far;
            if closing && !closer && far < 130. && relative.length() > 90. {
                rush.push((pan, smooth(130., 15., far)));
            }
            let is_missile = key >= 1000;
            let hears = if loud { 1. } else { 0.62 } / (1. + (far / 85.).powf(1.55));
            let away = relative.dot(apart) / far;
            let cand = Near {
                loud: hears,
                pan: pan * 0.85,
                rate: (343. / (343. + away).max(115.)).clamp(0.45, 2.3),
                open: (1.15 / (1. + far / 260.)).clamp(0.04, 1.),
                boost: if loud && !is_missile { 1. } else { 0. },
                missile: is_missile,
            };
            // Keep the 3 loudest nearby aircraft in slots 0..3 and the loudest missile in slot 3.
            let slot = if is_missile {
                NEARS - 1
            } else {
                (0..NEARS - 1).min_by(|&a, &b| nears[a].loud.total_cmp(&nears[b].loud)).unwrap_or(0)
            };
            if cand.loud > nears[slot].loud {
                nears[slot] = cand;
            }
        }
        self.battle.passing = now;
        self.sounds.near(nears);
        for (pan, near) in rush {
            self.sounds.play_from(Cue::Whoosh, 0.45 + 0.9 * near, pan * 0.7);
            self.camera.shake.shock(0.18 + 0.35 * near);
            self.camera.shake.kick(vec3(-pan.signum() * 1.6 * near, 0.5 * near, 0.));
        }

        // Rounds that miss by little.
        self.battle.whiz -= seconds;
        if self.aboard() && self.battle.whiz <= 0. {
            let at = self.flight.at;
            let close = self.effects.bullets.iter().filter(|b| !b.mine && b.age > 0.05);
            let close = close.map(|b| b.at - at).find(|apart| apart.length() < 24.);
            if let Some(apart) = close {
                self.battle.whiz = 0.09;
                let pan = apart.normalize_or(Vec3::X).dot(view.right());
                self.sounds.whiz(0.5, pan);
                self.camera.shake.shock(0.16);
            }
        }
    }

    /// Water on the lens, and what the body says about the flight.
    fn feel(&mut self, seconds: f32) {
        let land = &self.gfx.land;
        let at = self.flight.at;
        let speed = self.flight.speed();
        if land.ground(at.x, at.z) < -0.5 {
            let spray = smooth(24., 7., at.y) * smooth(90., 180., speed);
            self.battle.wet = (self.battle.wet + spray * seconds * 1.6).min(1.);
        }
        let rough = self.camera.shake.rumble();
        let strain = smooth(5.2, 11.5, self.flight.load()).max(f32::from(u8::from(self.flight.gloc())));
        let wound = smooth(38., 12., self.health).max(self.flight.redout() * 0.65);
        self.sounds.body(rough, strain, wound, self.battle.deaf.max(self.grey * 0.92));
    }

    /// The ground comes closer too quickly.
    pub fn pull_up(&self) -> bool {
        let above = |at: Vec3| at.y - self.gfx.land.surface(at);
        let now = above(self.flight.at);
        let warning = self.flight.pull_up_time(self.plane());
        // Also sample nearer terrain so a ridge doesn't hide below the predicted path.
        [0.8, 1.6, 2.4, warning].into_iter().any(|time| {
            let later = above(self.flight.at + self.flight.velocity * time);
            later < 25. && later < now - 6.
        })
    }

    pub fn stalls(&self) -> bool {
        self.flight.speed() < self.plane().stall_speed(self.flight.at.y) * 1.12
    }

    pub fn leaving(&self) -> bool {
        self.flight.at.x.abs().max(self.flight.at.z.abs()) > EDGE - 300.
    }

    /// Say what the pilot has to know.
    fn talk(&mut self) {
        let now = self.now;
        let flight = &self.flight;
        if self.pull_up() {
            self.sounds.say(Say::PullUp, now);
        }
        if self.threat().is_some() {
            self.sounds.say(Say::Missile, now);
        }
        if self.stalls() {
            self.sounds.say(Say::Stall, now);
        }
        let behind = |p: &&Seen| {
            let apart = p.at - flight.at;
            let far = apart.length();
            self.foe(p.slot)
                && far < 850.
                && flight.forward().dot(apart) < -0.75 * far
                && p.forward().dot(apart) < -0.94 * far
        };
        if self.planes.iter().any(|p| behind(&p)) {
            self.sounds.say(Say::Six, now);
        }
        if self.fuel < crate::game::FUEL * 0.20 && self.refueling.is_none() {
            self.sounds.say(Say::FuelLow, now);
        }
        if self.leaving() {
            self.sounds.say(Say::Border, now);
        }
        if self.jammed && !self.battle.jammed {
            self.sounds.say(Say::GunHot, now);
        }
        if self.health < 35. && self.battle.health >= 35. {
            self.sounds.say(Say::Damage, now);
        } else if self.health >= 100. && self.battle.health < 100. {
            self.sounds.say(Say::Fixed, now);
        }
        self.battle.jammed = self.jammed;
        self.battle.health = self.health;
        if let Stage::Fight { until_ms } = self.stage {
            let left = f64::from(until_ms) - self.sync.server_now(now);
            let last = (0. ..60_000.).contains(&left);
            if last && !self.battle.warned {
                self.sounds.say(Say::Minute, now);
            }
            self.battle.warned = last;
        }
    }
}
