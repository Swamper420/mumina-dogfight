//! One launch per round. The sides swap jobs without moving pilots between teams.
use dogfight_rules::message::{RADAR_HITS, Stage, Strike, Winner};
use glam::{Vec3, vec3};

use crate::{Dogfight, OVER_MS, bot::Brain};

impl Dogfight {
    pub(super) fn ready_strike(&mut self, previous: Option<Strike>) {
        self.stage = Stage::Ready { launch_ms: None };
        self.strike = Some(Strike {
            wins: previous.filter(|s| !s.finished()).map_or([0; 2], |s| s.wins),
            attackers: previous.map_or(0, |s| 1 - s.attackers),
            remaining: RADAR_HITS,
        });
        self.fill_up();
        for seat in &mut self.seats {
            if seat.brain.is_some() {
                seat.brain = Some(Brain::new(&mut self.dice));
            }
        }
        self.countdown(previous.is_some());
    }

    fn countdown(&mut self, intermission: bool) {
        let Stage::Ready { launch_ms } = self.stage else { return };
        let human = self.seats.iter().any(|s| s.ready && s.player.is_some());
        let both = (0..2).all(|team| self.seats.iter().any(|s| s.ready && s.team == team));
        if !human || !both {
            if launch_ms.is_some() {
                self.stage = Stage::Ready { launch_ms: None };
                self.news = true;
            }
        } else if intermission || launch_ms.is_some_and(|t| self.now >= t) {
            self.stage = Stage::Strike;
            for i in 0..self.seats.len() {
                if self.seats[i].ready {
                    self.take_off(i);
                }
            }
        } else if launch_ms.is_none() {
            self.stage = Stage::Ready { launch_ms: Some(self.now + 5000) };
            self.news = true;
        }
    }

    pub(super) fn strike_stage(&mut self, mut strike: Strike) {
        match self.stage {
            Stage::Ready { .. } => self.countdown(false),
            Stage::Strike => {
                let team = strike.attackers;
                let alive = |team| self.seats.iter().any(|s| s.team == team && s.alive);
                // Simultaneous losses favour the defenders if the radar survived.
                let winner = if strike.remaining == 0 {
                    team
                } else if !alive(team) {
                    1 - team
                } else if !alive(1 - team) {
                    team
                } else {
                    return;
                };
                strike.wins[usize::from(winner)] += 1;
                self.strike = Some(strike);
                self.shots.clear();
                self.finish(Winner::Team(winner), if strike.finished() { OVER_MS } else { 8000 });
            }
            Stage::Over { until_ms, .. } if self.now >= until_ms => {
                self.round += 1;
                self.reset_seats(strike.finished());
                self.ready_strike(Some(strike));
            }
            Stage::Over { .. } | Stage::Fight { .. } => {}
        }
    }

    // The island runway is surrounded by cliffs. Approach over the open bay.
    pub(super) fn strike_spawn(&self, attacking: bool, shift: Vec3) -> (Vec3, Vec3) {
        let site = self.settings.map.layout().radar();
        let (outward, start) = if self.settings.map == dogfight_rules::land::Map::Island {
            (vec3(0.8, 0., 0.6), 8000.)
        } else {
            (-site.with_y(0.).normalize(), 9600.)
        };
        let distance = if attacking { start } else { 1800. };
        let at = site + outward * distance + vec3(shift.x * 0.45, 1200. + shift.y, shift.z * 0.45);
        (at, if attacking { site } else { site + outward * start })
    }
}
