//! What the halves tell each other.

use glam::{Quat, Vec3};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Place in the list of planes: below [`crate::MOST_PLANES`].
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Teams,
    Alone,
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
}

impl Sky {
    pub const ALL: [Self; 6] = [Self::Varied, Self::Day, Self::Sunset, Self::Night, Self::Storm, Self::Winter];

    /// What it is in this round.
    #[must_use]
    pub fn in_round(self, round: usize) -> Self {
        let turns = [Self::Day, Self::Sunset, Self::Storm, Self::Night, Self::Winter];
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
}

impl Default for Settings {
    fn default() -> Self {
        Self { mode: Mode::Teams, map: crate::land::Map::default(), planes: 10, skill: 1, minutes: 8, sky: Sky::Varied }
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
    /// Only from the host.
    Set(Settings),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pilot {
    pub slot: Slot,
    pub name: String,
    pub bot: bool,
    pub team: u8,
    pub plane: u8,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub score: u32,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Stage {
    /// Until this moment.
    Fight {
        until_ms: u32,
    },
    Over {
        until_ms: u32,
        winner: Winner,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Winner {
    Team(u8),
    Pilot(Slot),
    Nobody,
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
    /// You got hurt.
    Hurt {
        by: Slot,
        health: u8,
        weapon: Weapon,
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
