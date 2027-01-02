//! Real-time 48 kHz stereo DSP mixer: 12-aircraft turbine & afterburner synthesis, rotary/heavy
//! cannons, cockpit occlusion, terrain-aware stereo canyon reverb, Sidewinder/RWR avionics,
//! aviation radio bandpass, 3D Doppler flybys, and master bus limiting.

use std::cell::{Cell, RefCell};
use std::f32::consts::{FRAC_PI_4, PI, SQRT_2, TAU};
use std::io::Cursor;
use std::rc::Rc;

use dogfight_rules::Random;
use lewton::inside_ogg::OggStreamReader;
use mumina_arcade_sdk::sound::{Clip, Source};

pub const RATE: f32 = 48_000.;
/// Maximum concurrent one-shot voices.
const MOST: usize = 48;
/// Nearby continuous 3D emitters (planes & missiles).
pub const NEARS: usize = 4;
/// Prime-spaced stereo canyon/mountain reverb delay lengths (191 ms .. 572 ms at 48 kHz).
const TAPS: [usize; 4] = [9_187, 13_723, 19_841, 27_457];

/// Acoustic character of a fighter's engines and cannon.
#[derive(Clone, Copy, Debug)]
pub struct EngineProfile {
    /// 0.0 single engine, 1.0 twin engine (dual-spool beating & stereo width).
    pub twin: f32,
    /// Turbine spool pitch multiplier (0.76 deep heavy .. 1.18 nimble screamer).
    pub pitch: f32,
    /// Exhaust throat bass weight (0.85 .. 1.35).
    pub bass: f32,
    /// Cannon cyclic rate in Hz (~96 Vulcan, ~48 Mauser/GIAT, ~34 GSh-30-1).
    pub gun_rate: f32,
    /// Cannon caliber punch (0.80 20mm .. 1.30 30mm).
    pub gun_weight: f32,
}

impl Default for EngineProfile {
    fn default() -> Self {
        Self { twin: 0., pitch: 1., bass: 1., gun_rate: 94., gun_weight: 0.95 }
    }
}

/// One sound that plays once.
pub struct Voice {
    pub clip: Clip,
    pub at: f32,
    pub rate: f32,
    /// Frames until it arrives (speed-of-sound delay).
    pub wait: usize,
    pub left: f32,
    pub right: f32,
    /// Distance air-absorption low-pass openness, 0..1.
    pub open: f32,
    pub dull: f32,
    pub dull2: f32,
    pub echo: f32,
    pub speech: bool,
    /// True for radio chatter (bandpassed), false for cockpit Betty intercom.
    pub radio: bool,
    /// True for cockpit-internal / UI / body cues that bypass canopy occlusion & slowmo pitch.
    pub dry: bool,
}

impl Voice {
    pub fn new(clip: &Clip, gain: f32, pan: f32) -> Self {
        // Equal-power stereo panning normalized so center (pan = 0) equals unity (1.0, 1.0).
        let angle = (pan.clamp(-1., 1.) + 1.) * FRAC_PI_4;
        Self {
            clip: clip.clone(),
            at: 0.,
            rate: 1.,
            wait: 0,
            left: gain * angle.cos() * SQRT_2,
            right: gain * angle.sin() * SQRT_2,
            open: 1.,
            dull: 0.,
            dull2: 0.,
            echo: 0.,
            speech: false,
            radio: false,
            dry: false,
        }
    }

    fn mix(&mut self, out: &mut [f32], echo: &mut [f32], pitch_scale: f32) -> bool {
        let samples = self.clip.samples();
        let step = self.rate * if self.dry || self.speech { 1. } else { pitch_scale };
        for (frame, echo) in out.as_chunks_mut::<2>().0.iter_mut().zip(echo) {
            if self.wait > 0 {
                self.wait -= 1;
                continue;
            }
            let i = self.at as usize;
            let Some(sample) = samples.get(i) else {
                return false;
            };
            let next = samples.get(i + 1).copied().unwrap_or(0.);
            let raw = sample + (next - sample) * self.at.fract();
            // Two cascaded one-pole stages give a natural 12 dB/oct atmospheric air-absorption rolloff.
            let open = self.open.clamp(0.02, 1.);
            self.dull += (raw - self.dull) * open;
            self.dull2 += (self.dull - self.dull2) * open.sqrt();
            self.at += step;
            frame[0] += self.dull2 * self.left;
            frame[1] += self.dull2 * self.right;
            *echo += self.dull2 * (self.left + self.right) * 0.5 * self.echo;
        }
        true
    }
}

/// Something else that flies nearby (jet or missile).
#[derive(Clone, Copy)]
pub struct Near {
    pub loud: f32,
    pub pan: f32,
    /// Doppler pitch ratio (higher when approaching).
    pub rate: f32,
    /// Distance air-absorption filter openness (0.04..1.0).
    pub open: f32,
    /// Afterburner intensity (0..1) for shock-cell crackle.
    pub boost: f32,
    /// True for a missile rocket motor, false for a fighter jet.
    pub missile: bool,
}

impl Default for Near {
    fn default() -> Self {
        Self { loud: 0., pan: 0., rate: 1., open: 1., boost: 0., missile: false }
    }
}

/// Continuous sound parameters updated each frame from the game simulation.
#[derive(Clone, Copy)]
pub struct Knobs {
    /// Own engine power, 0..2 (>1 = afterburner).
    pub power: f32,
    /// Own engine presence, 0..1.
    pub engine: f32,
    pub wind: f32,
    pub gun: f32,
    pub music: f32,
    /// Incoming missile alarm urgency, 0..1.
    pub alarm: f32,
    /// Pre-launch RWR radar lock warning, 0..1.
    pub rwr: f32,
    /// Seeker lock progress, 0..1.
    pub lock: f32,
    /// True when locked target is in the high-probability kill envelope.
    pub lock_good: bool,
    pub rough: f32,
    pub strain: f32,
    pub wound: f32,
    pub deaf: f32,
    /// Master volume, 0..1.
    pub volume: f32,
    /// 0 = exterior chase cam, 1 = inside cockpit.
    pub inside: f32,
    /// 0..1 missile chase camera intensity.
    pub ride: f32,
    /// 0..1 slow-motion replay intensity.
    pub slowmo: f32,
    /// 0..1 terrain/valley acoustic reflection strength.
    pub reverb: f32,
    /// 0..1 airbrake aerodynamic drag.
    pub brake: f32,
    /// 0..1 High-G / AoA-drift vortex rip and airframe groan.
    pub high_g: f32,
    /// 0..1 aerodynamic stall buffet.
    pub stall: f32,
    /// 0..1 proximity to Mach 1 transonic wave-drag rumble.
    pub mach_near: f32,
    /// 0..1 damaged engine cough/surge.
    pub sputter: f32,
    /// 0..1 storm rain intensity.
    pub rain: f32,
    /// 0..1 low-altitude ground/water proximity wash.
    pub ground_rush: f32,
    pub profile: EngineProfile,
    pub near: [Near; NEARS],
}

impl Default for Knobs {
    fn default() -> Self {
        Self {
            power: 0.,
            engine: 0.,
            wind: 0.,
            gun: 0.,
            music: 0.,
            alarm: 0.,
            rwr: 0.,
            lock: 0.,
            lock_good: false,
            rough: 0.,
            strain: 0.,
            wound: 0.,
            deaf: 0.,
            volume: 0.,
            inside: 0.,
            ride: 0.,
            slowmo: 0.,
            reverb: 0.45,
            brake: 0.,
            high_g: 0.,
            stall: 0.,
            mach_near: 0.,
            sputter: 0.,
            rain: 0.,
            ground_rush: 0.,
            profile: EngineProfile::default(),
            near: [Near::default(); NEARS],
        }
    }
}

struct Machine {
    now: Knobs,
    engine: Clip,
    wind: Clip,
    at: f64,
    at_wind: f64,
    dice: Random,
    whine: [f32; 2],
    /// Multi-band noise filters: [sub, core, mid, air, high].
    filt: [f32; 5],
    /// Supersonic afterburner shock-cell crackle state.
    crackle_env: f32,
    /// Damaged engine sputter LFO phase.
    sputter_phase: f32,
    /// Rotary/heavy cannon state.
    gun_phase: f32,
    gun_tail: f32,
    gun_sub: f32,
    /// Avionics phases.
    beep_phase: f32,
    beep_mod: f32,
    beep_time: f32,
    /// Cockpit ECS / avionics fan hum phase.
    ecs_phase: f32,
    /// Nearby 3D emitter playback cursors & lowpass states.
    others: [f64; NEARS],
    other_lp: [f32; NEARS],
    other_whine: [f32; NEARS],
    /// Pilot body & airframe states.
    breath: f32,
    heart: f32,
    rattle: [f32; 3],
    groan_phase: f32,
    stall_phase: f32,
    rain_drop: f32,
    rain_lp: f32,
}

fn looped(clip: &Clip, at: f64) -> f32 {
    // Overlap-crossfade the loop seam so it never clicks.
    let samples = clip.samples();
    let fade = 9_600;
    if samples.len() < fade * 3 {
        return 0.;
    }
    let long = (samples.len() - fade) as f64;
    let at = at.rem_euclid(long);
    let (i, part) = (at as usize, at.fract() as f32);
    let read = |i: usize| samples[i] + (samples.get(i + 1).copied().unwrap_or(0.) - samples[i]) * part;
    if i < fade {
        let t = i as f32 / fade as f32;
        read(i) * t + read(i + long as usize) * (1. - t)
    } else {
        read(i)
    }
}

impl Machine {
    fn new(engine: Clip, wind: Clip) -> Self {
        Self {
            now: Knobs::default(),
            engine,
            wind,
            at: 0.,
            at_wind: 0.,
            dice: Random(4242),
            whine: [0.; 2],
            filt: [0.; 5],
            crackle_env: 0.,
            sputter_phase: 0.,
            gun_phase: 0.,
            gun_tail: 0.,
            gun_sub: 0.,
            beep_phase: 0.,
            beep_mod: 0.,
            beep_time: 0.,
            ecs_phase: 0.,
            others: [0.; NEARS],
            other_lp: [0.; NEARS],
            other_whine: [0.; NEARS],
            breath: 0.,
            heart: 0.,
            rattle: [0.; 3],
            groan_phase: 0.,
            stall_phase: 0.,
            rain_drop: 0.,
            rain_lp: 0.,
        }
    }

    /// Mix continuous world sounds into `world` (subject to canopy occlusion) and cockpit-internal
    /// sounds into `cockpit` (always dry & crisp), plus acoustic reverb sends into `echo`.
    fn mix(&mut self, goal: &Knobs, world: &mut [f32], cockpit: &mut [f32], echo: &mut [f32]) {
        let now = &mut self.now;
        now.profile = goal.profile;
        now.lock_good = goal.lock_good;
        let prof = now.profile;

        for ((w_frame, c_frame), echo_send) in
            world.as_chunks_mut::<2>().0.iter_mut().zip(cockpit.as_chunks_mut::<2>().0.iter_mut()).zip(echo.iter_mut())
        {
            let slide = |a: &mut f32, b: f32, k: f32| *a += (b - *a) * k;
            slide(&mut now.power, goal.power, 0.00014);
            slide(&mut now.engine, goal.engine, 0.00045);
            slide(&mut now.wind, goal.wind, 0.00025);
            let quick = if goal.gun > now.gun { 0.035 } else { 0.003 };
            slide(&mut now.gun, goal.gun, quick);
            slide(&mut now.inside, goal.inside, 0.0012);
            slide(&mut now.ride, goal.ride, 0.0015);
            slide(&mut now.slowmo, goal.slowmo, 0.0008);
            slide(&mut now.brake, goal.brake, 0.0006);
            slide(&mut now.high_g, goal.high_g, 0.0006);
            slide(&mut now.stall, goal.stall, 0.0005);
            slide(&mut now.mach_near, goal.mach_near, 0.0005);
            slide(&mut now.sputter, goal.sputter, 0.0008);
            slide(&mut now.rain, goal.rain, 0.00025);
            slide(&mut now.ground_rush, goal.ground_rush, 0.0005);

            let slow_pitch = 1. - now.slowmo * 0.48;
            let noise = self.dice.both();

            // Multi-band shaped noise bank shared across turbine, aero, rain, and cannon.
            self.filt[0] += (noise - self.filt[0]) * 0.008; // deep sub-rumble (~60 Hz)
            self.filt[1] += (noise - self.filt[1]) * (0.022 + 0.045 * now.power); // jet core
            self.filt[2] += (self.filt[1] - self.filt[2]) * 0.11; // smooth bass body
            self.filt[3] += (noise - self.filt[3]) * 0.32; // mid/upper aero
            self.filt[4] += (noise - self.filt[4]) * 0.68; // crisp air / hiss

            // --- 1. Own Jet Engine, Twin-Spool Harmonics, Afterburner Crackle & Sputter ---
            let mut eng_l = 0.;
            let mut eng_r = 0.;
            let jet_mix = now.engine * (1. - now.ride * 0.92);
            if jet_mix > 0.001 {
                self.sputter_phase = (self.sputter_phase + (6.5 + now.sputter * 9.0) / RATE).fract();
                let cough = if now.sputter > 0.02 {
                    let dip = ((self.sputter_phase * TAU).sin() * (self.sputter_phase * TAU * 2.37).cos()).max(0.);
                    1. - now.sputter * (0.28 + 0.55 * dip)
                } else {
                    1.
                };
                let eff_power = (now.power * cough).max(0.05);
                let boost = (eff_power - 1.).max(0.);

                self.at += f64::from((0.76 + eff_power * 0.52) * prof.pitch.sqrt() * slow_pitch);
                let base_loop = looped(&self.engine, self.at);

                // Dual-spool compressor blade-pass whine (twin engines beat slightly in stereo).
                let f1 = (820. + eff_power * 1240.) * prof.pitch * slow_pitch;
                let detune = 1. + 0.011 * prof.twin;
                self.whine[0] = (self.whine[0] + f1 / RATE).fract();
                self.whine[1] = (self.whine[1] + f1 * detune / RATE).fract();
                let w0 = (self.whine[0] * TAU).sin() + (self.whine[0] * TAU * 2.).sin() * 0.25;
                let w1 = (self.whine[1] * TAU).sin() + (self.whine[1] * TAU * 2.).sin() * 0.25;
                let whine_gain = 0.016 * (1. - boost * 0.55) * (0.7 + 0.5 * now.inside);
                let whine_l = (w0 * (1. - 0.35 * prof.twin) + w1 * 0.35 * prof.twin) * whine_gain;
                let whine_r = (w1 * (1. - 0.35 * prof.twin) + w0 * 0.35 * prof.twin) * whine_gain;

                // Supersonic jet afterburner shock-cell crackle: asymmetric, snappy broadband pops.
                let crackle_hit =
                    if boost > 0.05 && noise > (0.985 - boost * 0.018) { (noise - 0.94) * 14. * boost } else { 0. };
                self.crackle_env = self.crackle_env * 0.92 + crackle_hit;
                let crackle =
                    (self.filt[4] - self.filt[2]) * self.crackle_env.min(1.6) * 0.42 * (1. - now.inside * 0.65);

                // Exhaust body + sub-bass thrust + afterburner roar.
                let core = base_loop * (0.26 + 0.28 * eff_power)
                    + self.filt[2] * (0.50 + 1.85 * boost) * prof.bass
                    + self.filt[0] * (0.45 + 1.40 * boost) * prof.bass;

                // Subtle stereo spread for twin-engine fighters.
                let spread = (self.filt[3] - self.filt[1]) * 0.14 * prof.twin * (0.4 + boost);
                eng_l = (core + crackle + whine_l + spread) * jet_mix;
                eng_r = (core + crackle + whine_r - spread) * jet_mix;

                // Send a tiny fraction of afterburner roar into the canyon reverb at low altitude.
                if boost > 0.25 {
                    *echo_send += (core + crackle) * boost * 0.05 * (1. - now.inside * 0.7);
                }
            }

            // --- 2. Missile Chase Camera Rocket Motor ---
            if now.ride > 0.005 {
                let rocket_roar = self.filt[2] * 1.4 + (self.filt[4] - self.filt[1]) * 0.55;
                let scream = self.filt[3] * 0.65;
                let r_sig = (rocket_roar + scream) * now.ride * 0.68;
                eng_l += r_sig;
                eng_r += r_sig;
            }

            // --- 3. Aerodynamics: Wind, Airbrake, Mach-1 Transonic, High-G Vortex, Stall, Rain, Low-AGL ---
            self.at_wind += f64::from((0.88 + now.wind * 0.55) * slow_pitch);
            let wind_sig = looped(&self.wind, self.at_wind) * now.wind;

            // Airbrake: heavy turbulent drag roar + mid-frequency air-door buffet.
            let brake_sig = if now.brake > 0.01 {
                (self.filt[2] * 1.35 + (self.filt[3] - self.filt[1]) * 0.85) * now.brake * 0.45
            } else {
                0.
            };

            // Transonic Mach-1 pressure buildup right below the sound barrier.
            let mach_sig = if now.mach_near > 0.01 { self.filt[0] * 3.8 * now.mach_near * 0.42 } else { 0. };

            // High-G / AoA-drift: tearing wing-root vortices + subtle metallic airframe groan in cockpit.
            let mut vortex_sig = 0.;
            let mut cockpit_extra = 0.;
            if now.high_g > 0.01 {
                let rip = (self.filt[3] - self.filt[0]) * 0.90 + self.filt[2] * 0.95;
                vortex_sig = rip * now.high_g * 0.22;
                self.groan_phase = (self.groan_phase + (78. + now.high_g * 40.) / RATE).fract();
                let groan = (self.groan_phase * TAU).sin() * (0.5 + 0.5 * (self.groan_phase * TAU * 2.13).sin());
                cockpit_extra += groan * now.high_g * 0.048;
            }

            // Stall buffet: rhythmic low-frequency aerodynamic wing shudder.
            if now.stall > 0.01 {
                self.stall_phase = (self.stall_phase + (11. + now.stall * 5.) / RATE).fract();
                let pulse = 0.5 + 0.5 * (self.stall_phase * TAU).sin();
                let shudder = self.filt[0] * 4.5 * pulse * now.stall * 0.36;
                vortex_sig += shudder;
                cockpit_extra += shudder * 0.45;
            }

            // Storm rain: crisp droplets on the canopy inside, dense wet wash outside.
            let mut rain_world = 0.;
            if now.rain > 0.01 {
                let drop = if noise.abs() > (0.994 - now.rain * 0.008) { noise * 1.6 } else { 0. };
                self.rain_drop = self.rain_drop * 0.86 + drop;
                self.rain_lp += (noise - self.rain_lp) * 0.45;
                let wash = (self.filt[4] - self.filt[1]) * 0.14 * now.rain;
                let patter = (self.rain_drop * 0.32 + self.rain_lp * 0.06) * now.rain;
                rain_world = wash * (1. - now.inside * 0.5);
                cockpit_extra += patter * (0.25 + 0.75 * now.inside);
            }

            // Low-altitude ground / water proximity rush.
            let rush_sig = if now.ground_rush > 0.01 {
                (self.filt[1] * 1.2 + (self.filt[3] - self.filt[1]) * 0.55) * now.ground_rush * 0.32
            } else {
                0.
            };

            let aero = wind_sig + brake_sig + mach_sig + vortex_sig + rain_world + rush_sig;

            // --- 4. Multi-Layered Rotary / Heavy Cannon ---
            let mut gun_world = 0.;
            let mut gun_cockpit = 0.;
            if now.gun > 0.001 || self.gun_tail > 0.001 {
                let rate = prof.gun_rate * slow_pitch;
                let prev_phase = self.gun_phase;
                self.gun_phase = (self.gun_phase + rate / RATE).fract();
                if self.gun_phase < prev_phase && now.gun > 0.15 {
                    self.gun_tail = (self.gun_tail + 0.65).min(1.2);
                    self.gun_sub = 1.;
                }
                self.gun_tail *= 0.9965;
                self.gun_sub *= 0.991;

                // Sharp muzzle blast envelope + ballistic crack + sub-bass recoil punch.
                let shot = (1. - self.gun_phase * 2.1).max(0.);
                let crack = (self.filt[4] - self.filt[1]) * shot * shot * 1.45;
                let blast = self.filt[3] * shot * 1.25;
                let thump = (self.gun_phase * TAU).sin() * self.gun_sub * 0.55 * prof.gun_weight;
                let mech = (self.gun_phase * TAU * 3.0).sin() * shot * 0.14;

                let active = (crack + blast + thump) * now.gun * 0.62 * prof.gun_weight;
                let tail = self.filt[2] * self.gun_tail * 0.18;
                gun_world = active + tail;
                // Inside the cockpit you feel the breech vibration and sub-bass punch cleanly.
                gun_cockpit = (thump * 0.72 + mech + self.filt[0] * self.gun_sub * 1.6) * now.gun * 0.45 * now.inside;
                *echo_send += active * 0.24;
            }

            // --- 5. Cockpit Environment, Airframe Rattle, G-Suit Breathing, Heartbeat ---
            // Subtle cockpit avionics / environmental control system hum when inside.
            if now.inside > 0.02 && now.engine > 0.05 {
                self.ecs_phase = (self.ecs_phase + 400. / RATE).fract();
                let ecs = ((self.ecs_phase * TAU).sin() * 0.008 + (self.filt[4] - self.filt[2]) * 0.014)
                    * now.inside
                    * now.engine;
                cockpit_extra += ecs;
            }

            slide(&mut now.rough, goal.rough, 0.0008);
            if now.rough > 0.01 {
                self.rattle[0] += (noise - self.rattle[0]) * 0.006;
                self.rattle[1] = self.rattle[1] * 0.985 + if noise.abs() > 0.9985 { noise * 0.5 } else { 0. };
                self.rattle[2] = (self.rattle[2] + 210. / RATE).fract();
                let loose = self.rattle[1] * (self.rattle[2] * TAU).sin();
                cockpit_extra += (self.rattle[0] * 5.2 + loose * 0.38) * now.rough * 0.26;
            }

            // Anti-G straining maneuver (AGSM): rhythmic sharp inhale, hook-hold, forced exhale.
            slide(&mut now.strain, goal.strain, 0.00025);
            if now.strain > 0.02 {
                self.breath = (self.breath + (0.60 + 0.28 * now.strain) / RATE).fract();
                let bell = |from: f32, to: f32| {
                    let t = ((self.breath - from) / (to - from)).clamp(0., 1.);
                    (t * PI).sin()
                };
                let inhale = (self.filt[3] - self.filt[1]) * bell(0., 0.18) * 1.15;
                let exhale = self.filt[1] * bell(0.46, 0.84) * 3.1;
                cockpit_extra += (inhale + exhale) * now.strain * 0.40;
            }

            slide(&mut now.wound, goal.wound, 0.0002);
            if now.wound > 0.02 {
                self.heart = (self.heart + (1.25 + 0.52 * now.wound) / RATE).fract();
                let thump = |at: f32| {
                    let t = self.heart - at;
                    if t < 0. { 0. } else { (t * 320.).sin() * (-t * 24.).exp() }
                };
                cockpit_extra += (thump(0.) + thump(0.24) * 0.72) * now.wound * 0.72;
            }

            // --- 6. Nearby 3D Emitters (up to 4 jets/missiles with Doppler, Air Absorption & Crackle) ---
            let mut sides = [0.; 2];
            for k in 0..NEARS {
                let (from, to) = (&mut now.near[k], &goal.near[k]);
                slide(&mut from.loud, to.loud, 0.0007);
                slide(&mut from.pan, to.pan, 0.0005);
                slide(&mut from.rate, to.rate, 0.0007);
                slide(&mut from.open, to.open, 0.0008);
                slide(&mut from.boost, to.boost, 0.0008);
                from.missile = to.missile;
                if from.loud > 0.003 {
                    let rate = from.rate.clamp(0.35, 2.8) * slow_pitch;
                    self.others[k] += f64::from(rate);
                    let raw = if from.missile {
                        let rocket = looped(&self.wind, self.others[k]) * 0.85 + self.filt[3] * 0.65;
                        rocket * 1.1
                    } else {
                        self.other_whine[k] = (self.other_whine[k] + (1150. * rate) / RATE).fract();
                        let whine = (self.other_whine[k] * TAU).sin() * 0.06;
                        let roar = self.filt[2] * (1.2 + 1.5 * from.boost);
                        let crack = if from.boost > 0.2 {
                            (self.filt[4] - self.filt[2]) * self.crackle_env.min(1.) * 0.35 * from.boost
                        } else {
                            0.
                        };
                        looped(&self.engine, self.others[k]) * 0.78 + roar + whine + crack
                    };
                    self.other_lp[k] += (raw - self.other_lp[k]) * from.open.clamp(0.03, 1.);
                    let loud = self.other_lp[k] * from.loud;
                    let angle = (from.pan.clamp(-1., 1.) + 1.) * FRAC_PI_4;
                    sides[0] += loud * angle.cos() * SQRT_2;
                    sides[1] += loud * angle.sin() * SQRT_2;
                }
            }

            // --- 7. Fighter Avionics: Incoming Missile Alarm, RWR Lock, AIM-9 Sidewinder Seeker ---
            let mut beep = 0.;
            self.beep_time += 1. / RATE;
            if goal.alarm > 0. {
                // Urgent dual-tone band-limited warble accelerating as the missile closes.
                let period = 0.32 - 0.23 * goal.alarm;
                if self.beep_time > period {
                    self.beep_time = 0.;
                }
                let gate_len = period * 0.58;
                let env = if self.beep_time < gate_len {
                    // 3 ms soft edge eliminates harsh click artifacts.
                    (self.beep_time * 330.).min(1.) * ((gate_len - self.beep_time) * 330.).min(1.)
                } else {
                    0.
                };
                let alt = if self.beep_time < gate_len * 0.5 { 1120. } else { 1480. };
                self.beep_phase = (self.beep_phase + alt / RATE).fract();
                let tone = (self.beep_phase * TAU).sin() + (self.beep_phase * TAU * 3.).sin() * 0.18;
                beep = tone * env * 0.082;
            } else if goal.rwr > 0. {
                // Distinct TEWS/SPO radar-lock double chirp.
                let period = 0.50;
                if self.beep_time > period {
                    self.beep_time = 0.;
                }
                let on = self.beep_time < 0.062 || (0.105..0.167).contains(&self.beep_time);
                let env = if on { 1. } else { 0. };
                self.beep_phase = (self.beep_phase + 1640. / RATE).fract();
                self.beep_mod = (self.beep_mod + 34. / RATE).fract();
                let chirp = (self.beep_phase * TAU).sin() * (0.75 + 0.25 * (self.beep_mod * TAU).sin());
                beep = chirp * env * 0.056 * goal.rwr;
            } else if goal.lock > 0. {
                // Iconic AIM-9 Sidewinder IR seeker: warbling growl while acquiring, crisp harmonic lock tone.
                let full = goal.lock >= 1.;
                if full {
                    let base = if now.lock_good { 1760. } else { 1560. };
                    self.beep_phase = (self.beep_phase + base / RATE).fract();
                    self.beep_mod = (self.beep_mod + if now.lock_good { 14. } else { 6. } / RATE).fract();
                    let shimmer = 0.88 + 0.12 * (self.beep_mod * TAU).sin();
                    let tone = (self.beep_phase * TAU).sin() + (self.beep_phase * TAU * 2.).sin() * 0.18;
                    beep = tone * shimmer * 0.052;
                } else {
                    // Classic Sidewinder FM growl rising in urgency as lock builds.
                    let carrier = 420. + goal.lock * 460.;
                    let mod_hz = 28. + goal.lock * 38.;
                    self.beep_mod = (self.beep_mod + mod_hz / RATE).fract();
                    let fm = (self.beep_mod * TAU).sin() * (0.35 + 0.35 * goal.lock);
                    self.beep_phase = (self.beep_phase + (carrier * (1. + fm * 0.25)) / RATE).fract();
                    let growl = (self.beep_phase * TAU).sin() + (self.beep_phase * TAU * 2.).sin() * 0.22;
                    beep = growl * (0.032 + 0.018 * goal.lock);
                }
            }

            w_frame[0] += eng_l + aero + gun_world + sides[0];
            w_frame[1] += eng_r + aero + gun_world + sides[1];
            c_frame[0] += cockpit_extra + gun_cockpit + beep;
            c_frame[1] += cockpit_extra + gun_cockpit + beep;
        }
    }
}

const MUSIC: &[u8] = include_bytes!("../../assets/sound/music.ogg");

/// Decodes a little at a time and loops seamlessly.
struct Music {
    reader: Option<OggStreamReader<Cursor<&'static [u8]>>>,
    waiting: Vec<i16>,
    used: usize,
    gain: f32,
}

impl Music {
    fn mix(&mut self, goal: f32, out: &mut [f32]) {
        if goal <= 0. && self.gain < 0.001 {
            return;
        }
        for sample in out {
            let mut tries = 0;
            while self.used >= self.waiting.len() && tries < 4 {
                tries += 1;
                self.used = 0;
                let packet = self.reader.as_mut().and_then(|r| r.read_dec_packet_itl().ok().flatten());
                self.waiting = packet.unwrap_or_else(|| {
                    self.reader = OggStreamReader::new(Cursor::new(MUSIC)).ok();
                    Vec::new()
                });
            }
            self.gain += (goal - self.gain) * 0.00003;
            let next = self.waiting.get(self.used).copied().unwrap_or(0);
            *sample += f32::from(next) / 32_768. * self.gain;
            self.used += 1;
        }
    }
}

/// 4-tap Hadamard feedback delay network for natural stereo mountain/valley reflections.
struct CanyonReverb {
    lines: [Vec<f32>; 4],
    pos: [usize; 4],
    lp: [f32; 4],
}

impl CanyonReverb {
    fn new() -> Self {
        Self {
            lines: [vec![0.; TAPS[0]], vec![0.; TAPS[1]], vec![0.; TAPS[2]], vec![0.; TAPS[3]]],
            pos: [0; 4],
            lp: [0.; 4],
        }
    }

    fn process(&mut self, input: f32, amount: f32) -> [f32; 2] {
        for i in 0..4 {
            let delayed = self.lines[i][self.pos[i]];
            // Atmospheric high-frequency damping on each mountain bounce.
            self.lp[i] += (delayed - self.lp[i]) * (0.14 - i as f32 * 0.015);
        }
        let r = self.lp;
        // Orthogonal Hadamard mixing matrix keeps energy balanced across all 4 taps.
        let fb = 0.28 + amount.clamp(0., 1.) * 0.20;
        let m = [
            (r[0] + r[1] + r[2] + r[3]) * 0.5,
            (r[0] - r[1] + r[2] - r[3]) * 0.5,
            (r[0] + r[1] - r[2] - r[3]) * 0.5,
            (r[0] - r[1] - r[2] + r[3]) * 0.5,
        ];
        let in_scale = [0.65, 0.55, 0.45, 0.40];
        for i in 0..4 {
            self.lines[i][self.pos[i]] = input * in_scale[i] + m[i] * fb;
            self.pos[i] = (self.pos[i] + 1) % TAPS[i];
        }
        let wet = 0.28 + amount.clamp(0., 1.) * 0.42;
        [(r[0] * 0.55 + r[2] * 0.45 - r[3] * 0.25) * wet, (r[1] * 0.55 + r[3] * 0.45 - r[2] * 0.25) * wet]
    }
}

pub struct Desk {
    knobs: Rc<Cell<Knobs>>,
    inbox: Rc<RefCell<Vec<Voice>>>,
    playing: Vec<Voice>,
    machine: Machine,
    music: Music,
    reverb: CanyonReverb,
    /// Canopy low-pass filter state for exterior world sound when inside cockpit.
    canopy: [f32; 2],
    /// After a bang everything is dull, and the ears ring.
    deaf: f32,
    dull: [f32; 2],
    ring: f32,
    /// Aviation radio bandpass filter state (HP + LP) for radio voices.
    radio_hp: f32,
    radio_lp: f32,
    /// The world steps back while somebody speaks.
    quiet: f32,
    /// Master bus peak-follower limiter envelope.
    limiter_env: f32,
    volume: f32,
}

impl Desk {
    pub fn new(knobs: Rc<Cell<Knobs>>, inbox: Rc<RefCell<Vec<Voice>>>, engine: Clip, wind: Clip) -> Self {
        Self {
            knobs,
            inbox,
            playing: Vec::new(),
            machine: Machine::new(engine, wind),
            music: Music { reader: None, waiting: Vec::new(), used: 0, gain: 0. },
            reverb: CanyonReverb::new(),
            canopy: [0.; 2],
            deaf: 0.,
            dull: [0.; 2],
            ring: 0.,
            radio_hp: 0.,
            radio_lp: 0.,
            quiet: 0.76,
            limiter_env: 0.,
            volume: 0.,
        }
    }
}

impl Source for Desk {
    fn mix(&mut self, out: &mut [f32]) -> bool {
        let goal = self.knobs.get();
        for voice in self.inbox.borrow_mut().drain(..) {
            if voice.speech {
                self.playing.retain(|v| !v.speech);
            }
            if self.playing.len() < MOST || voice.speech {
                self.playing.push(voice);
            }
        }

        let frames = out.len() / 2;
        let mut world = vec![0.; out.len()];
        let mut cockpit = vec![0.; out.len()];
        let mut sent = vec![0.; frames];

        self.machine.mix(&goal, &mut world, &mut cockpit, &mut sent);

        let pitch_scale = 1. - self.machine.now.slowmo * 0.45;
        self.playing.retain_mut(|v| {
            if v.speech {
                true
            } else if v.dry {
                v.mix(&mut cockpit, &mut sent, 1.)
            } else {
                v.mix(&mut world, &mut sent, pitch_scale)
            }
        });

        let speaking = self.playing.iter().any(|v| v.speech);
        let inside = self.machine.now.inside;
        // Canopy low-pass cutoff (~1.4 kHz when closed, fully open outside).
        let canopy_open = 1. - inside * 0.82;
        let slowmo_muffle = 1. - self.machine.now.slowmo * 0.62;
        let world_open = (canopy_open * slowmo_muffle).clamp(0.08, 1.);

        for (((out_f, w_f), c_f), &s) in out
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(world.as_chunks::<2>().0.iter())
            .zip(cockpit.as_chunks::<2>().0.iter())
            .zip(sent.iter())
        {
            let rev = self.reverb.process(s, goal.reverb);
            let wl = w_f[0] + rev[0];
            let wr = w_f[1] + rev[1];

            // Canopy occlusion warms & muffles exterior world audio while leaving cockpit dry.
            self.canopy[0] += (wl - self.canopy[0]) * world_open;
            self.canopy[1] += (wr - self.canopy[1]) * world_open;
            let world_l = wl * (1. - inside) + self.canopy[0] * inside * 0.78;
            let world_r = wr * (1. - inside) + self.canopy[1] * inside * 0.78;

            let combined = [world_l + c_f[0], world_r + c_f[1]];

            self.quiet += (if speaking { 0.42 } else { 0.78 } - self.quiet) * 0.00045;
            self.deaf += (goal.deaf - self.deaf) * if goal.deaf > self.deaf { 0.01 } else { 0.0002 };
            let deaf_open = (1. - self.deaf * 1.02).max(0.).powi(2) * 0.985 + 0.015;
            for ch in 0..2 {
                self.dull[ch] += (combined[ch] * self.quiet - self.dull[ch]) * deaf_open;
                out_f[ch] += self.dull[ch] * (1. + self.deaf * 0.65);
            }

            // Post-blast tinnitus ring.
            self.ring = (self.ring + 3950. / RATE).fract();
            let ring = (self.ring * TAU).sin() * (self.deaf - 0.25).max(0.).powi(2) * 0.048;
            out_f[0] += ring;
            out_f[1] += ring * 0.82;
        }

        // Speech bus: aviation VHF bandpass for radio voices, crisp intercom for Betty.
        let mut speech_radio = vec![0.; out.len()];
        let mut speech_betty = vec![0.; out.len()];
        let mut dummy_echo = vec![0.; frames];
        self.playing.retain_mut(|v| {
            if !v.speech {
                true
            } else if v.radio {
                v.mix(&mut speech_radio, &mut dummy_echo, 1.)
            } else {
                v.mix(&mut speech_betty, &mut dummy_echo, 1.)
            }
        });

        for ((out_f, r_f), b_f) in out
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(speech_radio.as_chunks::<2>().0.iter())
            .zip(speech_betty.as_chunks::<2>().0.iter())
        {
            // Radio voice: 350 Hz high-pass + 3.2 kHz low-pass + warm headset saturation.
            let r_mono = (r_f[0] + r_f[1]) * 0.5;
            self.radio_hp += (r_mono - self.radio_hp) * 0.045;
            let hp = r_mono - self.radio_hp;
            self.radio_lp += (hp - self.radio_lp) * 0.34;
            let r_proc = (self.radio_lp * 3.4).tanh() * 0.54;

            // Betty cockpit intercom: clearer, fuller bandwidth with mild compression.
            let b_l = (b_f[0] * 2.4).tanh() * 0.52;
            let b_r = (b_f[1] * 2.4).tanh() * 0.52;

            out_f[0] += r_proc + b_l;
            out_f[1] += r_proc + b_r;
        }

        self.music.mix(goal.music * self.quiet, out);

        // Master bus peak-follower soft limiter + volume control: prevents harsh clipping under
        // massive overlapping combat audio while keeping full punch and dynamic clarity.
        for frame in out.as_chunks_mut::<2>().0 {
            self.volume += (goal.volume - self.volume) * 0.001;
            let l = frame[0] * self.volume;
            let r = frame[1] * self.volume;
            let peak = l.abs().max(r.abs());
            let coeff = if peak > self.limiter_env { 0.08 } else { 0.00018 };
            self.limiter_env += (peak - self.limiter_env) * coeff;
            let gain = if self.limiter_env > 0.78 { 0.78 / self.limiter_env } else { 1. };
            // Gentle tanh safety ceiling ensures output stays strictly within (-1, 1).
            frame[0] = (l * gain * 1.05).tanh() * 0.96;
            frame[1] = (r * gain * 1.05).tanh() * 0.96;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_at_once_stays_whole() {
        let tone = Clip::new((0..RATE as usize).map(|i| (i as f32 * 0.05).sin() * 0.5).collect());
        let near = Near { loud: 1., pan: -0.5, rate: 1.4, open: 0.8, boost: 1., missile: false };
        let all = Knobs {
            power: 1.8,
            engine: 1.,
            wind: 0.6,
            gun: 1.,
            music: 0.4,
            alarm: 0.6,
            rwr: 0.,
            lock: 0.,
            lock_good: false,
            rough: 1.,
            strain: 1.,
            wound: 1.,
            deaf: 0.7,
            volume: 1.,
            inside: 0.5,
            ride: 0.,
            slowmo: 0.,
            reverb: 0.8,
            brake: 0.7,
            high_g: 0.9,
            stall: 0.5,
            mach_near: 0.8,
            sputter: 0.4,
            rain: 0.8,
            ground_rush: 0.6,
            profile: EngineProfile { twin: 1., pitch: 0.9, bass: 1.2, gun_rate: 48., gun_weight: 1.2 },
            near: [near; NEARS],
        };
        let knobs = Rc::new(Cell::new(all));
        let inbox = Rc::new(RefCell::new(Vec::new()));
        let mut desk = Desk::new(Rc::clone(&knobs), Rc::clone(&inbox), tone.clone(), tone.clone());
        for i in 0..60 {
            inbox.borrow_mut().push(Voice { echo: 0.5, wait: i * 900, open: 0.2, ..Voice::new(&tone, 0.4, 0.3) });
        }
        inbox.borrow_mut().push(Voice { speech: true, radio: true, ..Voice::new(&tone, 0.8, 0.) });
        let mut run = |blocks: usize| {
            let mut loudest = 0_f32;
            for _ in 0..blocks {
                let mut out = [0.; 960];
                assert!(desk.mix(&mut out));
                assert!(out.iter().all(|s| s.is_finite()));
                loudest = out.iter().fold(loudest, |a, b| a.max(b.abs()));
            }
            loudest
        };
        let peak = run(600);
        assert!(peak > 0.2 && peak < 1., "peak {peak}");
        // Once all is quiet, the canyon reverb dies away cleanly.
        knobs.set(Knobs { volume: 1., ..Knobs::default() });
        run(3000);
        let rest = run(10);
        assert!(rest < 0.02, "{rest}");
    }

    #[test]
    fn cockpit_canopy_warms_exterior_highs_while_keeping_dry_cues_crisp() {
        // High-frequency 6 kHz tone.
        let hi = Clip::new((0..4800).map(|i| (i as f32 / RATE * 6000. * TAU).sin() * 0.5).collect());
        let measure = |inside: f32, dry: bool| {
            let knobs = Rc::new(Cell::new(Knobs { volume: 1., inside, ..Knobs::default() }));
            let inbox = Rc::new(RefCell::new(Vec::new()));
            let mut desk = Desk::new(Rc::clone(&knobs), Rc::clone(&inbox), Clip::new(vec![]), Clip::new(vec![]));
            // Let inside smoothing settle.
            let mut settle = [0.; 960];
            for _ in 0..20 {
                desk.mix(&mut settle);
            }
            inbox.borrow_mut().push(Voice { dry, ..Voice::new(&hi, 0.6, 0.) });
            let mut out = vec![0.; 9600];
            desk.mix(&mut out);
            (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt()
        };
        let ext_world = measure(0., false);
        let int_world = measure(1., false);
        let int_dry = measure(1., true);
        assert!(int_world < ext_world * 0.55, "canopy should attenuate highs: ext={ext_world} int={int_world}");
        assert!(int_dry > int_world * 1.8, "dry cockpit cue should stay crisp: dry={int_dry} world={int_world}");
    }
}
