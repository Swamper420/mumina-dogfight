//! Mixes everything: what goes on all the time, what happens once, the voices and the music, and
//! what the ears of the pilot make of it.

use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::rc::Rc;

use dogfight_rules::Random;
use lewton::inside_ogg::OggStreamReader;
use mumina_arcade_sdk::sound::{Clip, Source};

pub const RATE: f32 = 48_000.;
/// So many sounds at once.
const MOST: usize = 40;
/// Frames until the first echo.
const ECHO: usize = 21_000;

/// One sound that plays once.
pub struct Voice {
    pub clip: Clip,
    pub at: f32,
    pub rate: f32,
    /// Frames until it arrives.
    pub wait: usize,
    pub left: f32,
    pub right: f32,
    /// How much of the high sounds is left, up to 1.
    pub open: f32,
    pub dull: f32,
    pub echo: f32,
    pub speech: bool,
}

impl Voice {
    pub fn new(clip: &Clip, gain: f32, pan: f32) -> Self {
        let pan = pan.clamp(-1., 1.);
        Self {
            clip: clip.clone(),
            at: 0.,
            rate: 1.,
            wait: 0,
            left: gain * (1. - pan.max(0.)),
            right: gain * (1. + pan.min(0.)),
            open: 1.,
            dull: 0.,
            echo: 0.,
            speech: false,
        }
    }

    fn mix(&mut self, out: &mut [f32], echo: &mut [f32]) -> bool {
        let samples = self.clip.samples();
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
            self.dull += (sample + (next - sample) * self.at.fract() - self.dull) * self.open;
            self.at += self.rate;
            frame[0] += self.dull * self.left;
            frame[1] += self.dull * self.right;
            *echo += self.dull * (self.left + self.right) * 0.5 * self.echo;
        }
        true
    }
}

/// Something else that flies nearby.
#[derive(Clone, Copy, Default)]
pub struct Near {
    pub loud: f32,
    pub pan: f32,
    /// Higher when it comes closer.
    pub rate: f32,
}

/// Sounds that go on and only change.
#[derive(Clone, Copy, Default)]
pub struct Knobs {
    /// Of our own engine, from 0 to 2.
    pub power: f32,
    /// From 0 to 1.
    pub engine: f32,
    pub wind: f32,
    pub gun: f32,
    pub music: f32,
    /// Of a missile that gets closer, from 0 to 1.
    pub alarm: f32,
    /// Pre-launch RWR radar lock warning, from 0 to 1.
    pub rwr: f32,
    /// How far the lock is, from 0 to 1.
    pub lock: f32,
    pub rough: f32,
    pub strain: f32,
    pub wound: f32,
    pub deaf: f32,
    /// Of everything, from 0 to 1.
    pub volume: f32,
    pub near: [Near; 2],
}

struct Machine {
    now: Knobs,
    engine: Clip,
    wind: Clip,
    at: f64,
    dice: Random,
    whine: f32,
    low: [f32; 3],
    gun_phase: f32,
    beep_phase: f32,
    beep_time: f32,
    others: [f64; 2],
    breath: f32,
    heart: f32,
    rattle: [f32; 3],
}

fn looped(clip: &Clip, at: f64) -> f32 {
    // The ends overlap for a moment, so nothing clicks.
    let samples = clip.samples();
    let fade = 9_600;
    if samples.len() < fade * 3 {
        return 0.;
    }
    let long = (samples.len() - fade) as f64;
    let at = at % long;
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
            dice: Random(4242),
            whine: 0.,
            low: [0.; 3],
            gun_phase: 0.,
            beep_phase: 0.,
            beep_time: 0.,
            others: [0.; 2],
            breath: 0.,
            heart: 0.,
            rattle: [0.; 3],
        }
    }

    fn mix(&mut self, goal: &Knobs, out: &mut [f32]) {
        let now = &mut self.now;
        for frame in out.as_chunks_mut::<2>().0 {
            let slide = |a: &mut f32, b: f32, k: f32| *a += (b - *a) * k;
            slide(&mut now.power, goal.power, 0.0001);
            slide(&mut now.engine, goal.engine, 0.0004);
            slide(&mut now.wind, goal.wind, 0.0002);
            let quick = if goal.gun > now.gun { 0.02 } else { 0.002 };
            slide(&mut now.gun, goal.gun, quick);
            let noise = self.dice.both();
            self.low[0] += (noise - self.low[0]) * (0.02 + 0.05 * now.power);
            self.low[1] += (self.low[0] - self.low[1]) * 0.12;
            self.low[2] += (noise - self.low[2]) * 0.35;
            self.at += f64::from(0.8 + now.power * 0.5);
            let boost = (now.power - 1.).max(0.);
            self.whine = (self.whine + (900. + now.power * 1300.) / RATE).fract();
            let whine = (self.whine * std::f32::consts::TAU).sin() * 0.018 * (1. - boost * 0.6);
            let mut sound =
                looped(&self.engine, self.at) * (0.28 + 0.28 * now.power) + self.low[1] * (0.55 + 1.9 * boost) + whine;
            sound *= now.engine;
            sound += looped(&self.wind, self.at) * now.wind;
            if now.gun > 0.001 {
                // A hundred shots each second melt into one growl.
                self.gun_phase = (self.gun_phase + 92. / RATE).fract();
                let shot = (1. - self.gun_phase * 1.7).max(0.);
                let growl = (self.gun_phase * std::f32::consts::TAU).sin() * 0.35;
                sound += (self.low[2] * shot * shot * 1.5 + growl) * now.gun * 0.62;
            }
            // Everything loose in the cockpit.
            slide(&mut now.rough, goal.rough, 0.0008);
            if now.rough > 0.01 {
                self.rattle[0] += (noise - self.rattle[0]) * 0.006;
                self.rattle[1] = self.rattle[1] * 0.985 + if noise.abs() > 0.9985 { noise * 0.5 } else { 0. };
                self.rattle[2] = (self.rattle[2] + 210. / RATE).fract();
                let loose = self.rattle[1] * (self.rattle[2] * std::f32::consts::TAU).sin();
                sound += (self.rattle[0] * 7.5 + loose * 0.55) * now.rough * 0.36;
            }
            // Short breaths against the force: in, hold, out.
            slide(&mut now.strain, goal.strain, 0.0002);
            if now.strain > 0.02 {
                self.breath = (self.breath + (0.62 + 0.25 * now.strain) / RATE).fract();
                let bell = |from: f32, to: f32| {
                    let t = ((self.breath - from) / (to - from)).clamp(0., 1.);
                    (t * std::f32::consts::PI).sin()
                };
                let air = (self.low[2] - self.low[0]) * bell(0., 0.20) * 1.1 + self.low[0] * bell(0.46, 0.86) * 3.2;
                sound += air * now.strain * 0.42;
            }
            slide(&mut now.wound, goal.wound, 0.0002);
            if now.wound > 0.02 {
                self.heart = (self.heart + (1.25 + 0.5 * now.wound) / RATE).fract();
                let thump = |at: f32| {
                    let t = self.heart - at;
                    if t < 0. { 0. } else { (t * 330.).sin() * (-t * 24.).exp() }
                };
                sound += (thump(0.) + thump(0.25) * 0.7) * now.wound * 0.75;
            }
            let mut sides = [0.; 2];
            for (k, clip) in [&self.engine, &self.wind].into_iter().enumerate() {
                let (from, to) = (&mut now.near[k], &goal.near[k]);
                slide(&mut from.loud, to.loud, 0.0006);
                slide(&mut from.pan, to.pan, 0.0004);
                slide(&mut from.rate, to.rate, 0.0006);
                if from.loud > 0.003 {
                    self.others[k] += f64::from(from.rate.clamp(0.3, 3.));
                    let roar = if k == 0 { self.low[1] * 1.6 } else { self.low[2] * 0.5 };
                    let loud = (looped(clip, self.others[k]) * 0.8 + roar) * from.loud;
                    sides[0] += loud * (1. - from.pan.max(0.));
                    sides[1] += loud * (1. + from.pan.min(0.));
                }
            }
            let mut beep = 0.;
            self.beep_time += 1. / RATE;
            if goal.alarm > 0. {
                // Faster as it gets closer.
                let long = 0.34 - 0.25 * goal.alarm;
                if self.beep_time > long {
                    self.beep_time = 0.;
                }
                let on = f32::from(u8::from(self.beep_time < long * 0.55));
                self.beep_phase = (self.beep_phase + 1180. / RATE).fract();
                beep = (if self.beep_phase < 0.5 { 1. } else { -1. }) * on * 0.075;
            } else if goal.rwr > 0. {
                // Distinct RWR radar-lock double chirp before a missile is even fired.
                let long = 0.52;
                if self.beep_time > long {
                    self.beep_time = 0.;
                }
                let on = f32::from(u8::from(self.beep_time < 0.065 || (0.115..0.18).contains(&self.beep_time)));
                self.beep_phase = (self.beep_phase + 1680. / RATE).fract();
                beep = (self.beep_phase * std::f32::consts::TAU).sin() * on * 0.055 * goal.rwr;
            } else if goal.lock > 0. {
                let full = goal.lock >= 1.;
                let long = 0.17;
                if self.beep_time > long {
                    self.beep_time = 0.;
                }
                let on = f32::from(u8::from(full || self.beep_time < 0.06));
                self.beep_phase = (self.beep_phase + if full { 1850. } else { 1400. } / RATE).fract();
                beep = (self.beep_phase * std::f32::consts::TAU).sin() * on * 0.055;
            }
            sound += beep;
            frame[0] += sound + sides[0];
            frame[1] += sound + sides[1];
        }
    }
}

const MUSIC: &[u8] = include_bytes!("../../assets/sound/music.ogg");

/// Decodes a little at a time and starts over at the end.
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

pub struct Desk {
    knobs: Rc<Cell<Knobs>>,
    inbox: Rc<RefCell<Vec<Voice>>>,
    playing: Vec<Voice>,
    machine: Machine,
    music: Music,
    /// What still comes back from the mountains, as a ring.
    echo: Vec<f32>,
    echo_at: usize,
    echo_low: f32,
    /// After a bang everything is dull, and the ears ring.
    deaf: f32,
    dull: [f32; 2],
    ring: f32,
    /// The world steps back while somebody speaks.
    quiet: f32,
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
            echo: vec![0.; ECHO],
            echo_at: 0,
            echo_low: 0.,
            deaf: 0.,
            dull: [0.; 2],
            ring: 0.,
            quiet: 0.76,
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
        self.machine.mix(&goal, out);
        let frames = out.len() / 2;
        let mut sent = vec![0.; frames];
        self.playing.retain_mut(|v| v.speech || v.mix(out, &mut sent));

        let speaking = self.playing.iter().any(|v| v.speech);
        for (frame, sent) in out.as_chunks_mut::<2>().0.iter_mut().zip(&sent) {
            // Two echoes, the later one on the other side.
            let early = self.echo[(self.echo_at + ECHO * 5 / 9) % ECHO];
            let late = self.echo[self.echo_at];
            self.echo_low += (late - self.echo_low) * 0.11;
            self.echo[self.echo_at] = sent + self.echo_low * 0.42;
            self.echo_at = (self.echo_at + 1) % ECHO;
            frame[0] += early * 0.22 + self.echo_low * 0.55;
            frame[1] += early * 0.10 + self.echo_low * 0.75;

            self.quiet += (if speaking { 0.40 } else { 0.76 } - self.quiet) * 0.0004;
            self.deaf += (goal.deaf - self.deaf) * if goal.deaf > self.deaf { 0.01 } else { 0.0002 };
            let open = (1. - self.deaf * 1.02).max(0.0).powi(2) * 0.985 + 0.015;
            for (side, dull) in frame.iter_mut().zip(&mut self.dull) {
                *dull += (*side * self.quiet - *dull) * open;
                *side = *dull * (1. + self.deaf * 0.7);
            }
            self.ring = (self.ring + 3950. / RATE).fract();
            let ring = (self.ring * std::f32::consts::TAU).sin() * (self.deaf - 0.25).max(0.).powi(2) * 0.05;
            frame[0] += ring;
            frame[1] += ring * 0.8;
        }
        let mut speech = vec![0.; out.len()];
        self.playing.retain_mut(|v| !v.speech || v.mix(&mut speech, &mut sent));
        for (sample, voice) in out.iter_mut().zip(speech) {
            // Even and a little rough, as headsets sound, so that it gets through the noise.
            *sample += (voice * 2.8).tanh() * 0.52;
        }
        self.music.mix(goal.music * self.quiet, out);
        for frame in out.as_chunks_mut::<2>().0 {
            self.volume += (goal.volume - self.volume) * 0.001;
            frame.iter_mut().for_each(|side| *side *= self.volume);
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
        let near = Near { loud: 1., pan: -0.5, rate: 1.4 };
        let all = Knobs {
            power: 1.6,
            engine: 1.,
            wind: 0.6,
            gun: 1.,
            music: 0.4,
            alarm: 0.6,
            rwr: 0.,
            lock: 0.,
            rough: 1.,
            strain: 1.,
            wound: 1.,
            deaf: 0.7,
            volume: 1.,
            near: [near; 2],
        };
        let knobs = Rc::new(Cell::new(all));
        let inbox = Rc::new(RefCell::new(Vec::new()));
        let mut desk = Desk::new(Rc::clone(&knobs), Rc::clone(&inbox), tone.clone(), tone.clone());
        for i in 0..60 {
            inbox.borrow_mut().push(Voice { echo: 0.5, wait: i * 900, open: 0.2, ..Voice::new(&tone, 0.4, 0.3) });
        }
        inbox.borrow_mut().push(Voice { speech: true, ..Voice::new(&tone, 0.8, 0.) });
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
        assert!(run(600) > 0.2);
        // Once all is quiet, the echoes die away.
        knobs.set(Knobs { volume: 1., ..Knobs::default() });
        run(3000);
        let rest = run(10);
        assert!(rest < 0.02, "{rest}");
    }
}
