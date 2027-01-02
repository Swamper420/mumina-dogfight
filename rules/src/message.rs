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

/// Reserved missile destinations for Strike objectives, outside the pilot slot range.
pub const RADAR_SITE: Slot = Slot::MAX;
pub const SAM_A: Slot = Slot::MAX - 1;
pub const SAM_B: Slot = Slot::MAX - 2;
/// Missile impacts needed to destroy the Main Command Radar (once SAM shield is down).
pub const RADAR_HITS: u8 = 4;
/// Missile impacts needed to destroy each flanking SAM battery.
pub const SAM_HITS: u8 = 2;
/// Lock-on range for Strike ground targets (forces attackers into defender intercept range).
pub const STRIKE_LOCK_RANGE: f32 = 2_300.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strike {
    pub wins: [u8; 2],
    pub attackers: u8,
    /// Remaining hits on the Main Command Radar.
    pub remaining: u8,
    /// Remaining hits on the two flanking SAM batteries (`[SAM_A, SAM_B]`).
    pub sams: [u8; 2],
}

impl Strike {
    #[must_use]
    pub fn finished(self) -> bool {
        self.wins.contains(&3)
    }

    /// True while at least one flanking SAM battery is still active (shields the Main Radar).
    #[must_use]
    pub fn shield_up(self) -> bool {
        self.sams[0] > 0 || self.sams[1] > 0
    }

    /// True when `slot` is one of the Strike ground objectives.
    #[must_use]
    pub const fn is_site(slot: Slot) -> bool {
        slot == RADAR_SITE || slot == SAM_A || slot == SAM_B
    }
}

/// Weather condition independent of time of day, day of year, temperature, and humidity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherKind {
    #[default]
    Varied,
    Clear,
    Mist,
    Storm,
}

impl WeatherKind {
    pub const ALL: [Self; 4] = [Self::Varied, Self::Clear, Self::Mist, Self::Storm];

    #[must_use]
    pub fn in_round(self, round: usize) -> Self {
        let turns = [Self::Clear, Self::Clear, Self::Storm, Self::Mist];
        if self == Self::Varied { turns[round % turns.len()] } else { self }
    }
}

/// Visual season derived physically from temperature & day of year.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Season {
    #[default]
    Summer,
    Autumn,
    Winter,
}

/// Resolved physical atmosphere for the active round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sky {
    /// Local solar hour (`0..=23`).
    pub hour: u8,
    /// Day of year (`1..=365`, e.g., 172 = Jun 21 Summer Solstice, 355 = Dec 21 Winter Solstice).
    pub day_of_year: u16,
    /// Ambient air temperature in °C (`-25..=30`; `<= 0` produces snow cover & snow precipitation).
    pub temp_c: i8,
    /// Relative humidity in percent (`10..=100`; drives condensation vapour, mist & clouds).
    pub humidity: u8,
    pub weather: WeatherKind,
}

impl Default for Sky {
    fn default() -> Self {
        Self::DAY
    }
}

impl Sky {
    pub const DAY: Self = Self { hour: 13, day_of_year: 172, temp_c: 18, humidity: 55, weather: WeatherKind::Clear };
    pub const SUNSET: Self = Self { hour: 22, day_of_year: 220, temp_c: 14, humidity: 65, weather: WeatherKind::Clear };
    pub const NIGHT: Self = Self { hour: 2, day_of_year: 290, temp_c: 6, humidity: 70, weather: WeatherKind::Clear };
    pub const STORM: Self = Self { hour: 14, day_of_year: 210, temp_c: 12, humidity: 95, weather: WeatherKind::Storm };
    pub const WINTER: Self = Self { hour: 12, day_of_year: 20, temp_c: -12, humidity: 70, weather: WeatherKind::Clear };
    pub const MIST: Self = Self { hour: 6, day_of_year: 255, temp_c: 7, humidity: 95, weather: WeatherKind::Mist };

    /// Physical freezing threshold: snow cover & snow flurries below or at 0°C.
    #[must_use]
    pub const fn snow(self) -> bool {
        self.temp_c <= 0
    }

    /// Physical season derived from temperature & calendar day (Finnish Ruska autumn Sep–Oct).
    #[must_use]
    pub const fn season(self) -> Season {
        if self.temp_c <= 0 {
            Season::Winter
        } else if self.day_of_year >= 245 && self.day_of_year <= 320 {
            Season::Autumn
        } else {
            Season::Summer
        }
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
    /// Local solar hour (`None` = Varied per round, `Some(0..=23)` = fixed hour).
    pub hour: Option<u8>,
    /// Calendar day of year (`None` = Varied per round, `Some(1..=365)` = fixed date).
    pub day_of_year: Option<u16>,
    /// Temperature in °C (`None` = Auto from day of year, `Some(-25..=30)` = fixed temp).
    pub temp_c: Option<i8>,
    /// Relative humidity in % (`None` = Auto from weather, `Some(15..=100)` = fixed humidity).
    pub humidity: Option<u8>,
    pub weather: WeatherKind,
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
            hour: None,
            day_of_year: None,
            temp_c: None,
            humidity: None,
            weather: WeatherKind::Varied,
            no_hud: false,
            disco: true,
            miku: false,
        }
    }
}

impl Settings {
    #[must_use]
    pub fn sky(self, round: usize) -> Sky {
        let hours = [13_u8, 22, 2, 7];
        let days = [172_u16, 265, 20, 135];
        let hour = self.hour.unwrap_or(hours[round % hours.len()]).min(23);
        let day_of_year = self.day_of_year.unwrap_or(days[(round / 2) % days.len()]).clamp(1, 365);
        let weather = self.weather.in_round(round);
        // Realistic seasonal temperature curve for Nordic latitudes (~-12°C Jan to +19°C Jul).
        let auto_temp = {
            let phase = (f32::from(day_of_year) - 196.) * std::f32::consts::TAU / 365.;
            (3.5 + 15.5 * phase.cos()).round() as i8
        };
        let temp_c = self.temp_c.unwrap_or(auto_temp).clamp(-25, 30);
        let auto_hum = match weather {
            WeatherKind::Storm => 95,
            WeatherKind::Mist => 92,
            _ => 58,
        };
        let humidity = self.humidity.unwrap_or(auto_hum).clamp(10, 100);
        Sky { hour, day_of_year, temp_c, humidity, weather }
    }

    #[must_use]
    pub fn valid(self) -> bool {
        self.planes <= crate::MOST_PLANES as u8
            && self.skill <= 2
            && (3..=20).contains(&self.minutes)
            && self.hour.is_none_or(|h| h <= 23)
            && self.day_of_year.is_none_or(|d| (1..=365).contains(&d))
            && self.temp_c.is_none_or(|t| (-25..=30).contains(&t))
            && self.humidity.is_none_or(|h| (10..=100).contains(&h))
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
    /// First press of `1`: open ground exit portal where the portal shot impacted.
    PortalGround {
        at: Vec3,
        dir: Vec3,
    },
    /// Second press of `1`: warp out of our ground portal and leave an active air portal behind.
    PortalJump,
    /// Key `2`: drop a Miku grape cluster bomb.
    GrapeBomb,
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

/// One active portal pair placed in the round (1 per plane per round).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct PortalPair {
    pub owner: Slot,
    /// Ground exit portal position (just above terrain/water).
    pub ground_at: Vec3,
    /// Safe upward exit direction from the ground portal.
    pub ground_dir: Vec3,
    /// Air portal left behind where the plane teleported from (`None` until 2nd press of `1`).
    pub air_at: Option<Vec3>,
    /// Flight direction facing through the air portal.
    pub air_dir: Vec3,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub now_ms: u32,
    pub planes: Vec<Now>,
    pub missiles: Vec<MissileNow>,
    pub portals: Vec<PortalPair>,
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
    /// A plane warped through a portal pair.
    Warp {
        slot: Slot,
        pose: Pose,
        from: Vec3,
        to: Vec3,
    },
    /// A pilot dropped a Miku grape cluster bomb.
    GrapeBomb {
        owner: Slot,
        at: Vec3,
        velocity: Vec3,
        seed: u32,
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
