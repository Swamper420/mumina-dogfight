//! One launch per round. Two-phase SEAD -> Core Strike with active SAM batteries.
use dogfight_rules::message::{RADAR_HITS, SAM_A, SAM_B, SAM_HITS, Stage, Strike, Winner};
use dogfight_rules::missile::Missile;
use glam::{Quat, Vec3, vec3};

use crate::{Dogfight, OVER_MS, bot::Brain, missiles::Shot};

/// Radar floor (AGL in metres): attackers flying below this hug the terrain under SAM radar!
pub const SAM_FLOOR_AGL: f32 = 110.;
/// Maximum engagement range of each defending SAM battery.
const SAM_RANGE: f32 = 3_800.;
/// Milliseconds between SAM launches per battery.
const SAM_COOLDOWN_MS: u32 = 5_200;

impl Dogfight {
    pub(super) fn ready_strike(&mut self, previous: Option<Strike>) {
        self.stage = Stage::Ready { launch_ms: None };
        self.sam_ready = [0; 2];
        self.strike = Some(Strike {
            wins: previous.filter(|s| !s.finished()).map_or([0; 2], |s| s.wins),
            attackers: previous.map_or(0, |s| 1 - s.attackers),
            remaining: RADAR_HITS,
            sams: [SAM_HITS; 2],
        });
        self.fill_up();
        for seat in &mut self.seats {
            if seat.brain.is_some() {
                seat.brain = Some(Brain::new(&mut self.dice));
            }
        }
        self.countdown(previous.is_some());
    }

    /// Active air-defense SAM batteries engage high-flying attackers within range & line of sight.
    /// Attackers who stay below `SAM_FLOOR_AGL` (110 m AGL) or behind terrain mask safely under radar!
    pub(super) fn step_sams(&mut self) {
        let Some(strike) = self.strike else { return };
        if self.stage != Stage::Strike {
            return;
        }
        let now = self.now;
        let sites = self.settings.map.layout().sam_sites();
        for (idx, &site) in sites.iter().enumerate() {
            if strike.sams[idx] == 0 || now < self.sam_ready[idx] {
                continue;
            }
            // Pick the closest high-flying attacker with clear line of sight.
            let target = self
                .seats
                .iter()
                .filter(|s| s.alive && s.team == strike.attackers)
                .filter_map(|s| {
                    let at = s.place(now);
                    let dist = at.distance(site);
                    let agl = at.y - self.land.surface(at);
                    (dist < SAM_RANGE && agl >= SAM_FLOOR_AGL && self.land.visible(site + Vec3::Y * 14., at))
                        .then_some((s.slot, at, dist))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2));
            let Some((slot, target_at, _)) = target else { continue };
            let launch_at = site + Vec3::Y * 12.;
            let dir = ((target_at - launch_at).normalize_or(Vec3::Y) + Vec3::Y * 0.45).normalize();
            let turn = dogfight_rules::flight::look(dir, Vec3::Y);
            let mut missile = Missile::leaving(launch_at, turn, dir * 160., Vec3::ZERO);
            missile.age = dogfight_rules::missile::DROP + 0.02;
            let from = if idx == 0 { SAM_A } else { SAM_B };
            self.shots.push(Shot {
                id: self.next_shot,
                from,
                to: Some(slot),
                lure: None,
                missile,
                portal_cooldown_until: 0,
            });
            self.next_shot = self.next_shot.wrapping_add(1);
            // Slight stagger so both SAMs don't fire on the exact same tick.
            self.sam_ready[idx] = now + SAM_COOLDOWN_MS + (idx as u32) * 900;
            let _ = Quat::IDENTITY;
        }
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
