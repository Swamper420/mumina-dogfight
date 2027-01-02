//! What it sounds like. Recordings where there are good ones, and physically modelled synthesis
//! for engines, cannons, warnings, impacts, weather, and cockpit acoustics.

use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::io::Cursor;
use std::rc::Rc;

use dogfight_rules::Random;
use glam::Vec3;
use lewton::inside_ogg::OggStreamReader;
use mumina_arcade_sdk::Wake;
use mumina_arcade_sdk::sound::{Clip, Mixer};

use crate::desk::{Desk, EngineProfile, Knobs, NEARS, Near, RATE, Voice};
use crate::gfx::View;

fn clip(ogg: &[u8]) -> Clip {
    let mut samples = Vec::new();
    if let Ok(mut reader) = OggStreamReader::new(Cursor::new(ogg)) {
        while let Ok(Some(packet)) = reader.read_dec_packet_itl() {
            samples.extend(packet.iter().map(|s| f32::from(*s) / 32_768.));
        }
    }
    Clip::new(samples)
}

fn made(seconds: f32, mut f: impl FnMut(f32) -> f32) -> Clip {
    let n = (seconds * RATE) as usize;
    Clip::new((0..n).map(|i| f(i as f32 / RATE)).collect())
}

fn tone(t: f32, hz: f32) -> f32 {
    (t * hz * TAU).sin()
}

/// Two pressure fronts, from the nose and the tail. Each starts with a sharp
/// crack and leaves a much slower wash of turbulent air, without a pitched note.
fn sonic_boom() -> Clip {
    let mut dice = Random(0x5EED_B00F);
    let (mut air, mut body, mut bass, mut drift) = (0., 0., 0., 0.);
    made(1.05, |t| {
        let noise = dice.both();
        air += (noise - air) * 0.49;
        body += (air - body) * 0.074;
        bass += (body - bass) * 0.014;
        drift += (bass - drift) * 0.0035;
        let front = |age: f32| {
            if age < 0. {
                return 0.;
            }
            let pressure = (1. - age * 205.) * (-age * 205.).exp();
            let crack = (air - body) * (-age * 87.).exp();
            let slam = (body - bass) * (-age * 22.).exp();
            let roll = (bass - drift) * (-age * 5.8).exp();
            (pressure * 1.65 + crack * 1.35 + slam * 2.8 + roll * 5.7) * (age * 5500.).min(1.)
        };
        (front(t) + 0.82 * front(t - 0.112)).tanh() * ((1.05 - t) * 10.).min(1.)
    })
}

/// Pyrotechnic countermeasure cartridge pop followed by a crackling magnesium hiss.
fn flare_clip() -> Clip {
    let mut dice = Random(0xF1A2_E077);
    let (mut hi, mut mid, mut lo) = (0., 0., 0.);
    made(0.62, |t| {
        let n = dice.both();
        hi += (n - hi) * 0.55;
        mid += (n - mid) * 0.18;
        lo += (n - lo) * 0.03;
        let pop = (tone(t, 240. - t * 1400.) * 0.65 + mid * 1.6) * (-t * 72.).exp() * (t * 900.).min(1.);
        let sizzle_mod = 0.72 + 0.28 * (t * 53. * TAU).sin().abs();
        let hiss = (hi - lo) * sizzle_mod * (-t * 5.2).exp() * (t * 60.).min(1.) * 0.82;
        ((pop + hiss) * 1.25).tanh() * ((0.62 - t) * 15.).min(1.)
    })
}

/// Crisp tactical confirmation chime with harmonic shimmer and subtle sub-impact.
fn kill_clip() -> Clip {
    made(0.46, |t| {
        let first = (tone(t, 880.) + tone(t, 1320.) * 0.28 + tone(t, 1760.) * 0.15) * (-t * 14.).exp();
        let t2 = (t - 0.085).max(0.);
        let second = if t >= 0.085 {
            (tone(t2, 1318.5) + tone(t2, 1975.5) * 0.30 + tone(t2, 2637.) * 0.14) * (-t2 * 9.5).exp()
        } else {
            0.
        };
        let punch = tone(t, 140. - t * 220.) * (-t * 36.).exp() * 0.22;
        ((first * 0.42 + second * 0.52 + punch) * (t * 450.).min(1.)).tanh() * 0.58 * ((0.46 - t) * 20.).min(1.)
    })
}

/// Tactile mechanical cockpit switch / detent click.
fn click_clip() -> Clip {
    let mut dice = Random(0xC11C_0042);
    let mut lp = 0.;
    made(0.045, |t| {
        let n = dice.both();
        lp += (n - lp) * 0.42;
        let snap = (n - lp) * (-t * 210.).exp() * 0.85;
        let spring = (tone(t, 2100.) * 0.32 + tone(t, 3750.) * 0.18) * (-t * 145.).exp();
        (snap + spring) * (t * 2400.).min(1.) * 0.55
    })
}

/// Crisp ballistic hit-confirmation tick (distinct from cockpit UI click).
fn hit_mark_clip() -> Clip {
    let mut dice = Random(0x417_9901);
    let mut lp = 0.;
    made(0.065, |t| {
        let n = dice.both();
        lp += (n - lp) * 0.30;
        let snap = (n - lp) * (-t * 160.).exp() * 0.9;
        let ping = (tone(t, 2450.) * 0.35 + tone(t, 1680.) * 0.22) * (-t * 95.).exp();
        let body = tone(t, 190.) * (-t * 80.).exp() * 0.25;
        ((snap + ping + body) * (t * 2200.).min(1.)).tanh() * 0.55
    })
}

/// Violent metallic shrapnel impact + tearing aluminum crunch + hull thud.
fn hurt_clip() -> Clip {
    let mut dice = Random(0x9077_A11F);
    let (mut lo, mut hi) = (0., 0.);
    made(0.40, |t| {
        let n = dice.both();
        lo += (n - lo) * 0.10;
        hi += (n - hi) * 0.58;
        let thud = tone(t, 88. - t * 95.) * (-t * 14.).exp() * 0.85;
        let crunch = (lo * 2.4 + (hi - lo) * 1.1) * (-t * 16.).exp();
        let ring = (tone(t, 340.) * 0.22 + tone(t, 615.) * 0.16 + tone(t, 1180.) * 0.11) * (-t * 22.).exp();
        ((thud + crunch + ring) * (t * 1800.).min(1.)).tanh() * 0.92 * ((0.40 - t) * 15.).min(1.)
    })
}

/// Doppler-swept jet flyby: falling turbine scream + shock-cone air rush + wake crackle.
fn whoosh_clip() -> Clip {
    let mut dice = Random(0xF17B_7001);
    let (mut lp1, mut lp2, mut crackle) = (0., 0., 0.);
    let mut phase = 0_f32;
    made(1.05, |t| {
        let n = dice.both();
        // Approach peaks around t = 0.34 s, then Doppler drops smoothly.
        let doppler = 0.5 - 0.5 * ((t - 0.34) * 5.8).tanh();
        let open = 0.08 + 0.44 * doppler;
        lp1 += (n - lp1) * open;
        lp2 += (lp1 - lp2) * 0.04;
        let bell = (-((t - 0.34) / if t < 0.34 { 0.12 } else { 0.26 }).powi(2)).exp();
        let hz = 520. + 1120. * doppler;
        phase = (phase + hz / RATE).fract();
        let turbine = ((phase * TAU).sin() + (phase * TAU * 2.).sin() * 0.25) * bell * 0.16;
        let hit = if t > 0.32 && n > 0.965 { (n - 0.93) * 8. } else { 0. };
        crackle = crackle * 0.90 + hit;
        let wake = (lp1 - lp2) * (1.55 + crackle * 0.65) * bell;
        let sub = tone(t, 76. - t * 28.) * bell * 0.32;
        (wake + turbine + sub).tanh() * ((1.05 - t) * 12.).min(1.)
    })
}

/// Pneumatic missile ejector KA-CHUNK + metallic pylon rail release.
fn thud_clip() -> Clip {
    let mut dice = Random(0xE1EC_7002);
    let (mut lo, mut hi) = (0., 0.);
    made(0.34, |t| {
        let n = dice.both();
        lo += (n - lo) * 0.16;
        hi += (n - hi) * 0.52;
        let piston = tone(t, 108. - t * 145.) * (-t * 16.).exp() * 0.92;
        let clank = (tone(t, 490.) * 0.24 + tone(t, 1260.) * 0.15) * (-t * 36.).exp();
        let puff = (hi - lo) * (-t * 28.).exp() * 0.9 + lo * (-t * 18.).exp() * 1.4;
        ((piston + clank + puff) * (t * 2200.).min(1.)).tanh() * 0.92 * ((0.34 - t) * 18.).min(1.)
    })
}

/// Authentic VHF/UHF military radio squelch burst (bandpassed + carrier click).
fn static_clip() -> Clip {
    let mut dice = Random(0x50E1_C401);
    let (mut hp, mut lp) = (0., 0.);
    made(0.24, |t| {
        let n = dice.both();
        hp += (n - hp) * 0.055;
        let band = n - hp;
        lp += (band - lp) * 0.32;
        let click_in = (-t * 180.).exp() * 0.45;
        let click_out = (-(t - 0.19).abs() * 160.).exp() * 0.32;
        let env = (t * 220.).min(1.) * ((0.24 - t) * 28.).min(1.);
        (lp * 1.55 * env + click_in + click_out).tanh() * 0.38
    })
}

/// Deep cinematic shockwave sub-drop.
fn deep_clip() -> Clip {
    let mut dice = Random(0xDEEB_0011);
    let mut sub = 0.;
    made(1.6, |t| {
        sub += (dice.both() - sub) * 0.008;
        let phase = 25. * t + 44. * (1. - (-t * 4.8).exp()) / 4.8;
        let wave = (phase * TAU).sin() * 0.92 + sub * 2.4;
        (wave * (1. - t / 1.6).powi(2) * (t * 75.).min(1.)).tanh() * 0.95
    })
}

/// Visceral afterburner ignition light-off THUMP + expanding combustion bloom.
fn afterburner_clip() -> Clip {
    let mut dice = Random(0xAB19_7E01);
    let (mut lo, mut mid, mut hi) = (0., 0., 0.);
    made(0.72, |t| {
        let n = dice.both();
        lo += (n - lo) * 0.018;
        mid += (n - mid) * 0.09;
        hi += (n - hi) * 0.45;
        let phase = 34. * t + 46. * (1. - (-t * 11.).exp()) / 11.;
        let thump = (phase * TAU).sin() * (-t * 7.5).exp() * 0.95;
        let bloom = (lo * 3.8 + mid * 1.4) * (1. - (-t * 18.).exp()) * (-t * 3.6).exp();
        let ignite = (hi - mid) * (-t * 14.).exp() * 0.65;
        ((thump + bloom + ignite) * (t * 600.).min(1.)).tanh() * 0.88 * ((0.72 - t) * 10.).min(1.)
    })
}

/// Supersonic ballistic N-wave SNAP-ZIP for rounds missing by a few metres.
fn bullet_snap_clip() -> Clip {
    let mut dice = Random(0xB011_E755);
    let mut lp = 0.;
    made(0.20, |t| {
        let n = dice.both();
        lp += (n - lp) * 0.36;
        // Razor-sharp N-wave pressure spike in first 3 ms.
        let nwave = (1. - t * 650.) * (-t * 650.).exp() * 1.6;
        let crack = (n - lp) * (-t * 58.).exp() * 1.25;
        let zip = tone(t, 2200. - t * 7500.) * (-t * 28.).exp() * 0.22;
        ((nwave + crack + zip) * (t * 3500.).min(1.)).tanh() * 0.88 * ((0.20 - t) * 20.).min(1.)
    })
}

/// Over-G metallic airframe groan & structural spar pop.
fn stress_clip() -> Clip {
    let mut dice = Random(0x57AE_5501);
    let mut lp = 0.;
    made(0.55, |t| {
        let n = dice.both();
        lp += (n - lp) * 0.14;
        let groan = (tone(t, 185. + t * 35.) * 0.32 + tone(t, 312.) * 0.22 + tone(t, 540.) * 0.12)
            * (1. - (-t * 20.).exp())
            * (-t * 4.8).exp();
        let snap = if t > 0.06 {
            let dt = t - 0.06;
            ((n - lp) * 0.95 + tone(dt, 880.) * 0.24) * (-dt * 44.).exp()
        } else {
            0.
        };
        ((groan + snap + lp * 0.65 * (-t * 6.).exp()) * 0.95).tanh() * 0.55 * ((0.55 - t) * 12.).min(1.)
    })
}

/// Structural part shear: tearing aluminum + bending spar screech + rushing air rip.
fn shear_clip() -> Clip {
    let mut dice = Random(0x54EA_8007);
    let (mut lo, mut hi) = (0., 0.);
    made(0.66, |t| {
        let n = dice.both();
        lo += (n - lo) * 0.08;
        hi += (n - hi) * 0.48;
        let tear = (hi - lo) * (0.65 + 0.35 * (t * 37. * TAU).sin()) * (-t * 5.2).exp() * 1.5;
        let screech = (tone(t, 760. - t * 380.) * 0.28 + tone(t, 1420. - t * 520.) * 0.18) * (-t * 8.5).exp();
        let slam = (tone(t, 95. - t * 70.) * 0.65 + lo * 2.2) * (-t * 11.).exp();
        ((tear + screech + slam) * (t * 1400.).min(1.)).tanh() * 0.92 * ((0.66 - t) * 10.).min(1.)
    })
}

/// Multi-stage rolling storm thunderclap (electrostatic crack + modulated valley roll).
fn thunder_clip() -> Clip {
    let mut dice = Random(0x740D_E801);
    let (mut sub, mut low, mut mid) = (0., 0., 0.);
    made(2.6, |t| {
        let n = dice.both();
        sub += (n - sub) * 0.008;
        low += (n - low) * 0.032;
        mid += (n - mid) * 0.22;
        let crack = (mid - low) * (-t * 16.).exp() * 1.15;
        // Rolling secondary claps as sound arrives from different altitudes of the bolt.
        let roll_mod = 0.58 + 0.26 * (t * 4.7 * TAU).sin() + 0.16 * (t * 8.3 * TAU + 1.1).cos();
        let rumble = (sub * 5.8 + low * 2.4) * roll_mod * (-t * 1.15).exp() * (t * 25.).min(1.);
        ((crack + rumble) * 1.25).tanh() * 0.94 * ((2.6 - t) * 4.).min(1.)
    })
}

/// Resonant sub-bass phase drop + crystalline harmonic sweep for portal shots & warps.
fn portal_clip() -> Clip {
    let mut dice = Random(0x90A7_A101);
    let mut lp = 0.;
    made(0.76, |t| {
        lp += (dice.both() - lp) * 0.25;
        let sub_phase = 36. * t + 85. * (1. - (-t * 7.).exp()) / 7.;
        let sub = (sub_phase * TAU).sin() * (-t * 4.2).exp() * 0.72;
        let sweep_hz = 320. + 980. * (-t * 4.5).exp();
        let crystal = (tone(t, sweep_hz) * 0.34 + tone(t, sweep_hz * 1.5) * 0.22 + tone(t, sweep_hz * 2.02) * 0.14)
            * (-t * 3.8).exp();
        let shimmer = lp * (1. - (-t * 16.).exp()) * (-t * 5.5).exp() * 0.7;
        ((sub + crystal + shimmer) * (t * 300.).min(1.)).tanh() * 0.85 * ((0.76 - t) * 10.).min(1.)
    })
}

/// Heavy hydro-impact plunge + surging water spray hiss.
fn splash_clip() -> Clip {
    let mut dice = Random(0x591A_5401);
    let (mut lo, mut mid, mut hi) = (0., 0., 0.);
    made(1.1, |t| {
        let n = dice.both();
        lo += (n - lo) * 0.025;
        mid += (n - mid) * 0.14;
        hi += (n - hi) * 0.55;
        let plunge = (tone(t, 110. - t * 85.) * 0.65 + lo * 3.4) * (-t * 8.5).exp();
        let spray = (hi - mid) * (1. - (-t * 14.).exp()) * (-t * 2.6).exp() * 1.05;
        let surge = (mid - lo) * (-t * 3.8).exp() * 1.1;
        ((plunge + spray + surge) * (t * 400.).min(1.)).tanh() * 0.90 * ((1.1 - t) * 6.).min(1.)
    })
}

/// Crisp mid/distant supersonic cannon crack for enemy gunfire.
fn gun_distant_clip() -> Clip {
    let mut dice = Random(0x600D_1571);
    let (mut lo, mut hi) = (0., 0.);
    made(0.14, |t| {
        let n = dice.both();
        lo += (n - lo) * 0.07;
        hi += (n - hi) * 0.48;
        let bark = ((hi - lo) * 1.55 + lo * 2.1 + tone(t, 165. - t * 420.) * 0.35) * (-t * 38.).exp();
        (bark * (t * 2800.).min(1.)).tanh() * 0.85 * ((0.14 - t) * 25.).min(1.)
    })
}

/// Subtle pneumatic/mechanical pylon latch click when a missile reloads.
fn rearm_clip() -> Clip {
    let mut dice = Random(0xAEAA_9001);
    let mut lp = 0.;
    made(0.16, |t| {
        let n = dice.both();
        lp += (n - lp) * 0.38;
        let latch1 = ((n - lp) * 0.8 + tone(t, 1180.) * 0.25) * (-t * 95.).exp();
        let t2 = (t - 0.055).max(0.);
        let latch2 = if t >= 0.055 { (tone(t2, 1640.) * 0.30 + tone(t2, 820.) * 0.18) * (-t2 * 70.).exp() } else { 0. };
        ((latch1 + latch2) * (t * 1800.).min(1.)).tanh() * 0.42 * ((0.16 - t) * 25.).min(1.)
    })
}

/// Acoustic signature for each of the 12 aircraft in `dogfight_rules::planes::PLANES`.
pub fn aircraft_profile(number: u8) -> EngineProfile {
    match number {
        0 => EngineProfile { twin: 0.0, pitch: 1.12, bass: 0.92, gun_rate: 100., gun_weight: 0.92 }, // F-16C
        1 => EngineProfile { twin: 1.0, pitch: 0.84, bass: 1.22, gun_rate: 96., gun_weight: 0.95 },  // F-14
        2 => EngineProfile { twin: 1.0, pitch: 1.08, bass: 1.02, gun_rate: 46., gun_weight: 1.15 },  // Eurofighter
        3 => EngineProfile { twin: 1.0, pitch: 1.10, bass: 0.98, gun_rate: 42., gun_weight: 1.22 },  // Rafale
        4 => EngineProfile { twin: 0.0, pitch: 0.88, bass: 1.32, gun_rate: 56., gun_weight: 1.12 },  // F-35A
        5 => EngineProfile { twin: 1.0, pitch: 0.96, bass: 1.12, gun_rate: 34., gun_weight: 1.30 },  // MiG-29
        6 => EngineProfile { twin: 0.0, pitch: 1.18, bass: 0.88, gun_rate: 46., gun_weight: 1.14 },  // Gripen
        7 => EngineProfile { twin: 1.0, pitch: 0.86, bass: 1.20, gun_rate: 38., gun_weight: 1.24 },  // J-20
        8 => EngineProfile { twin: 1.0, pitch: 0.94, bass: 1.24, gun_rate: 100., gun_weight: 0.94 }, // F-22
        9 => EngineProfile { twin: 1.0, pitch: 0.74, bass: 1.38, gun_rate: 112., gun_weight: 1.05 }, // MiG-31
        10 => EngineProfile { twin: 1.0, pitch: 0.88, bass: 1.28, gun_rate: 32., gun_weight: 1.32 }, // Su-35S
        11 => EngineProfile { twin: 1.0, pitch: 0.98, bass: 1.26, gun_rate: 34., gun_weight: 1.32 }, // Su-57
        _ => EngineProfile::default(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Boom,
    Far,
    Crack,
    Hit,
    Launch,
    Flare,
    Kill,
    Click,
    Hurt,
    /// Something passes close by.
    Whoosh,
    /// A missile leaves its rail.
    Thud,
    /// Radio squelch / screen glitch.
    Static,
    /// Felt more than heard.
    Deep,
    Sonic,
    /// Afterburner ignition thump.
    Afterburner,
    /// Supersonic bullet passing close.
    BulletSnap,
    /// Over-G metallic airframe stress.
    Stress,
    /// Wingtip, fin, or stabilizer shearing off in flight.
    Shear,
    /// Rolling storm thunderclap.
    Thunder,
    /// Portal bolt / warp sweep.
    Portal,
    /// Heavy water impact plunge.
    Splash,
    /// Distant enemy cannon crack.
    GunDistant,
    /// Ballistic hit-marker confirmation.
    HitMark,
    /// Missile / flare rearm latch click.
    Rearm,
}

impl Cue {
    const ALL: usize = 24;

    /// How much of it echoes back from the mountains and valleys.
    fn echo(self) -> f32 {
        match self {
            Self::Boom | Self::Crack | Self::Far | Self::Thunder => 0.62,
            Self::Sonic | Self::Splash => 0.36,
            Self::Launch | Self::GunDistant | Self::Portal => 0.28,
            Self::Afterburner => 0.22,
            _ => 0.,
        }
    }

    /// True for cockpit-internal, UI, or pilot-body cues that bypass canopy occlusion.
    fn dry(self) -> bool {
        matches!(
            self,
            Self::Kill
                | Self::Click
                | Self::HitMark
                | Self::Static
                | Self::Hurt
                | Self::Stress
                | Self::Shear
                | Self::Rearm
                | Self::Deep
        )
    }
}

/// What somebody says. The first ones are the plane (Betty), the others the radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Say {
    Missile,
    PullUp,
    Stall,
    FuelLow,
    Damage,
    GunHot,
    Fixed,
    Border,
    Fox,
    Splash,
    GoodKill,
    Double,
    Ace,
    Six,
    Go,
    Won,
    Lost,
    Minute,
}

impl Say {
    const ALL: usize = 18;

    /// True for external radio transmissions (bandpassed), false for cockpit Betty intercom.
    fn is_radio(self) -> bool {
        matches!(
            self,
            Self::Fox
                | Self::Splash
                | Self::GoodKill
                | Self::Double
                | Self::Ace
                | Self::Six
                | Self::Go
                | Self::Won
                | Self::Lost
                | Self::Minute
        )
    }

    /// Whether it cuts off somebody else, and seconds until it is said again.
    fn weight(self) -> (u8, f64) {
        match self {
            Self::PullUp => (6, 2.2),
            Self::Missile => (5, 3.4),
            Self::Won | Self::Lost => (5, 20.),
            Self::Damage => (4, 15.),
            Self::Stall => (4, 4.),
            Self::Six => (3, 24.),
            Self::Double | Self::Ace => (3, 5.),
            Self::Splash | Self::GoodKill => (2, 2.),
            Self::Fox => (2, 5.),
            Self::FuelLow | Self::GunHot | Self::Border | Self::Fixed => (1, 10.),
            Self::Minute => (3, 90.),
            Self::Go => (1, 50.),
        }
    }
}

pub struct Sounds {
    mixer: Mixer,
    knobs: Rc<Cell<Knobs>>,
    inbox: Rc<RefCell<Vec<Voice>>>,
    clips: [Clip; Cue::ALL],
    words: [Clip; Say::ALL],
    /// When each was said last, in ms.
    said: [f64; Say::ALL],
    /// Until when somebody speaks, and how important it is.
    speaking: (f64, u8),
    pub voices: bool,
    running: bool,
}

impl Sounds {
    pub fn new() -> Self {
        macro_rules! file {
            ($name:literal) => {
                clip(include_bytes!(concat!("../../assets/sound/", $name, ".ogg")))
            };
        }
        let knobs = Rc::new(Cell::new(Knobs::default()));
        let inbox = Rc::new(RefCell::new(Vec::new()));
        let mut mixer = Mixer::default();
        mixer.start(Desk::new(Rc::clone(&knobs), Rc::clone(&inbox), file!("engine"), file!("wind")));
        Self {
            mixer,
            knobs,
            inbox,
            clips: [
                file!("boom"),
                file!("far"),
                file!("crack"),
                file!("hit"),
                file!("launch"),
                flare_clip(),
                kill_clip(),
                click_clip(),
                hurt_clip(),
                whoosh_clip(),
                thud_clip(),
                static_clip(),
                deep_clip(),
                sonic_boom(),
                afterburner_clip(),
                bullet_snap_clip(),
                stress_clip(),
                shear_clip(),
                thunder_clip(),
                portal_clip(),
                splash_clip(),
                gun_distant_clip(),
                hit_mark_clip(),
                rearm_clip(),
            ],
            words: [
                file!("missile"),
                file!("pull"),
                file!("stall"),
                file!("fuel"),
                file!("damage"),
                file!("hot"),
                file!("fixed"),
                file!("border"),
                file!("fox"),
                file!("splash"),
                file!("good"),
                file!("double"),
                file!("ace"),
                file!("six"),
                file!("go"),
                file!("won"),
                file!("lost"),
                file!("minute"),
            ],
            said: [f64::MIN; Say::ALL],
            speaking: (0., 0),
            voices: true,
            running: true,
        }
    }

    fn send(&self, voice: Voice) {
        self.inbox.borrow_mut().push(voice);
    }

    pub fn play(&mut self, cue: Cue, gain: f32) {
        self.play_from(cue, gain, 0.);
    }

    /// Close by, from the left (-1) or the right (1).
    pub fn play_from(&mut self, cue: Cue, gain: f32, pan: f32) {
        self.send(Voice { echo: cue.echo() * 0.5, dry: cue.dry(), ..Voice::new(&self.clips[cue as usize], gain, pan) });
    }

    /// A supersonic round that misses by a few metres.
    pub fn whiz(&mut self, gain: f32, pan: f32) {
        let rate = 0.90 + (pan * 3.7).fract().abs() * 0.24;
        self.send(Voice { rate, echo: 0.12, ..Voice::new(&self.clips[Cue::BulletSnap as usize], gain, pan) });
    }

    /// From a place in the world: later (speed of sound), softer and duller the further away it is.
    pub fn play_at(&mut self, cue: Cue, gain: f32, at: Vec3, view: &View) {
        let near = at - view.eye;
        let far = near.length();
        let loud = gain / (1. + (far / 280.).powf(1.22));
        if loud > 0.012 {
            let pan = near.dot(view.right()) / far.max(1.) * 0.85;
            self.send(Voice {
                wait: (far / 343. * RATE).min(RATE * 6.) as usize,
                open: (1.15 / (1. + far / 380.)).clamp(0.03, 1.),
                echo: cue.echo(),
                // Subtle spatial pitch variation so rapid bursts never sound mechanical.
                rate: 0.91 + (at.x * 0.37 + at.z * 0.11 + at.y * 0.07).fract().abs() * 0.18,
                ..Voice::new(&self.clips[cue as usize], loud, pan)
            });
        }
    }

    /// Say it, unless it was said just now or there is something more important.
    pub fn say(&mut self, what: Say, now: f64) {
        let (weight, pause) = what.weight();
        let last = &mut self.said[what as usize];
        if !self.voices || now - *last < pause * 1000. || (now < self.speaking.0 && weight <= self.speaking.1) {
            return;
        }
        *last = now;
        let word = &self.words[what as usize];
        let ms = word.samples().len() as f64 / 48.;
        self.speaking = (now + ms + 180., weight);
        self.send(Voice { speech: true, radio: what.is_radio(), dry: true, ..Voice::new(word, 0.85, 0.) });
    }

    pub fn aircraft(&mut self, number: u8) {
        let profile = aircraft_profile(number);
        self.change(|k| k.profile = profile);
    }

    pub fn engine(&mut self, power: f32, loud: f32, wind: f32) {
        self.change(|k| (k.power, k.engine, k.wind) = (power, loud, wind));
    }

    /// Aerodynamic & airframe continuous effects (0..1 each).
    pub fn aero(&mut self, brake: f32, high_g: f32, stall: f32, mach_near: f32, sputter: f32) {
        self.change(|k| {
            k.brake = brake;
            k.high_g = high_g;
            k.stall = stall;
            k.mach_near = mach_near;
            k.sputter = sputter;
        });
    }

    /// Acoustic perspective & environment (cockpit, missile ride, slowmo, valley reverb, rain, low-AGL rush).
    pub fn environment(&mut self, inside: f32, ride: f32, slowmo: f32, reverb: f32, rain: f32, ground_rush: f32) {
        self.change(|k| {
            k.inside = inside;
            k.ride = ride;
            k.slowmo = slowmo;
            k.reverb = reverb;
            k.rain = rain;
            k.ground_rush = ground_rush;
        });
    }

    pub fn gun(&mut self, loud: f32) {
        self.change(|k| k.gun = loud);
    }

    pub fn warn(&mut self, alarm: f32, rwr: f32, lock: f32) {
        self.change(|k| {
            k.alarm = alarm;
            k.rwr = rwr;
            k.lock = lock;
        });
    }

    pub fn lock_envelope(&mut self, good: bool) {
        self.change(|k| k.lock_good = good);
    }

    /// How the pilot feels: shaken, pressed into the seat, wounded, and deafened, each from 0 to 1.
    pub fn body(&mut self, rough: f32, strain: f32, wound: f32, deaf: f32) {
        self.change(|k| (k.rough, k.strain, k.wound, k.deaf) = (rough, strain, wound, deaf));
    }

    /// The nearest other planes and missiles.
    pub fn near(&mut self, near: [Near; NEARS]) {
        self.change(|k| k.near = near);
    }

    /// From 0 to 10, in steps that sound alike.
    pub fn volume(&mut self, steps: u8) {
        self.change(|k| k.volume = (f32::from(steps.min(10)) / 10.).powi(2));
    }

    pub fn music(&mut self, loud: f32) {
        self.change(|k| k.music = loud);
    }

    fn change(&mut self, f: impl FnOnce(&mut Knobs)) {
        let mut knobs = self.knobs.get();
        f(&mut knobs);
        self.knobs.set(knobs);
    }

    /// Nothing is heard while the game is in the background.
    pub fn run(&mut self, on: bool) {
        self.running = on;
    }

    pub fn pump(&mut self) -> Wake {
        if self.running { self.mixer.pump() } else { Wake::Idle }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sonic_cracks_cut_through_the_engine_and_decay() {
        use mumina_arcade_sdk::sound::Source;
        let mut sounds = Sounds::new();
        let mut desk = Desk::new(
            Rc::clone(&sounds.knobs),
            Rc::clone(&sounds.inbox),
            clip(include_bytes!("../../assets/sound/engine.ogg")),
            clip(include_bytes!("../../assets/sound/wind.ogg")),
        );
        sounds.volume(10);
        sounds.engine(1.6, 0.75, 0.42);
        sounds.body(0.55, 0., 0., 0.);
        let mut mix = vec![0_f32; 96_000 * 2];
        let (before, after) = mix.split_at_mut(48_000);
        desk.mix(before);
        sounds.play(Cue::Sonic, 0.96);
        desk.mix(after);
        let rms = |samples: &[f32]| (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt();
        let engine = rms(&before[24000..]);
        let peak = after.iter().fold(0_f32, |a, b| a.max(b.abs()));
        let ms = RATE as usize * 2 / 1000;
        assert!(peak < 1., "clipped at {peak}");
        for start in [0, 112 * ms] {
            assert!(rms(&after[start..start + 18 * ms]) > engine * 1.8);
        }
        assert!(rms(&after[1000 * ms..]) < engine * 1.30);
    }

    #[test]
    fn every_clip_makes_a_sound_and_none_is_broken() {
        let sounds = Sounds::new();
        for (i, clip) in sounds.clips.iter().chain(&sounds.words).enumerate() {
            let loudest = clip.samples().iter().fold(0_f32, |a, b| a.max(b.abs()));
            assert!(loudest > 0.05 && loudest <= 1.6, "clip {i}: {loudest}");
            assert!(clip.samples().iter().all(|s| s.is_finite()), "clip {i} non-finite");
        }
    }

    #[test]
    fn important_words_cut_others_off_and_nobody_repeats_themselves() {
        let mut sounds = Sounds::new();
        let mut said = |what, now| {
            sounds.say(what, now);
            sounds.inbox.borrow_mut().drain(..).count()
        };
        assert_eq!(said(Say::Fox, 1000.), 1);
        assert_eq!(said(Say::Splash, 1100.), 0, "somebody speaks");
        assert_eq!(said(Say::PullUp, 1200.), 1);
        assert_eq!(said(Say::Missile, 1300.), 0);
        assert_eq!(said(Say::PullUp, 3300.), 0, "just said it");
        assert_eq!(said(Say::Missile, 3400.), 1);
    }
}
