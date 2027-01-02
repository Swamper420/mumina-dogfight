//! One plane and who flies it.

use dogfight_rules::damage::Damage;
use dogfight_rules::flight::Flight;
use dogfight_rules::message::{MatchStats, Slot};
use dogfight_rules::planes::{PLANES, plane};
use dogfight_rules::{HEALTH, Random, gun};
use glam::Vec3;
use mumina_arcade_sdk::{Account, Player, PlayerId};

use crate::Thinks;
use crate::bot::Brain;

const NAMES: [&str; 24] = [
    "Viper", "Raven", "Blaze", "Ghost", "Falcon", "Hammer", "Nomad", "Saber", "Talon", "Joker", "Frost", "Rogue",
    "Onyx", "Dusty", "Wolf", "Cobra", "Lynx", "Tango", "Rusty", "Comet", "Bishop", "Echo", "Sparky", "Havoc",
];

pub struct Seat {
    pub slot: Slot,
    pub player: Option<PlayerId>,
    pub account: Account,
    pub name: String,
    pub brain: Thinks,
    pub team: u8,
    pub plane: u8,
    pub next_plane: u8,
    pub alive: bool,
    pub ready: bool,
    pub respawn_at: u32,
    pub flight: Flight,
    /// When the flight was right.
    pub heard_at: u32,
    pub doing: u8,
    pub throttle: u8,
    pub health: f32,
    pub damage: Damage,
    pub missiles: f32,
    pub flares: f32,
    pub launched_at: u32,
    pub flared_at: u32,
    pub over_g_at: u32,
    /// How many hits it may still report, and when it did.
    pub rounds: f32,
    pub hits_at: u32,
    /// Who hurt it and when, the last one last.
    pub hurt_by: Vec<(Slot, u32)>,
    /// Who this pilot is currently locking a missile onto.
    pub locking: Option<Slot>,
    /// Estimated normal load factor (G) for flare heat/evasion physics.
    pub load: f32,
    /// Kills in the current life.
    pub streak: u16,
    /// Who last downed this pilot in the current round.
    pub nemesis: Option<Slot>,
    /// Timestamp until which a kill counts as a maneuver kill.
    pub maneuver_until: u32,
    /// Whether this pilot has already used their 1-per-round portal pair.
    pub portal_used: bool,
    /// Timestamp until which this plane cannot re-trigger a portal (prevents ping-pong).
    pub portal_cooldown_until: u32,
    /// Timestamp when the Miku grape bomb (`2`) is next ready to drop.
    pub grape_ready_at: u32,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub score: u32,
    pub stats: MatchStats,
    /// Won the round that just ended.
    pub won: bool,
}

impl Seat {
    fn new(slot: Slot, team: u8, name: String) -> Self {
        Self {
            slot,
            player: None,
            account: [0; 32],
            name,
            brain: None,
            team,
            plane: 0,
            next_plane: 0,
            alive: false,
            ready: false,
            respawn_at: 0,
            flight: Flight::new(Vec3::Y * 2000., Vec3::X, 200.),
            heard_at: 0,
            doing: 0,
            throttle: 0,
            health: 0.,
            damage: Damage::PRISTINE,
            missiles: 0.,
            flares: 0.,
            launched_at: 0,
            flared_at: 0,
            over_g_at: 0,
            rounds: 0.,
            hits_at: 0,
            hurt_by: Vec::new(),
            locking: None,
            load: 1.,
            streak: 0,
            nemesis: None,
            maneuver_until: 0,
            portal_used: false,
            portal_cooldown_until: 0,
            grape_ready_at: 0,
            kills: 0,
            deaths: 0,
            assists: 0,
            score: 0,
            stats: MatchStats::default(),
            won: false,
        }
    }

    pub fn player(slot: Slot, team: u8, player: &Player) -> Self {
        Self { player: Some(player.id), account: player.account, ..Self::new(slot, team, player.name.clone()) }
    }

    pub fn bot(slot: Slot, team: u8, dice: &mut Random) -> Self {
        let name = NAMES[(usize::from(slot) + (dice.roll() * 1.99) as usize * 12) % NAMES.len()];
        let plane = (dice.roll() * PLANES.len() as f32) as u8;
        Self {
            ready: true,
            brain: Some(Brain::new(dice)),
            next_plane: plane,
            plane,
            ..Self::new(slot, team, name.into())
        }
    }

    /// Where it is by now.
    pub fn place(&self, now: u32) -> Vec3 {
        let since = now.saturating_sub(self.heard_at).min(400) as f32 / 1000.;
        self.flight.at + self.flight.velocity * since
    }

    pub fn take_off(&mut self, at: Vec3, towards: Vec3, now: u32) {
        self.plane = self.next_plane;
        let plane = plane(self.plane);
        self.flight = Flight::new(at, towards, plane.cruise);
        self.alive = true;
        self.heard_at = now;
        self.health = HEALTH;
        self.damage = Damage::PRISTINE;
        self.flight.damage = Damage::PRISTINE;
        self.missiles = f32::from(plane.missiles);
        self.flares = f32::from(plane.flares);
        self.rounds = gun::RATE;
        self.doing = 0;
        self.hurt_by.clear();
        self.locking = None;
        self.load = 1.;
        self.streak = 0;
        self.maneuver_until = 0;
        self.portal_cooldown_until = 0;
        self.grape_ready_at = 0;
        self.damage = Damage::PRISTINE;
    }

    pub fn new_round(&mut self, now: u32) {
        self.alive = false;
        self.respawn_at = now + 200;
        self.kills = 0;
        self.deaths = 0;
        self.assists = 0;
        self.score = 0;
        self.won = false;
        self.hurt_by.clear();
        self.locking = None;
        self.load = 1.;
        self.streak = 0;
        self.nemesis = None;
        self.maneuver_until = 0;
        self.portal_used = false;
        self.portal_cooldown_until = 0;
        self.grape_ready_at = 0;
        self.damage = Damage::PRISTINE;
    }
}
