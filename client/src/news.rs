//! Who got whom, and what to shout about it.

use dogfight_rules::message::{Slot, Weapon};
use glam::Vec3;

use crate::game::Game;
use crate::gfx::ui::Color;
use crate::sound::{Cue, Say};

pub struct Line {
    pub by: Option<(String, Color)>,
    pub who: (String, Color),
    pub weapon: Weapon,
    /// We had something to do with it.
    pub ours: bool,
    pub left: f32,
}

#[derive(Default)]
pub struct News {
    pub lines: Vec<Line>,
    /// In the middle of the screen: text, a smaller one below, seconds left.
    pub shout: Option<(String, String, f32)>,
    /// Seconds to show that we hit something.
    pub hit: f32,
    /// Where it hurts from.
    pub hurt_from: Option<(Vec3, f32)>,
    /// Kills without going down, and seconds in which another one counts as double.
    pub streak: u32,
    quick: u32,
    quick_left: f32,
}

impl News {
    pub fn step(&mut self, seconds: f32) {
        self.lines.retain_mut(|line| {
            line.left -= seconds;
            line.left > 0.
        });
        self.hit -= seconds;
        self.quick_left -= seconds;
        if let Some(shout) = &mut self.shout {
            shout.2 -= seconds;
        }
        self.shout.take_if(|shout| shout.2 <= 0.);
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
            weapon,
            ours: slot == self.me || by == Some(self.me),
            left: 6.5,
        };
        self.news.lines.push(line);
        if self.news.lines.len() > 6 {
            self.news.lines.remove(0);
        }
        if slot == self.me {
            self.news.streak = 0;
            let text = by.map(|by| format!("by {}", self.name_of(by))).unwrap_or_default();
            self.news.shout("SHOT DOWN", text);
            if by.is_none() {
                self.news.shout("CRASHED", "Mind the ground");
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
        self.news.hit = 0.22;
        self.sounds.play(Cue::Click, if weapon == Weapon::Missile { 1.4 } else { 0.8 });
        if weapon == Weapon::Missile {
            self.sounds.play(Cue::Crack, 0.35);
        }
    }
}
