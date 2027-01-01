//! Remembers the last seconds of the battle, and shows the last kill of a round once more, slowly.

use std::collections::VecDeque;

use dogfight_rules::message::{Slot, Weapon};
use dogfight_rules::smooth;
use glam::{Vec3, vec3};

use crate::effects::AirframeState;
use crate::game::{BLUE, Doing, Game, RED};
use crate::launches::Flown;
use crate::sound::Cue;
use crate::sync::Seen;

/// Kept before a kill, and after it, in ms.
const BEFORE: f64 = 2500.;
const AFTER: f64 = 1150.;
/// Between two pictures of the tape.
const STEP: f64 = 24.;

#[derive(Clone)]
struct Moment {
    at: f64,
    planes: Vec<Seen>,
    missiles: Vec<Flown>,
}

#[derive(Clone)]
pub struct Clip {
    moments: Vec<Moment>,
    /// When somebody was hit, and where.
    when: f64,
    at: Vec3,
    turn: glam::Quat,
    velocity: Vec3,
    pub who: Slot,
    pub by: Slot,
    pub weapon: Weapon,
    plane: u8,
    broken: u16,
    controls: [f32; 4],
}

pub struct Show {
    pub clip: Clip,
    clock: f64,
    boom: bool,
    /// From the one who shoots to the one who is hit.
    way: Vec3,
    /// Seconds since it started.
    pub age: f32,
}

#[derive(Default)]
pub struct Replay {
    tape: VecDeque<Moment>,
    last: Option<Clip>,
    pub show: Option<Show>,
}

impl Moment {
    fn plane(&self, slot: Slot) -> Option<&Seen> {
        self.planes.iter().find(|p| p.slot == slot)
    }
}

impl Clip {
    /// Everything at a time between two pictures.
    fn see(&self, clock: f64) -> Moment {
        let next = self.moments.iter().position(|m| m.at >= clock).unwrap_or(self.moments.len() - 1).max(1);
        let (a, b) = (&self.moments[next - 1], &self.moments[next]);
        let t = ((clock - a.at) / (b.at - a.at).max(1.)).clamp(0., 1.) as f32;
        let plane = |to: &Seen| match a.plane(to.slot) {
            Some(from) if from.at.distance(to.at) < 300. => Seen {
                at: from.at.lerp(to.at, t),
                turn: from.turn.slerp(to.turn, t),
                velocity: from.velocity.lerp(to.velocity, t),
                rates: from.rates.lerp(to.rates, t),
                load: from.load + (to.load - from.load) * t,
                ..*to
            },
            _ => *to,
        };
        let missile = |to: &Flown| match a.missiles.iter().find(|m| m.key == to.key) {
            Some(from) => from.towards(to, t),
            None => *to,
        };
        Moment {
            at: clock,
            planes: b.planes.iter().map(plane).filter(|p| p.slot != self.who || clock < self.when).collect(),
            missiles: b.missiles.iter().map(missile).collect(),
        }
    }
}

/// How much slower than in life it runs, by the seconds from the hit.
fn pace(t: f32) -> f64 {
    // The flash itself passes as quickly as ever, or there would be nothing else to see.
    let slow = smooth(-1.0, -0.5, t) * (1. - smooth(-0.01, 0., t) * smooth(0.30, 0.18, t));
    f64::from(0.95 - 0.73 * slow + 0.16 * smooth(0.3, 0.6, t))
}

impl Replay {
    pub fn plays(&self) -> bool {
        self.show.is_some()
    }

    pub fn record(&mut self, now: f64, planes: Vec<Seen>, missiles: Vec<Flown>) {
        if self.tape.back().is_some_and(|m| now - m.at < STEP) {
            return;
        }
        let moment = Moment { at: now, planes, missiles };
        if let Some(clip) = &mut self.last
            && now < clip.when + AFTER
        {
            clip.moments.push(moment.clone());
        }
        self.tape.push_back(moment);
        while self.tape.front().is_some_and(|m| m.at < now - BEFORE) {
            self.tape.pop_front();
        }
    }

    /// Somebody got somebody. Keep it in case it was the last time.
    #[allow(clippy::too_many_arguments)]
    pub fn caught(
        &mut self,
        now: f64,
        (by, who): (Slot, Slot),
        weapon: Weapon,
        at: Vec3,
        turn: glam::Quat,
        velocity: Vec3,
        plane: u8,
        broken: u16,
        controls: [f32; 4],
    ) {
        let seen = |slot| self.tape.iter().filter(|m| m.plane(slot).is_some()).count();
        // Whoever has just taken off makes no good film.
        if seen(who).min(seen(by)) > 40 {
            let moments = self.tape.iter().cloned().collect();
            self.last = Some(Clip { moments, when: now, at, turn, velocity, who, by, weapon, plane, broken, controls });
        }
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// Begin, if there was a kill not long ago.
    fn start(&mut self, now: f64) -> bool {
        let Some(clip) = self.last.take().filter(|clip| now - clip.when < 90_000.) else {
            return false;
        };
        let first = clip.moments.iter().find_map(|m| Some((m.at, m.plane(clip.by)?.at, m.plane(clip.who)?.at)));
        let Some((clock, by, who)) = first else {
            return false;
        };
        let way = (who - by).with_y(0.).normalize_or(Vec3::X);
        self.show = Some(Show { clip, clock, boom: false, way, age: 0. });
        true
    }
}

impl Game {
    /// Our own plane is in the air and we fly it.
    pub fn aboard(&self) -> bool {
        self.doing == Doing::Fly && !self.replay.plays()
    }

    /// Keep what there is to see right now.
    pub fn record(&mut self, own: Option<Seen>) {
        let mut planes: Vec<Seen> = self.planes.iter().filter(|p| p.slot != self.me).copied().collect();
        planes.extend(own);
        self.replay.record(self.now, planes, self.launches.flown.clone());
    }

    pub fn missiles_seen(&self) -> Vec<Flown> {
        match &self.replay.show {
            Some(show) => show.clip.see(show.clock).missiles,
            None => self.launches.flown.clone(),
        }
    }

    pub fn start_replay(&mut self) {
        if self.doing != Doing::Menu && self.replay.start(self.now) {
            // What flies around now is not in the film.
            self.effects.cut();
            self.sounds.play(Cue::Deep, 0.9);
        }
    }

    pub fn end_replay(&mut self) {
        if self.replay.show.take().is_some() {
            self.effects.cut();
            self.camera.jump(&self.flight);
        }
    }

    /// Go on with the film. Gives the seconds that pass in it.
    pub fn show_replay(&mut self, seconds: f32) -> f32 {
        let Some(show) = &mut self.replay.show else {
            return seconds;
        };
        let clip = &show.clip;
        let slow = pace(((show.clock - clip.when) / 1000.) as f32);
        show.age += seconds;
        show.clock += f64::from(seconds) * 1000. * slow;
        self.planes = clip.see(show.clock).planes;
        // Eyes get used to the light as fast as ever.
        self.battle.flash *= (-7. * seconds).exp();
        let hit = !show.boom && show.clock >= clip.when;
        let (at, turn, velocity, weapon, who, plane_num, broken, controls) =
            (clip.at, clip.turn, clip.velocity, clip.weapon, clip.who, clip.plane, clip.broken, clip.controls);
        show.boom |= hit;
        if show.clock > clip.when + AFTER {
            self.end_replay();
            self.planes = self.sync.planes(self.now);
            return seconds;
        }
        if hit {
            if weapon == Weapon::Missile {
                self.effects.explosion(at, velocity * 0.5, 0.62);
            }
            let color = if self.foe(who) { RED } else { BLUE };
            let (index, thing) = self.plane_thing(plane_num, who, (at, turn), color, 0., 1.);
            let frame = AirframeState {
                plane: index,
                at,
                turn,
                velocity,
                scale: thing.stretch.x,
                paint: thing.paint,
                state: thing.state,
                controls,
            };
            self.effects.shatter_plane(frame, &self.gfx.parts[index], broken, weapon);
            if at.y < self.gfx.land.surface(at) + 14. {
                self.effects.scorch(at, 28.);
            }
            self.sounds.play(Cue::Boom, 1.3);
            self.sounds.play(Cue::Far, 1.);
            self.felt(at, 0.2);
        }
        (f64::from(seconds) * slow) as f32
    }

    /// Where the film is taken from: ahead of who gets hit, with the other one behind.
    pub fn film(&mut self, seconds: f32) {
        let Some(show) = &mut self.replay.show else {
            return;
        };
        let clip = &show.clip;
        let since = ((show.clock - clip.when) / 1000.) as f32;
        let now = clip.see(show.clock);
        let target = now.plane(clip.who).map_or(clip.at + clip.velocity * since.max(0.) * 0.35, |p| p.at);
        if let Some(by) = now.plane(clip.by)
            && since < 0.
        {
            let way = (target - by.at).with_y((target.y - by.at.y) * 0.5).normalize_or(show.way);
            show.way = show.way.lerp(way, 1. - (-3. * seconds).exp()).normalize_or(way);
        }
        // Never straight against the sun, rather from the side.
        let sun = self.gfx.air.sun.truncate();
        let side = show.way.cross(Vec3::Y).normalize_or(Vec3::X);
        let side = if side.dot(sun) < 0. { -side } else { side };
        let dazzled = smooth(0.1, 0.8, -show.way.dot(sun)) * self.gfx.air.dazzles();
        let back = 30. + 62. * smooth(-0.30, 0.35, since) + 8. * smooth(1.5, 0., show.age);
        let (back, aside) = (back * (1. - 0.7 * dazzled), 15. - show.age * 1.6 + back * 0.8 * dazzled);
        let eye = target + show.way * back + side * aside + Vec3::Y * (6.5 + 3. * smooth(0., 1., since));
        let look = target + vec3(0., 1., 0.);
        let ground = self.gfx.land.surface(eye) + 6.;
        self.camera.film(eye.with_y(eye.y.max(ground)), look, 0.80 - 0.10 * smooth(0., 3., show.age), seconds);
    }

    /// Whoever films an explosion closes the lens for it.
    pub fn film_stop(&self) -> f32 {
        let since = |show: &Show| ((show.clock - show.clip.when) / 1000.) as f32;
        self.replay.show.as_ref().map_or(0., |show| {
            let t = since(show);
            0.80 * smooth(-0.04, 0., t) * (1. - 0.55 * smooth(0.25, 1.1, t))
        })
    }

    /// Where shadows have to be sharp.
    pub fn film_focus(&self) -> Option<Vec3> {
        let show = self.replay.show.as_ref()?;
        Some(show.clip.see(show.clock).plane(show.clip.who).map_or(show.clip.at, |p| p.at))
    }
}

#[cfg(test)]
mod tests {
    use glam::Quat;

    use super::*;

    fn plane(slot: Slot, x: f32) -> Seen {
        let (at, turn, velocity) = (vec3(x, 900., 0.), Quat::IDENTITY, Vec3::X * 200.);
        Seen {
            slot,
            at,
            turn,
            velocity,
            rates: Vec3::ZERO,
            load: 1.,
            doing: 0,
            throttle: 90,
            health: 60,
            damage: 0,
            missiles: 4,
        }
    }

    /// Two planes behind each other, one of them gone after three seconds.
    fn battle() -> Replay {
        let mut replay = Replay::default();
        for k in 0..600 {
            let now = f64::from(k) * 10.;
            let x = k as f32 * 2.;
            let mut planes = vec![plane(4, x)];
            if now < 3100. {
                planes.push(plane(7, x + 300.));
            }
            replay.record(now, planes, Vec::new());
            if k == 300 {
                replay.caught(
                    now,
                    (4, 7),
                    Weapon::Gun,
                    vec3(900., 900., 0.),
                    Quat::IDENTITY,
                    Vec3::X * 200.,
                    0,
                    0,
                    [0.; 4],
                );
            }
        }
        replay
    }

    #[test]
    fn a_kill_can_be_seen_again() {
        let mut replay = battle();
        assert!(replay.start(7000.));
        let show = replay.show.as_ref().expect("it started");
        assert!(show.clock < 700. && show.way.x > 0.9);
        let before = show.clip.see(2990.);
        assert!((before.plane(7).expect("still flies").at.x - 898.).abs() < 1.);
        let after = show.clip.see(3050.);
        assert!(after.plane(7).is_none() && after.plane(4).is_some());
        assert!(show.clip.moments.last().is_some_and(|m| m.at > 4000. && m.at < 4200.));
        // Only once.
        replay.show = None;
        assert!(!replay.start(7000.));
    }

    #[test]
    fn it_leaves_time_for_the_scores() {
        let (mut t, mut real) = (-BEFORE / 1000., 0.);
        while t < AFTER / 1000. {
            t += 0.01 * pace(t as f32);
            real += 0.01;
        }
        assert!((4. ..9.).contains(&real), "{real}");
    }

    #[test]
    fn an_old_kill_is_no_final_kill() {
        assert!(!battle().start(200_000.));
    }
}
