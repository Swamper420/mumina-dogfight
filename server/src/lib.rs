//! The half of Dogfight that runs on the server. Players fly their own planes and say where they
//! are; hits, missiles, bots and points are up to this half.

mod aces;
mod bot;
mod debris;
mod missiles;
mod seat;
mod strike;
#[cfg(test)]
mod tests;

use dogfight_rules::grape::{self, GrapeCluster, GrapeEvent};
use dogfight_rules::land::Land;
use dogfight_rules::message::{
    Bonus, Mode, Now, Pilot, PortalPair, Pose, RADAR_SITE, SAM_A, SAM_B, Settings, Slot, Stage, Strike, ToClient,
    ToServer, Weapon, Winner, World, doing, pack, unpack,
};
use dogfight_rules::{EDGE, HEALTH, MOST_PLANES, Random, gun, missile};
use glam::{Vec3, vec3};
use mumina_arcade_sdk::{Player, PlayerId, ServerEvent, ServerGame, To, server, server_game};

use bot::Brain;
use debris::Wreck;
use missiles::Shot;
use seat::Seat;

const TICK_MS: u32 = 33;
const RESPAWN_MS: u32 = 3_500;
const OVER_MS: u32 = 14_000;
/// Who hurt somebody this recently gets the kill when they crash.
const BLAME_MS: u32 = 9_000;

pub struct Dogfight {
    land: Land,
    seats: Vec<Seat>,
    shots: Vec<Shot>,
    wrecks: Vec<Wreck>,
    portals: Vec<PortalPair>,
    grapes: Vec<GrapeCluster>,
    next_shot: u16,
    settings: Settings,
    host: Slot,
    stage: Stage,
    strike: Option<Strike>,
    sam_ready: [u32; 2],
    /// How many were played, for the weather.
    round: usize,
    now: u32,
    /// Of the clock when the last player left.
    skipped: u64,
    ticks: u32,
    dice: Random,
    /// Something in the list of pilots changed.
    news: bool,
    /// Whether the first kill of the round has already been scored.
    first_blood: bool,
}

impl ServerGame for Dogfight {
    fn start(_room: Option<String>) -> Self {
        Self {
            land: dogfight_rules::land::Map::default().coarse(),
            seats: Vec::new(),
            shots: Vec::new(),
            wrecks: Vec::new(),
            portals: Vec::new(),
            grapes: Vec::new(),
            next_shot: 0,
            settings: Settings::default(),
            host: 0,
            strike: None,
            sam_ready: [0; 2],
            stage: Stage::Fight { until_ms: 0 },
            round: 0,
            now: 0,
            skipped: 0,
            ticks: 0,
            dice: Random(0x2545_F491_4F6C_DD1D),
            news: false,
            first_blood: false,
        }
    }

    fn event(&mut self, event: ServerEvent) {
        match event {
            ServerEvent::Join(player) => self.join(player),
            ServerEvent::Leave(id) => self.leave(id),
            ServerEvent::Changed(player) => {
                if let Some(seat) = self.seats.iter_mut().find(|s| s.player == Some(player.id)) {
                    seat.name = player.name;
                    self.news = true;
                }
            }
            ServerEvent::Message { from, data } => {
                let slot = self.seats.iter().position(|s| s.player == Some(from));
                if let (Some(i), Some(message)) = (slot, unpack::<ToServer>(&data)) {
                    self.hear(i, message);
                }
            }
            ServerEvent::Tick { now_ms } => self.tick(now_ms),
            ServerEvent::Stop if !matches!(self.stage, Stage::Over { .. }) => self.seats.iter().for_each(aces::save),
            _ => {}
        }
    }
}

server_game!(Dogfight);

fn send(to: To, message: &ToClient) {
    server::send_bytes(to, pack(message), false);
}

impl Dogfight {
    fn seat(&self, slot: Slot) -> Option<usize> {
        self.seats.iter().position(|s| s.slot == slot)
    }

    fn free_slot(&self) -> Option<Slot> {
        (0..(2 * MOST_PLANES) as Slot).find(|slot| self.seat(*slot).is_none())
    }

    fn team_size(&self, team: u8, bots: bool) -> usize {
        let on = self.seats.iter().filter(|s| s.team == team);
        on.filter(|s| bots || s.brain.is_none()).count()
    }

    fn join(&mut self, player: Player) {
        let first = self.seats.iter().all(|s| s.brain.is_some());
        let team = u8::from(self.team_size(0, false) > self.team_size(1, false));
        let full = self.seats.iter().filter(|s| s.player.is_some()).count() >= MOST_PLANES;
        if full {
            server::kick(player.id, "There is no free plane");
            return;
        }
        if self.seats.len() >= MOST_PLANES && !self.strike_roster_locked() {
            let bot = self.seats.iter().rposition(|s| s.brain.is_some() && s.team == team);
            let bot = bot.or_else(|| self.seats.iter().rposition(|s| s.brain.is_some()));
            if let Some(i) = bot {
                self.seats.remove(i);
            }
        }
        let Some(slot) = self.free_slot() else {
            server::kick(player.id, "There is no free plane");
            return;
        };
        self.seats.push(Seat::player(slot, team, &player));
        if first {
            self.host = slot;
            self.restart();
            server::tick_every(Some(TICK_MS));
        } else {
            self.fill_up();
        }
        let welcome = ToClient::Welcome { you: slot, now_ms: self.now };
        send(To::One(player.id), &welcome);
        send(To::One(player.id), &ToClient::Aces(aces::best()));
        self.tell_roster();
    }

    fn leave(&mut self, id: PlayerId) {
        let Some(i) = self.seats.iter().position(|s| s.player == Some(id)) else {
            return;
        };
        if !matches!(self.stage, Stage::Over { .. }) {
            aces::save(&self.seats[i]);
        }
        let seat = self.seats.remove(i);
        self.shots.retain(|s| s.from != seat.slot);
        for shot in &mut self.shots {
            shot.to = shot.to.filter(|to| *to != seat.slot);
        }
        let next = self.seats.iter().find(|s| s.player.is_some());
        let Some(next) = next.map(|s| s.slot) else {
            // Nobody watches.
            self.seats.clear();
            self.shots.clear();
            server::tick_every(None);
            return;
        };
        if self.host == seat.slot {
            self.host = next;
        }
        self.fill_up();
        self.news = true;
    }

    /// As many bots as the settings want, on the smaller team.
    fn fill_up(&mut self) {
        // A late join must never replace a live pilot or change a bot's side.
        if self.strike_roster_locked() {
            self.news = true;
            return;
        }
        let wanted = usize::from(self.settings.planes);
        while self.seats.len() > wanted {
            let more = u8::from(self.team_size(1, true) > self.team_size(0, true));
            let bot = |team| self.seats.iter().rposition(|s| s.brain.is_some() && s.team == team);
            let Some(i) = bot(more).or_else(|| bot(1 - more)) else {
                break;
            };
            self.seats.remove(i);
        }
        while self.seats.len() < wanted {
            let team = u8::from(self.team_size(0, true) > self.team_size(1, true));
            let Some(slot) = self.free_slot() else { break };
            let mut seat = Seat::bot(slot, team, &mut self.dice);
            seat.respawn_at = self.now + 300;
            self.seats.push(seat);
        }
        // Somebody left or joined: bots change sides until it is fair.
        while self.team_size(0, true).abs_diff(self.team_size(1, true)) > 1 {
            let more = u8::from(self.team_size(1, true) > self.team_size(0, true));
            let bot = self.seats.iter_mut().rfind(|s| s.brain.is_some() && s.team == more);
            let Some(bot) = bot else { break };
            bot.team = 1 - more;
            bot.alive = false;
            bot.respawn_at = self.now + 300;
        }
        self.news = true;
    }

    fn strike_roster_locked(&self) -> bool {
        self.strike.is_some() && !matches!(self.stage, Stage::Ready { .. })
    }

    fn restart(&mut self) {
        self.reset_seats(true);
        self.strike = None;
        if self.settings.mode == Mode::Strike {
            self.ready_strike(None);
        } else {
            self.stage = Stage::Fight { until_ms: self.now + u32::from(self.settings.minutes) * 60_000 };
            self.fill_up();
        }
    }

    fn reset_seats(&mut self, fresh_match: bool) {
        self.shots.clear();
        self.wrecks.clear();
        self.portals.clear();
        self.grapes.clear();
        self.first_blood = false;
        for seat in &mut self.seats {
            seat.new_round(self.now);
            if fresh_match {
                seat.stats = Default::default();
            }
        }
        self.news = true;
    }

    fn tell_roster(&mut self) {
        self.news = false;
        let pilots = self.seats.iter().map(|s| Pilot {
            slot: s.slot,
            name: s.name.clone(),
            bot: s.brain.is_some(),
            ready: s.ready,
            team: s.team,
            plane: s.plane,
            kills: s.kills,
            deaths: s.deaths,
            assists: s.assists,
            score: s.score,
            stats: s.stats,
        });
        let roster = ToClient::Roster {
            pilots: pilots.collect(),
            settings: self.settings,
            host: self.host,
            stage: self.stage,
            strike: self.strike,
            sky: self.settings.sky(self.round),
        };
        send(To::Everyone, &roster);
    }

    fn fighting(&self) -> bool {
        self.stage.fighting()
    }

    fn enemies(&self, a: &Seat, b: &Seat) -> bool {
        a.slot != b.slot && (self.settings.mode == Mode::Alone || a.team != b.team)
    }

    fn hear(&mut self, i: usize, message: ToServer) {
        let now = self.now;
        if !self.fighting()
            && matches!(
                message,
                ToServer::Missile { .. }
                    | ToServer::Flare
                    | ToServer::PortalGround { .. }
                    | ToServer::PortalJump
                    | ToServer::GrapeBomb
            )
        {
            return;
        }
        if self.strike.is_some()
            && !self.fighting()
            && !matches!(message, ToServer::Set(_) | ToServer::Fly { .. } | ToServer::StandDown)
        {
            return;
        }
        match message {
            ToServer::StandDown => {
                self.seats[i].ready = false;
                if self.seats[i].alive && self.fighting() {
                    self.crash(i);
                }
                self.news = true;
            }
            ToServer::Fly { plane } => {
                let seat = &mut self.seats[i];
                seat.next_plane = plane.min(dogfight_rules::planes::PLANES.len() as u8 - 1);
                if self.strike.is_some() {
                    seat.ready = true;
                    self.news = true;
                } else if !seat.alive && now >= seat.respawn_at && self.fighting() {
                    self.take_off(i);
                }
            }
            ToServer::Here { pose, doing, throttle } => {
                let seat = &mut self.seats[i];
                let speed = pose.velocity.length();
                if !seat.alive || !pose.at.is_finite() || speed.is_nan() || speed >= 800. {
                    return;
                }
                // Slow connections bring several at once, so there is some room.
                let since = (now.saturating_sub(seat.heard_at) as f32 / 1000.).min(3.) + 0.5;
                if pose.at.distance(seat.flight.at) > since * 900. {
                    return;
                }
                let dt = (now.saturating_sub(seat.heard_at) as f32 / 1000.).clamp(0.016, 0.25);
                let accel = (pose.velocity - seat.flight.velocity) / dt + Vec3::Y * dogfight_rules::flight::GRAVITY;
                let g = (accel.length() / dogfight_rules::flight::GRAVITY).clamp(0., 16.);
                seat.load += (g - seat.load) * 0.45;
                seat.heard_at = now;
                seat.flight.at = pose.at;
                seat.flight.turn = pose.turn();
                seat.flight.velocity = pose.velocity;
                let client_flags = doing & !(doing::REPAIR | doing::LOCKED);
                seat.doing = (seat.doing & doing::REPAIR) | client_flags;
                if client_flags & (doing::MANEUVER | doing::HIGH_G) != 0 {
                    seat.maneuver_until = now + 2_500;
                }
                seat.throttle = throttle;
            }
            ToServer::Lock { at } => {
                let seat = &mut self.seats[i];
                seat.locking = if seat.alive { at } else { None };
            }
            ToServer::OverG => {
                if self.seats[i].alive && self.fighting() && now >= self.seats[i].over_g_at + 1_200 {
                    self.over_g_stress(i);
                }
            }
            ToServer::Hit { who, rounds } => {
                let Some(j) = self.seat(who) else { return };
                let (from, to) = (&self.seats[i], &self.seats[j]);
                let apart = to.place(now) - from.place(now);
                // Generous, because the shooter saw both a little earlier.
                let near = apart.length() < gun::RANGE + 400.;
                let aimed = from.flight.forward().angle_between(apart) < 0.45 || apart.length() < 150.;
                if !(from.alive && to.alive && near && aimed && self.enemies(from, to)) {
                    return;
                }
                let since = now.saturating_sub(from.hits_at).min(1000) as f32 / 1000.;
                let shooter = &mut self.seats[i];
                shooter.rounds = (shooter.rounds + since * gun::RATE * 1.2).min(gun::RATE);
                shooter.hits_at = now;
                let rounds = f32::from(rounds).min(shooter.rounds).floor();
                shooter.rounds -= rounds;
                if rounds > 0. {
                    let shooter_at = self.seats[i].place(now);
                    self.hurt(j, i, rounds * gun::DAMAGE, Weapon::Gun, Some(shooter_at));
                }
            }
            ToServer::Missile { at } => self.launch(i, at),
            ToServer::Flare => self.flare(i),
            ToServer::PortalGround { at, dir } => self.open_ground_portal(i, at, dir),
            ToServer::PortalJump => self.portal_jump(i),
            ToServer::GrapeBomb => self.drop_grape_bomb(i),
            ToServer::Crash => {
                if self.seats[i].alive {
                    self.crash(i);
                }
            }
            ToServer::Set(settings) => {
                if self.seats[i].slot == self.host && settings.valid() && settings != self.settings {
                    let again = settings.mode != self.settings.mode
                        || (settings.mode != Mode::Strike && settings.minutes != self.settings.minutes);
                    let changed_map = settings.map != self.settings.map;
                    if changed_map {
                        self.land = settings.map.coarse();
                    }
                    if settings.mode != self.settings.mode {
                        for seat in &mut self.seats {
                            seat.ready = seat.brain.is_some() || seat.alive;
                        }
                    }
                    self.settings = settings;
                    if again || changed_map {
                        self.restart();
                    } else {
                        self.fill_up();
                    }
                    if changed_map {
                        // A host can press Fly immediately after selecting the map.
                        for seat in &mut self.seats {
                            if seat.player.is_some() {
                                seat.respawn_at = self.now;
                            }
                        }
                        self.tell_roster();
                    }
                }
            }
        }
    }

    fn take_off(&mut self, i: usize) {
        let mode = self.settings.mode;
        let layout = self.settings.map.layout();
        let shift = vec3(self.dice.both(), self.dice.both() * 0.25, self.dice.both()) * 1300.;
        let (at, to) = if let Some(strike) = self.strike {
            self.strike_spawn(self.seats[i].team == strike.attackers, shift)
        } else if mode == Mode::Teams {
            let team = usize::from(self.seats[i].team);
            let start = layout.bases[team] * 0.72 + vec3(0., layout.altitude, 0.) + shift;
            (start, layout.bases[1 - team] * 0.3)
        } else {
            let turn = self.dice.roll() * std::f32::consts::TAU;
            (vec3(turn.cos() * 4800., layout.altitude + 400., turn.sin() * 4800.) + shift, Vec3::ZERO)
        };
        let at = at.with_y(at.y.max(self.land.surface(at) + 500.));
        let seat = &mut self.seats[i];
        seat.take_off(at, (to - at).with_y(0.), self.now);
        let flight = &seat.flight;
        let pose = Pose::new(flight.at, flight.turn, flight.velocity);
        let up = ToClient::Up { slot: seat.slot, pose };
        send(To::Everyone, &up);
        self.news = true;
    }

    fn flare(&mut self, i: usize) {
        let now = self.now;
        let seat = &mut self.seats[i];
        if !seat.alive || seat.flares < 1. || now < seat.flared_at + 400 {
            return;
        }
        seat.flares -= 1.;
        seat.stats.flares += 1;
        seat.flared_at = now;
        let (slot, at, boosting, load) = (seat.slot, seat.place(now), seat.doing & doing::BOOST != 0, seat.load);
        let agl = (at.y - self.land.surface(at)).max(0.);
        send(To::Everyone, &ToClient::Flares { slot });
        let mut evaded = false;
        for shot in &mut self.shots {
            let far = shot.missile.at.distance(at);
            let chance = missile::flare_chance_env(far, boosting, load, agl);
            if shot.to == Some(slot) && chance > 0. && self.dice.roll() < chance {
                shot.to = None;
                shot.lure = Some(at + self.dice.ball() * 30. - Vec3::Y * 40.);
                if far < 1500. {
                    evaded = true;
                }
            }
        }
        if evaded {
            self.award_evaded(i);
        }
    }

    pub(crate) fn award_evaded(&mut self, i: usize) {
        if !self.fighting() {
            return;
        }
        let seat = &mut self.seats[i];
        seat.score += 30;
        if let Some(id) = seat.player {
            send(To::One(id), &ToClient::Bonus { kind: Bonus::Evaded, points: 30 });
        }
        self.news = true;
    }

    /// Apply non-lethal structural airframe fatigue from prolonged over-G maneuvers.
    pub(crate) fn over_g_stress(&mut self, i: usize) {
        let now = self.now;
        let seed = self.dice.roll().to_bits() ^ now ^ u32::from(self.seats[i].slot);
        let seat = &mut self.seats[i];
        seat.over_g_at = now;
        // Over-G fatigue damages wing/hydraulic integrity (down to 12% min — never spontaneously explodes a healthy plane).
        if seat.health > 14. {
            seat.health = (seat.health - 9.).max(12.);
        }
        let side = if seed & 1 == 0 { 1. } else { -1. };
        let newly_broken = seat.damage.inflict(vec3(side, 0.2, 0.1), seat.health, seat.health < 45., seed);
        seat.flight.damage = seat.damage;
        let health = seat.health.max(0.).ceil() as u8;
        let damage = seat.damage.bits;
        if let Some(id) = seat.player {
            send(
                To::One(id),
                &ToClient::Hurt { by: None, health, damage, newly_broken, weapon: Weapon::Debris, from: None },
            );
        }
    }

    pub(crate) fn hurt(&mut self, to: usize, by: usize, amount: f32, weapon: Weapon, from: Option<Vec3>) {
        if !self.seats[to].alive || !self.fighting() {
            return;
        }
        let now = self.now;
        let attacker = self.seats[by].slot;
        let hit_from = from.unwrap_or_else(|| self.seats[by].place(now));
        let seed = (self.dice.roll().to_bits()) ^ now ^ u32::from(self.seats[to].slot);
        let victim = &mut self.seats[to];
        let victim_at = victim.place(now);
        let to_hit = (hit_from - victim_at).normalize_or(Vec3::Z);
        let local_dir = (victim.flight.turn.inverse() * to_hit).normalize_or(Vec3::Z);
        let dealt = amount * dogfight_rules::planes::plane(victim.plane).armor;
        victim.health -= dealt;
        let newly_broken = victim.damage.inflict(local_dir, victim.health, weapon == Weapon::Missile, seed);
        victim.flight.damage = victim.damage;
        if victim.brain.is_some() {
            let kick = if weapon == Weapon::Missile { 16. } else { (dealt * 0.25).min(6.) };
            let vel_kick = -to_hit * kick;
            let rate_kick = vec3(local_dir.y * 0.4, -local_dir.x * 0.5, local_dir.x * 1.1) * (kick * 0.08);
            victim.flight.impulse(vel_kick, rate_kick);
        }
        victim.hurt_by.retain(|(slot, _)| *slot != attacker);
        victim.hurt_by.push((attacker, now));
        if let Some(brain) = &mut victim.brain {
            brain.hurt(attacker);
        }
        let health = victim.health.max(0.).ceil() as u8;
        let damage = victim.damage.bits;
        let (who, player) = (victim.slot, victim.player);
        if let Some(id) = player {
            send(
                To::One(id),
                &ToClient::Hurt { by: Some(attacker), health, damage, newly_broken, weapon, from: Some(hit_from) },
            );
        }
        if let Some(id) = self.seats[by].player {
            send(To::One(id), &ToClient::Hurting { who, health, weapon });
        }
        if self.seats[to].health <= 0. {
            self.down(to, Some(by), weapon);
        }
    }

    fn crash(&mut self, i: usize) {
        self.down(i, self.blamed(i), Weapon::Ground);
    }

    /// Who hurt it a moment ago.
    fn blamed(&self, i: usize) -> Option<usize> {
        let recent = self.seats[i].hurt_by.last().filter(|(_, at)| self.now < at + BLAME_MS);
        recent.and_then(|(slot, _)| self.seat(*slot))
    }

    fn down(&mut self, i: usize, by: Option<usize>, weapon: Weapon) {
        let now = self.now;
        let fighting = self.fighting();
        let killer = by.map(|by| self.seats[by].slot);
        let victim_streak = self.seats[i].streak;
        let victim_slot = self.seats[i].slot;
        let victim_team = self.seats[i].team;
        let savior = self.settings.mode != Mode::Alone
            && by.is_some_and(|by_idx| {
                let killer_team = self.seats[by_idx].team;
                self.seats.iter().any(|ally| {
                    ally.alive
                        && ally.slot != self.seats[by_idx].slot
                        && ally.team == killer_team
                        && ally.team != victim_team
                        && ally.hurt_by.iter().any(|(s, at)| *s == victim_slot && now < at + 5_000)
                })
            });
        let seat = &mut self.seats[i];
        seat.alive = false;
        seat.locking = None;
        seat.streak = 0;
        if let Some(by_slot) = killer.filter(|k| *k != victim_slot) {
            seat.nemesis = Some(by_slot);
        }
        seat.respawn_at = now + RESPAWN_MS;
        let helped = std::mem::take(&mut seat.hurt_by);
        let down =
            ToClient::Down { slot: seat.slot, by: killer, weapon, at: seat.place(now), velocity: seat.flight.velocity };
        send(To::Everyone, &down);
        let slot = seat.slot;
        if weapon != Weapon::Ground {
            self.wrecks.push(Wreck::new(slot, killer, seat.place(now), seat.flight.velocity));
        }
        if fighting {
            seat.deaths += 1;
            seat.stats.crashes += u32::from(weapon == Weapon::Ground);
            seat.stats.claims += dogfight_rules::message::WRITE_OFF[usize::from(seat.plane)];
            let first = !self.first_blood && killer.is_some_and(|k| k != slot);
            if first {
                self.first_blood = true;
            }
            for other in &mut self.seats {
                if Some(other.slot) == killer && other.slot != slot {
                    other.kills += 1;
                    other.streak += 1;
                    other.score += 100;
                    let mut bonus: Option<(Bonus, u16)> = None;
                    let mut add = |kind: Bonus, points: u16| {
                        other.score += u32::from(points);
                        if bonus.is_none() {
                            bonus = Some((kind, points));
                        }
                    };
                    if first {
                        add(Bonus::FirstBlood, 50);
                    }
                    if victim_streak >= 4 {
                        add(Bonus::Bounty, 50);
                    }
                    if now <= other.maneuver_until {
                        add(Bonus::ManeuverKill, 50);
                    }
                    if savior {
                        add(Bonus::Savior, 35);
                    }
                    if other.nemesis == Some(slot) {
                        other.nemesis = None;
                        add(Bonus::Revenge, 25);
                    }
                    if weapon == Weapon::Gun {
                        add(Bonus::GunKill, 25);
                    }
                    if let (Some(id), Some((kind, points))) = (other.player, bonus) {
                        send(To::One(id), &ToClient::Bonus { kind, points });
                    }
                } else if helped.iter().any(|(s, at)| *s == other.slot && now < at + BLAME_MS * 2) {
                    other.assists += 1;
                    other.score += 40;
                }
            }
        }
        for shot in &mut self.shots {
            shot.to = shot.to.filter(|to| *to != slot);
        }
        self.news = true;
    }

    fn winner(&self) -> Winner {
        if self.settings.mode == Mode::Teams {
            let score = |team| -> u32 {
                let on = self.seats.iter().filter(|s| s.team == team);
                on.map(|s| u32::from(s.kills)).sum()
            };
            match score(0).cmp(&score(1)) {
                std::cmp::Ordering::Greater => Winner::Team(0),
                std::cmp::Ordering::Less => Winner::Team(1),
                std::cmp::Ordering::Equal => Winner::Nobody,
            }
        } else {
            let best = self.seats.iter().max_by_key(|s| (s.kills, s.score));
            best.filter(|s| s.kills > 0).map_or(Winner::Nobody, |s| Winner::Pilot(s.slot))
        }
    }

    fn tick(&mut self, clock: u64) {
        let now = (clock.saturating_sub(self.skipped)) as u32;
        let ms = now.saturating_sub(self.now);
        if ms > 1000 {
            // Nobody was here, or the server slept: go on where it stopped.
            self.skipped += u64::from(ms - TICK_MS);
        }
        let ms = ms.min(if ms > 1000 { TICK_MS } else { 1000 });
        self.now += ms;
        self.ticks += 1;
        let seconds = (ms as f32 / 1000.).min(0.1);
        self.change_stage();
        if self.strike.is_none() || self.fighting() {
            self.fly_bots(seconds);
            self.step_sams();
            self.step_portals();
            self.step_grapes(seconds);
            self.move_shots(seconds);
            self.move_wrecks(seconds);
            self.service(seconds);
            if let Some(strike) = self.strike {
                self.strike_stage(strike);
            }
        }
        if self.news || self.ticks.is_multiple_of(60) {
            self.tell_roster();
        }
        self.tell_world();
    }

    fn finish(&mut self, winner: Winner, duration: u32) {
        self.stage = Stage::Over { until_ms: self.now + duration, winner };
        for seat in &mut self.seats {
            seat.stats.kills += u32::from(seat.kills);
            seat.stats.deaths += u32::from(seat.deaths);
            seat.stats.assists += u32::from(seat.assists);
            let eligible = self.strike.is_none_or(|s| s.finished() && (seat.alive || seat.deaths > 0));
            seat.won = eligible
                && match winner {
                    Winner::Team(team) => seat.team == team,
                    Winner::Pilot(slot) => seat.slot == slot,
                    Winner::Nobody => false,
                };
            aces::save(seat);
        }
        self.news = true;
        send(To::Everyone, &ToClient::Aces(aces::best()));
    }

    fn change_stage(&mut self) {
        if let Some(strike) = self.strike {
            self.strike_stage(strike);
            return;
        }
        match self.stage {
            Stage::Fight { until_ms } if self.now >= until_ms => self.finish(self.winner(), OVER_MS),
            Stage::Over { until_ms, .. } if self.now >= until_ms => {
                self.round += 1;
                self.restart();
            }
            _ => {}
        }
    }

    /// Repair and rearm.
    fn service(&mut self, seconds: f32) {
        let teams = self.settings.mode != Mode::Alone;
        for i in 0..self.seats.len() {
            let seat = &mut self.seats[i];
            if !seat.alive {
                continue;
            }
            let speed = (seat.flight.speed() * 3.6).round() as u16;
            seat.stats.fastest_kmh = seat.stats.fastest_kmh.max(speed);
            let plane = dogfight_rules::planes::plane(seat.plane);
            let at_base = self.settings.map.layout().repairs(seat.flight.at, teams.then_some(seat.team));
            let faster = if at_base { 4. } else { 1. };
            let more = |have: f32, most: u8, each: f32| (have + seconds * faster / each).min(f32::from(most));
            seat.missiles = more(seat.missiles, plane.missiles, missile::RELOAD);
            seat.flares = more(seat.flares, plane.flares, missile::FLARE_RELOAD);
            seat.doing &= !doing::REPAIR;
            if at_base && seat.health < HEALTH {
                seat.health = (seat.health + 14. * seconds).min(HEALTH);
                seat.damage.repair(seat.health);
                seat.flight.damage = seat.damage;
                seat.doing |= doing::REPAIR;
            }
            // Players say it themselves, but not all of them might.
            let at = seat.flight.at;
            let deep = at.y < self.land.surface(at) - if seat.brain.is_some() { 0. } else { 90. };
            if deep {
                self.crash(i);
            }
        }
    }

    fn fly_bots(&mut self, seconds: f32) {
        for i in 0..self.seats.len() {
            if self.seats[i].brain.is_none() {
                continue;
            }
            if !self.seats[i].alive {
                if self.strike.is_none() && self.now >= self.seats[i].respawn_at && self.fighting() {
                    self.take_off(i);
                }
                continue;
            }
            let Some(mut brain) = self.seats[i].brain.take() else {
                continue;
            };
            let acts = brain.think(self, i, seconds);
            self.seats[i].brain = Some(brain);
            if acts.flare {
                self.flare(i);
            }
            if let Some(slot) = acts.missile {
                self.launch(i, Some(slot));
            }
            if let Some((slot, rounds)) = acts.hit
                && let Some(j) = self.seat(slot)
            {
                let shooter_at = self.seats[i].place(self.now);
                self.hurt(j, i, rounds * gun::DAMAGE, Weapon::Gun, Some(shooter_at));
            }
        }
    }

    fn tell_world(&self) {
        let now = self.now;
        let planes = self.seats.iter().filter(|s| s.alive).map(|s| {
            let locked = self.seats.iter().any(|o| o.alive && self.enemies(o, s) && o.locking == Some(s.slot));
            let flags = (s.doing & !doing::LOCKED) | (u8::from(locked) * doing::LOCKED);
            Now {
                slot: s.slot,
                pose: Pose::new(s.place(now), s.flight.turn, s.flight.velocity),
                doing: flags,
                throttle: s.throttle,
                health: s.health.max(0.).ceil() as u8,
                damage: s.damage.bits,
                missiles: s.missiles as u8,
            }
        });
        let world = World {
            now_ms: now,
            planes: planes.collect(),
            missiles: self.shots.iter().map(Shot::now).collect(),
            portals: self.portals.clone(),
        };
        server::send_bytes(To::Everyone, pack(&ToClient::World(world)), true);
    }

    /// 1st press of `1`: open the ground exit portal where the portal shot struck.
    fn open_ground_portal(&mut self, i: usize, at: Vec3, dir: Vec3) {
        let seat = &self.seats[i];
        if !seat.alive || seat.portal_used || !at.is_finite() || !dir.is_finite() {
            return;
        }
        if at.x.abs().max(at.z.abs()) > EDGE - 200. {
            return;
        }
        if self.portals.iter().any(|p| p.owner == seat.slot) {
            return;
        }
        let ground_at = at.with_y(self.land.surface(at) + 12.);
        let horiz = dir.with_y(0.).normalize_or(Vec3::NEG_Z);
        let ground_dir = (horiz * 0.72 + Vec3::Y * 0.69).normalize();
        self.portals.push(PortalPair { owner: seat.slot, ground_at, ground_dir, air_at: None, air_dir: Vec3::NEG_Z });
    }

    /// 2nd press of `1`: warp out of our ground portal and leave an active air portal behind.
    fn portal_jump(&mut self, i: usize) {
        let now = self.now;
        let slot = self.seats[i].slot;
        if !self.seats[i].alive || self.seats[i].portal_used {
            return;
        }
        let Some(p_idx) = self.portals.iter().position(|p| p.owner == slot && p.air_at.is_none()) else {
            return;
        };
        let from = self.seats[i].place(now);
        let air_dir = self.seats[i].flight.forward().normalize_or(Vec3::NEG_Z);
        let ground_at = self.portals[p_idx].ground_at;
        let ground_dir = self.portals[p_idx].ground_dir;
        self.portals[p_idx].air_at = Some(from);
        self.portals[p_idx].air_dir = air_dir;
        self.seats[i].portal_used = true;
        self.warp_seat(i, from, ground_at + ground_dir * 38., ground_dir);
    }

    /// Live traversal for any plane flying into either end of an active portal pair.
    fn step_portals(&mut self) {
        if self.portals.is_empty() {
            return;
        }
        const PORTAL_RADIUS: f32 = 34.;
        let now = self.now;
        let mut warps: Vec<(usize, Vec3, Vec3, Vec3)> = Vec::new();
        for (i, seat) in self.seats.iter().enumerate() {
            if !seat.alive || now < seat.portal_cooldown_until {
                continue;
            }
            let at = seat.place(now);
            for pair in &self.portals {
                let Some(air_at) = pair.air_at else { continue };
                if at.distance(air_at) < PORTAL_RADIUS {
                    warps.push((i, air_at, pair.ground_at + pair.ground_dir * 42., pair.ground_dir));
                    break;
                } else if at.distance(pair.ground_at) < PORTAL_RADIUS {
                    warps.push((i, pair.ground_at, air_at + pair.air_dir * 42., pair.air_dir));
                    break;
                }
            }
        }
        for (i, from, to, exit_dir) in warps {
            self.warp_seat(i, from, to, exit_dir);
        }
    }

    fn warp_seat(&mut self, i: usize, from: Vec3, to: Vec3, exit_dir: Vec3) {
        let now = self.now;
        let dir = exit_dir.normalize_or(Vec3::Y);
        let safe_to = to.with_y(to.y.max(self.land.surface(to) + 22.));
        let seat = &mut self.seats[i];
        let min_speed = dogfight_rules::planes::plane(seat.plane).cruise * 0.85;
        let speed = seat.flight.velocity.length().max(min_speed);
        let turn = dogfight_rules::flight::look(dir, Vec3::Y);
        seat.flight.at = safe_to;
        seat.flight.turn = turn;
        seat.flight.velocity = dir * speed;
        seat.heard_at = now;
        seat.portal_cooldown_until = now + 1_800;
        let pose = Pose::new(seat.flight.at, seat.flight.turn, seat.flight.velocity);
        send(To::Everyone, &ToClient::Warp { slot: seat.slot, pose, from, to: safe_to });
    }

    fn outside(at: Vec3) -> bool {
        at.x.abs().max(at.z.abs()) > EDGE - 1500.
    }

    /// Key `2`: drop a Miku grape cluster bomb from under the plane.
    fn drop_grape_bomb(&mut self, i: usize) {
        let now = self.now;
        if !self.seats[i].alive || now < self.seats[i].grape_ready_at {
            return;
        }
        let owner = self.seats[i].slot;
        let at = self.seats[i].place(now) - self.seats[i].flight.up() * 3.5;
        let velocity = self.seats[i].flight.velocity - self.seats[i].flight.up() * 14.;
        let seed = self.dice.roll().to_bits() ^ now ^ (u32::from(owner) << 16);
        self.seats[i].grape_ready_at = now + grape::COOLDOWN_MS;
        self.grapes.push(GrapeCluster::drop(owner, at, velocity, seed));
        send(To::Everyone, &ToClient::GrapeBomb { owner, at, velocity, seed });
    }

    fn step_grapes(&mut self, seconds: f32) {
        if self.grapes.is_empty() {
            return;
        }
        let mut impacts: Vec<(Slot, Vec3)> = Vec::new();
        let mut events = Vec::new();
        for cluster in &mut self.grapes {
            events.clear();
            cluster.step(&self.land, seconds, &mut events);
            for ev in &events {
                if let GrapeEvent::Impact(at) = *ev {
                    impacts.push((cluster.owner, at));
                }
            }
        }
        self.grapes.retain(|c| !c.done());

        let now = self.now;
        let layout = self.settings.map.layout();
        for (owner, at) in impacts {
            let Some(owner_idx) = self.seat(owner) else { continue };
            // Splash damage against enemy planes caught near the carpet impact.
            for j in 0..self.seats.len() {
                if !self.seats[j].alive || !self.enemies(&self.seats[owner_idx], &self.seats[j]) {
                    continue;
                }
                if self.seats[j].place(now).distance(at) < grape::BLAST_RADIUS {
                    self.hurt(j, owner_idx, grape::BLAST_DAMAGE, Weapon::Missile, Some(at));
                }
            }
            // In Strike mode, attackers can also grape-bomb the enemy SAMs and radar site.
            if let Some(strike) = &mut self.strike
                && self.seats[owner_idx].team == strike.attackers
            {
                let sams = layout.sam_sites();
                let sites = [(RADAR_SITE, layout.radar()), (SAM_A, sams[0]), (SAM_B, sams[1])];
                for (site_slot, site_at) in sites {
                    if site_at.distance(at) >= 48. {
                        continue;
                    }
                    let left = match site_slot {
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
                    if let Some(left) = left {
                        self.seats[owner_idx].stats.radar_hits += 1;
                        self.seats[owner_idx].score += 75;
                        if let Some(id) = self.seats[owner_idx].player {
                            send(
                                To::One(id),
                                &ToClient::Hurting { who: site_slot, health: left, weapon: Weapon::Missile },
                            );
                            send(To::One(id), &ToClient::Bonus { kind: Bonus::RadarHit, points: 75 });
                        }
                        self.news = true;
                    }
                }
            }
        }
    }
}

/// So that `Brain` can be named by the seat.
type Thinks = Option<Brain>;
