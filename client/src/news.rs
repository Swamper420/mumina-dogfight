//! Who got whom, and what to shout about it.

use dogfight_rules::message::{Bonus, Slot, WRITE_OFF, Weapon};
use glam::Vec3;

use crate::game::Game;
use crate::gfx::ui::Color;
use crate::sound::{Cue, Say};

pub struct Line {
    pub by: Option<(String, Color)>,
    pub who: (String, Color),
    pub phrase: &'static str,
    /// We had something to do with it.
    pub ours: bool,
    pub left: f32,
}

#[derive(Default)]
pub struct News {
    pub lines: Vec<Line>,
    pub tower: Option<(&'static str, f64)>,
    last_call: Option<&'static str>,
    clear_at: f64,
    downs: usize,
    /// In the middle of the screen: text, a smaller one below, seconds left.
    pub shout: Option<(String, String, f32)>,
    /// Tactical combat bonus badge shown under the shout (label, seconds left).
    pub bonus: Option<(String, f32)>,
    /// Short cockpit damage caution banner (label, seconds left).
    pub caution: Option<(&'static str, f32)>,
    /// Seconds to show that we hit something, and whether it was a heavy (missile/kill) hit.
    pub hit: f32,
    pub hit_heavy: bool,
    /// Where it hurts from.
    pub hurt_from: Option<(Vec3, f32)>,
    /// Kills without going down, and seconds in which another one counts as double.
    pub streak: u32,
    quick: u32,
    quick_left: f32,
}

fn headline(weapon: Weapon, credited: bool, number: usize) -> &'static str {
    let choices = match (weapon, credited) {
        (Weapon::Debris, false) => {
            ["collected spare parts", "flew through the evidence", "swallowed an engine", "wore somebody's wing"]
        }
        (Weapon::Debris, true) => {
            ["left some parts for", "posted a loose wing to", "littered in front of", "shared the wreckage with"]
        }
        (_, false) => ["forgot about gravity", "inspected the terrain", "parked at cruising speed", "found the floor"],
        (Weapon::Gun, _) => ["perforated", "installed vents in", "made confetti of", "unbolted the wings of"],
        (Weapon::Missile, _) => {
            ["sent express mail to", "gifted a sunburn to", "recalled the warranty on", "microwaved"]
        }
        (Weapon::Ground, _) => ["showed the floor to", "helped land", "found a parking spot for", "grounded"],
    };
    choices[number % choices.len()]
}

impl News {
    pub fn step(&mut self, seconds: f32) {
        self.lines.retain_mut(|line| {
            line.left -= seconds;
            line.left > 0.
        });
        self.hit -= seconds;
        if self.hit <= 0. {
            self.hit_heavy = false;
        }
        self.quick_left -= seconds;
        if let Some(shout) = &mut self.shout {
            shout.2 -= seconds;
        }
        self.shout.take_if(|shout| shout.2 <= 0.);
        if let Some(bonus) = &mut self.bonus {
            bonus.1 -= seconds;
        }
        self.bonus.take_if(|bonus| bonus.1 <= 0.);
        if let Some(caution) = &mut self.caution {
            caution.1 -= seconds;
        }
        self.caution.take_if(|caution| caution.1 <= 0.);
        if let Some(from) = &mut self.hurt_from {
            from.1 -= seconds;
        }
        self.hurt_from.take_if(|from| from.1 <= 0.);
    }

    fn shout(&mut self, text: impl Into<String>, below: impl Into<String>) {
        self.shout = Some((text.into(), below.into(), 2.6));
    }
}

impl Game {
    pub fn tower(&mut self, message: &'static str) {
        if self.now < self.news.clear_at
            || self.news.last_call == Some(message)
            || !self.prefs.voices
            || self.settings.no_hud
            || !self.stage.fighting()
        {
            return;
        }
        self.sounds.play(Cue::Static, 0.32);
        self.news.tower = Some((message, self.now + 4100.));
        self.news.last_call = Some(message);
        self.news.clear_at = self.now + 17_000.;
    }

    pub fn tower_watch(&mut self) {
        if self.now < self.news.clear_at || self.pull_up() || self.threat().is_some() {
            return;
        }
        let at = self.flight.at;
        let clearance = at.y - self.gfx.land.surface(at);
        if clearance < 75. {
            self.tower("You are cleared to stop mowing the lawn.");
        } else if self.flight.up().y < -0.85 {
            self.tower("Your passengers would like their drinks back.");
        } else if self.flight.load() > 7.5 {
            self.tower("Your face is still on the previous heading.");
        } else if self.jammed {
            self.tower("Please allow the toaster to cool down.");
        } else if self.leaving() {
            self.tower("Wrong way. The war is behind you.");
        } else if self.flight.speed() > dogfight_rules::flight::sound_speed(at.y) {
            self.tower("That was our last quiet window.");
        }
    }

    pub fn color_of(&self, slot: Slot) -> Color {
        if slot == self.me {
            Color::WHITE
        } else if self.foe(slot) {
            Color::RED
        } else {
            Color::BLUE
        }
    }

    pub fn name_of(&self, slot: Slot) -> String {
        self.pilot(slot).map_or_else(|| "?".into(), |p| p.name.clone())
    }

    pub fn down_news(&mut self, slot: Slot, by: Option<Slot>, weapon: Weapon) {
        let by = by.filter(|by| *by != slot);
        let line = Line {
            by: by.map(|by| (self.name_of(by), self.color_of(by))),
            who: (self.name_of(slot), self.color_of(slot)),
            phrase: headline(weapon, by.is_some(), self.news.downs + usize::from(slot)),
            ours: slot == self.me || by == Some(self.me),
            left: 6.5,
        };
        self.news.downs += 1;
        self.news.lines.push(line);
        if self.news.lines.len() > 6 {
            self.news.lines.remove(0);
        }
        if slot == self.me {
            self.news.streak = 0;
            let price = self.pilot(self.me).map_or(0, |p| WRITE_OFF[usize::from(p.plane)]);
            let alone = if weapon == Weapon::Debris { "HIT BY DEBRIS" } else { "CRASHED" };
            let cause = by.map_or_else(|| alone.into(), |by| format!("DOWNED BY {}", self.name_of(by)));
            self.news.shout(cause, format!("Insurance claim    ${price}M"));
            if weapon == Weapon::Debris {
                self.tower("That plane was already broken. Now both are.");
            } else if by.is_none() {
                self.tower("Nice landing. Where's the plane?");
            } else {
                self.tower("We've notified your insurance company.");
            }
        } else if by == Some(self.me) {
            let news = &mut self.news;
            news.streak += 1;
            news.quick = if news.quick_left > 0. { news.quick + 1 } else { 1 };
            news.quick_left = 9.;
            let text = match (news.quick, news.streak) {
                (2, _) => "DOUBLE KILL",
                (3, _) => "TRIPLE KILL",
                (4.., _) => "UNSTOPPABLE",
                (_, 5) => "ACE",
                (_, 10) => "DOUBLE ACE",
                _ => "SPLASH ONE",
            };
            let name = self.name_of(slot);
            self.news.shout(text, format!("{name}  +100"));
            self.news.hit = 0.6;
            self.news.hit_heavy = true;
            self.sounds.play(Cue::Kill, 1.);
            let said = match (self.news.quick, self.news.streak) {
                (2.., _) => Say::Double,
                (_, 5 | 10) => Say::Ace,
                (_, streak) if streak % 2 == 0 => Say::GoodKill,
                _ => Say::Splash,
            };
            self.sounds.say(said, self.now);
        }
    }

    pub fn hit_news(&mut self, weapon: Weapon) {
        self.news.hit = if weapon == Weapon::Missile { 0.42 } else { 0.22 };
        self.news.hit_heavy = weapon == Weapon::Missile;
        self.sounds.play(Cue::HitMark, if weapon == Weapon::Missile { 1.25 } else { 0.85 });
        if weapon == Weapon::Missile {
            self.sounds.play(Cue::Crack, 0.35);
        }
    }

    pub fn bonus_news(&mut self, kind: Bonus, points: u16) {
        let label = match kind {
            Bonus::FirstBlood => "FIRST BLOOD",
            Bonus::GunKill => "GUN KILL",
            Bonus::ManeuverKill => "MANEUVER KILL",
            Bonus::Revenge => "REVENGE",
            Bonus::Savior => "SAVIOR",
            Bonus::Bounty => "ACE BOUNTY",
            Bonus::RadarHit => "RADAR HIT",
            Bonus::Evaded => "MISSILE EVADED",
        };
        if kind == Bonus::RadarHit {
            self.news.shout("RADAR HIT", format!("+{points}"));
            self.sounds.play(Cue::Kill, 0.9);
        } else {
            self.news.bonus = Some((format!("{label}  +{points}"), 2.6));
        }
    }
}
