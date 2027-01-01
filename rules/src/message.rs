//! What the halves tell each other.

use glam::{Quat, Vec3};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Stable pilot identifier. Late arrivals can queue while all aircraft are in use.
pub type Slot = u8;

/// Where a plane is.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Pose {
    pub at: Vec3,
    turn: [i16; 4],
    pub velocity: Vec3,
}

impl Pose {
    #[must_use]
    pub fn new(at: Vec3, turn: Quat, velocity: Vec3) -> Self {
        let turn = turn.to_array().map(|v| (v * 32_767.) as i16);
        Self { at, turn, velocity }
    }

    #[must_use]
    pub fn turn(&self) -> Quat {
        let turn = Quat::from_array(self.turn.map(f32::from));
        if turn.length_squared() < 1. { Quat::IDENTITY } else { turn.normalize() }
    }

    #[must_use]
    pub fn forward(&self) -> Vec3 {
        self.turn() * Vec3::NEG_Z
    }
}

/// Bits of [`Now::doing`].
pub mod doing {
    pub const BOOST: u8 = 1;
    pub const FIRE: u8 = 2;
    pub const BRAKE: u8 = 4;
    pub const REPAIR: u8 = 8;
    /// An enemy radar/IR seeker is currently locking onto this aircraft.
    pub const LOCKED: u8 = 16;
    /// Actively flying a pilot-triggered maneuver (Cobra, Power Loop, etc.).
    pub const MANEUVER: u8 = 32;
    /// Pulling a High-G / AoA-Drift turn.
    pub const HIGH_G: u8 = 64;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Teams,
    Alone,
    Strike,
}

/// Reserved missile destination, outside the pilot slot range.
pub const RADAR_SITE: Slot = Slot::MAX;
pub const RADAR_HITS: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strike {
    pub wins: [u8; 2],
    pub attackers: u8,
    /// Missile impacts still needed.
    pub remaining: u8,
}

impl Strike {
    #[must_use]
    pub fn finished(self) -> bool {
        self.wins.contains(&3)
    }
}

/// The time of day and the weather.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sky {
    /// Another one each round.
    #[default]
    Varied,
    Day,
    Sunset,
    Night,
    Storm,
    Winter,
    /// An early morning with fog in the valleys.
    Mist,
}

impl Sky {
    pub const ALL: [Self; 7] =
        [Self::Varied, Self::Day, Self::Sunset, Self::Night, Self::Storm, Self::Winter, Self::Mist];

    /// What it is in this round.
    #[must_use]
    pub fn in_round(self, round: usize) -> Self {
        let turns = [Self::Day, Self::Sunset, Self::Storm, Self::Night, Self::Winter, Self::Mist];
        if self == Self::Varied { turns[round % turns.len()] } else { self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub mode: Mode,
    pub map: crate::land::Map,
    /// Fill up with bots to this many planes.
    pub planes: u8,
    /// From 0 to 2.
    pub skill: u8,
    pub minutes: u8,
    pub sky: Sky,
    pub no_hud: bool,
    pub disco: bool,
    /// Missiles, bullets and flares are Mikus. Only for the looks.
    pub miku: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Teams,
            map: crate::land::Map::default(),
            planes: 10,
            skill: 1,
            minutes: 8,
            sky: Sky::Varied,
            no_hud: false,
            disco: true,
            miku: false,
        }
    }
}

impl Settings {
    #[must_use]
    pub fn valid(self) -> bool {
        self.planes <= crate::MOST_PLANES as u8 && self.skill <= 2 && (3..=20).contains(&self.minutes)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToServer {
    /// Take off, or take off with another plane.
    Fly {
        plane: u8,
    },
    /// Where I am. `throttle` is only for the looks of it.
    Here {
        pose: Pose,
        doing: u8,
        throttle: u8,
    },
    /// My rounds hit somebody.
    Hit {
        who: Slot,
        rounds: u8,
    },
    Missile {
        at: Option<Slot>,
    },
    Flare,
    /// I flew into something.
    Crash,
    /// Leave the flight line, including the next round.
    StandDown,
    /// Only from the host.
    Set(Settings),
    /// Who my missile seeker is currently locking onto (for RWR pre-launch warning).
    Lock {
        at: Option<Slot>,
    },
    /// Structural over-G airframe stress event from pushing past rated G limits.
    OverG,
}

/// Totals for a timed battle or a whole best-of-five.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchStats {
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub crashes: u32,
    pub missiles: u32,
    pub flares: u32,
    pub radar_hits: u32,
    pub fastest_kmh: u16,
    /// Fictional replacement cost in millions.
    pub claims: u32,
}

/// The insurance company's completely made-up price list, in plane order.
pub const WRITE_OFF: [u32; crate::planes::PLANES.len()] = [65, 68, 110, 97, 82, 35, 85, 125, 185, 48, 73, 119];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pilot {
    pub slot: Slot,
    pub name: String,
    pub bot: bool,
    pub ready: bool,
    pub team: u8,
    pub plane: u8,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub score: u32,
    pub stats: MatchStats,
}

/// One plane in the air.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Now {
    pub slot: Slot,
    pub pose: Pose,
    pub doing: u8,
    pub throttle: u8,
    /// In percent.
    pub health: u8,
    /// Authoritative airframe & subsystem damage bits (`crate::damage::bits`).
    pub damage: u8,
    /// Still on their racks.
    pub missiles: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct MissileNow {
    pub id: u16,
    pub from: Slot,
    pub to: Option<Slot>,
    pub at: Vec3,
    pub velocity: Vec3,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub now_ms: u32,
    pub planes: Vec<Now>,
    pub missiles: Vec<MissileNow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weapon {
    Gun,
    Missile,
    Ground,
    /// Pieces of another plane.
    Debris,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Stage {
    Ready {
        launch_ms: Option<u32>,
    },
    Strike,
    /// Until this moment.
    Fight {
        until_ms: u32,
    },
    Over {
        until_ms: u32,
        winner: Winner,
    },
}

impl Stage {
    #[must_use]
    pub fn fighting(self) -> bool {
        matches!(self, Self::Fight { .. } | Self::Strike)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Winner {
    Team(u8),
    Pilot(Slot),
    Nobody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bonus {
    FirstBlood,
    GunKill,
    ManeuverKill,
    Revenge,
    Savior,
    Bounty,
    RadarHit,
    Evaded,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToClient {
    Welcome {
        you: Slot,
        now_ms: u32,
    },
    Roster {
        pilots: Vec<Pilot>,
        settings: Settings,
        host: Slot,
        stage: Stage,
        strike: Option<Strike>,
        /// Never `Varied`.
        sky: Sky,
    },
    World(World),
    /// Somebody is in the air again.
    Up {
        slot: Slot,
        pose: Pose,
    },
    Down {
        slot: Slot,
        by: Option<Slot>,
        weapon: Weapon,
        at: Vec3,
        velocity: Vec3,
    },
    /// You got hurt, by nobody in particular if it was debris.
    Hurt {
        by: Option<Slot>,
        health: u8,
        damage: u8,
        newly_broken: u8,
        weapon: Weapon,
        /// World position the hit came from (for directional knockback & indicators).
        from: Option<Vec3>,
    },
    /// You hurt somebody.
    Hurting {
        who: Slot,
        health: u8,
        weapon: Weapon,
    },
    Boom {
        at: Vec3,
    },
    Flares {
        slot: Slot,
    },
    /// The best pilots of this server.
    Aces(Vec<Ace>),
    /// Tactical combat bonus awarded to this pilot.
    Bonus {
        kind: Bonus,
        points: u16,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ace {
    pub name: String,
    pub kills: u32,
    pub deaths: u32,
    pub wins: u32,
}

#[must_use]
pub fn pack<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_stdvec(message).unwrap_or_default()
}

#[must_use]
pub fn unpack<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    postcard::from_bytes(bytes).ok()
}
