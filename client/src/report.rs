//! The claims desk opens once per match, after the replay.
use dogfight_rules::message::{Mode, Pilot, Winner};
use glam::vec2;

use crate::game::Game;
use crate::gfx::text::Font::{Mono, Title};
use crate::gfx::ui::Align::{Left, Right};
use crate::gfx::ui::{Color, Page};

impl Game {
    pub fn report(&self, page: &mut Page, winner: Winner, until_ms: u32) {
        let mine = self.pilot(self.me).map_or(0, |p| p.team);
        let result = match winner {
            Winner::Nobody => "DRAW",
            Winner::Team(t) if t == mine => "VICTORY",
            Winner::Pilot(slot) if slot == self.me => "VICTORY",
            _ => "DEFEAT",
        };
        let title = if let Some(strike) = self.strike {
            format!("MATCH {result}     {} - {}", strike.wins[usize::from(mine)], strike.wins[usize::from(1 - mine)])
        } else {
            format!("MATCH {result}")
        };
        let mut rows: Vec<&Pilot> = self
            .pilots
            .iter()
            .filter(|p| p.stats.fastest_kmh != 0 || p.stats.deaths != 0 || p.stats.kills != 0)
            .collect();
        rows.sort_by_key(|p| {
            (
                self.settings.mode != Mode::Alone && p.team != mine,
                std::cmp::Reverse((p.stats.kills, p.stats.assists)),
                p.stats.deaths,
            )
        });
        let total: u32 = rows.iter().map(|p| p.stats.claims).sum();
        let claim = self.pilot(self.me).map_or(0, |p| p.stats.claims);
        let wait = ((f64::from(until_ms) - self.sync.server_now(self.now)) / 1000.).max(0.).ceil();
        let w = 930_f32.min(page.size.x - 40.);
        let step = 30_f32.min((page.size.y - 212.) / rows.len().max(1) as f32);
        let h = 178. + step * rows.len() as f32;
        let origin = (page.size - vec2(w, h)) / 2.;
        let pos = |x: f32, y: f32| origin + vec2(x * w, y);
        let white = Color::WHITE;
        let gold = Color::ORANGE;
        page.panel(origin, vec2(w, h), Color(0.008, 0.02, 0.035, 0.93));
        page.fill(origin, vec2(w, 3.), gold);
        page.text(pos(0.024, 42.), 30., Left, white, Title, &title);
        page.text(pos(0.975, 39.), 17., Right, Color::DIM, Title, &format!("NEXT MATCH  {wait:.0} s"));
        let columns = [
            ("K", 0.30),
            ("D", 0.35),
            ("A", 0.40),
            ("CRASH", 0.48),
            ("MISSILES", 0.58),
            ("FLARES", 0.67),
            ("RADAR", 0.75),
            ("TOP KM/H", 0.86),
            ("CLAIMS", 0.974),
        ];
        page.text(pos(0.025, 77.), 15., Left, gold, Title, "PILOT");
        for (name, x) in columns {
            page.text(pos(x, 77.), 14., Right, gold, Title, name);
        }
        for (i, p) in rows.iter().enumerate() {
            let y = 87. + i as f32 * step;
            let me = p.slot == self.me;
            let tint = self.color_of(p.slot);
            page.fill(pos(0.014, y), vec2(w * 0.972, step - 1.), if me { gold.fade(0.25) } else { tint.fade(0.10) });
            page.fill(pos(0.014, y), vec2(4., step - 1.), tint);
            let font = (step * 0.72).min(17.);
            let baseline = y + step * 0.5 + font * 0.32;
            page.text_in(pos(0.025, baseline), font, w * 0.23, Left, tint, Title, &p.name);
            let s = p.stats;
            let values = [
                s.kills,
                s.deaths,
                s.assists,
                s.crashes,
                s.missiles,
                s.flares,
                s.radar_hits,
                u32::from(s.fastest_kmh),
                s.claims,
            ];
            for ((name, x), value) in columns.into_iter().zip(values) {
                let text = match name {
                    "CLAIMS" => format!("${value}M"),
                    "RADAR" if self.strike.is_none() => "-".into(),
                    _ => value.to_string(),
                };
                page.text(pos(x, baseline), font - 1., Right, if name == "CLAIMS" { gold } else { white }, Mono, &text);
            }
        }
        let verdict = match claim {
            0 => "No claims. We checked twice.",
            1..=99 => "Your deductible just got its own deductible.",
            100..=249 => "Please return both black boxes.",
            _ => "Your insurer has changed its phone number.",
        };
        page.text(pos(0.025, h - 49.), 21., Left, gold, Title, "AIRCRAFT INSURANCE");
        page.text(pos(0.025, h - 21.), 16., Left, white, Title, verdict);
        page.text(pos(0.975, h - 49.), 21., Right, white, Title, &format!("YOUR BILL   ${claim}M"));
        page.text(pos(0.975, h - 21.), 16., Right, Color::DIM, Title, &format!("ALL CLAIMS   ${total}M"));
    }
}
