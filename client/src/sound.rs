//! What it sounds like. Recordings where there are good ones, and noise and tones from here for
//! guns, warnings and the roar of the engines.

use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::rc::Rc;

use dogfight_rules::Random;
use glam::Vec3;
use lewton::inside_ogg::OggStreamReader;
use mumina_arcade_sdk::Wake;
use mumina_arcade_sdk::sound::{Clip, Mixer};

use crate::desk::{Desk, Knobs, Near, RATE, Voice};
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
    /// The screens lose the picture for a moment.
    Static,
    /// Felt more than heard.
    Deep,
    Sonic,
}

impl Cue {
    /// How much of it comes back from the mountains.
    fn echo(self) -> f32 {
        match self {
            Self::Boom | Self::Crack | Self::Far => 0.55,
            Self::Launch => 0.25,
            Self::Sonic => 0.30,
            _ => 0.,
        }
    }
}

/// What somebody says. The first ones are the plane, the others the radio.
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
    clips: [Clip; 14],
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
        let mut dice = Random(77);
        let mut soft = 0.;
        let flare = made(0.5, |t| {
            soft += (dice.both() - soft) * 0.3;
            soft * (1. - t * 2.).max(0.).powi(2) * (t * 90.).min(1.) * 1.2
        });
        let tone = |t: f32, hz: f32| (t * hz * std::f32::consts::TAU).sin();
        let kill = made(0.42, |t| {
            let hz = if t < 0.1 { 880. } else { 1318.5 };
            (tone(t, hz) + tone(t, hz * 2.) * 0.3) * (1. - t / 0.42).powi(2) * 0.26
        });
        let tick = made(0.06, |t| tone(t, 1500.) * (1. - t / 0.06).powi(3) * 0.2);
        let mut low = 0.;
        let hurt = made(0.3, |t| {
            low += (dice.both() - low) * 0.12;
            (low * 2.6 + tone(t, 70.) * 0.6) * (1. - t / 0.3).powi(3)
        });
        let mut band = (0., 0.);
        let whoosh = made(0.95, |t| {
            // A bell of noise that falls in pitch on the way past.
            let open = 0.42 - 0.34 * (t / 0.95);
            band.0 += (dice.both() - band.0) * open;
            band.1 += (band.0 - band.1) * 0.045;
            let bell = (-((t - 0.30) / if t < 0.30 { 0.10 } else { 0.22 }).powi(2)).exp();
            (band.0 - band.1) * bell * 1.5 + tone(t, 74. - t * 30.) * bell * 0.35
        });
        let mut click = 0.;
        let thud = made(0.32, |t| {
            click += (dice.both() - click) * 0.25;
            let ring = tone(t, 410.) * 0.18 + tone(t, 1130.) * 0.10;
            (click * 1.4 + ring) * (1. - t / 0.32).powi(6) + tone(t, 92. - t * 110.) * (1. - t / 0.32).powi(2) * 0.8
        });
        let mut held = 0.;
        let noise = made(0.4, |t| {
            if ((t * RATE) as u32).is_multiple_of(9) {
                held = dice.both();
            }
            let gate = f32::from(u8::from((t * 47.).sin() * (t * 129.).sin() > -0.25));
            held * gate * (1. - t / 0.4) * 0.35
        });
        let deep = made(1.5, |t| {
            let phase = 27. * t + 38. * (1. - (-t * 5.).exp()) / 5.;
            (phase * std::f32::consts::TAU).sin() * (1. - t / 1.5).powi(2) * (t * 60.).min(1.) * 0.95
        });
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
                flare,
                kill,
                tick,
                hurt,
                whoosh,
                thud,
                noise,
                deep,
                sonic_boom(),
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
        self.send(Voice { echo: cue.echo() * 0.5, ..Voice::new(&self.clips[cue as usize], gain, pan) });
    }

    /// A round that misses.
    pub fn whiz(&mut self, gain: f32, pan: f32) {
        self.send(Voice { rate: 3.4, ..Voice::new(&self.clips[Cue::Whoosh as usize], gain, pan) });
    }

    /// From a place in the world: later, softer and duller the further away it is.
    pub fn play_at(&mut self, cue: Cue, gain: f32, at: Vec3, view: &View) {
        let near = at - view.eye;
        let far = near.length();
        let loud = gain / (1. + (far / 260.).powf(1.25));
        if loud > 0.012 {
            let pan = near.dot(view.right()) / far.max(1.) * 0.8;
            self.send(Voice {
                wait: (far / 343. * RATE).min(RATE * 6.) as usize,
                open: (1.15 / (1. + far / 420.)).clamp(0.035, 1.),
                echo: cue.echo(),
                // No two of them are the same.
                rate: 0.92 + (at.x * 0.37 + at.z * 0.11).fract().abs() * 0.16,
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
        self.send(Voice { speech: true, ..Voice::new(word, 0.85, 0.) });
    }

    pub fn engine(&mut self, power: f32, loud: f32, wind: f32) {
        self.change(|k| (k.power, k.engine, k.wind) = (power, loud, wind));
    }

    pub fn gun(&mut self, loud: f32) {
        self.change(|k| k.gun = loud);
    }

    pub fn warn(&mut self, alarm: f32, rwr: f32, lock: f32) {
        self.change(|k| (k.alarm, k.rwr, k.lock) = (alarm, rwr, lock));
    }

    /// How the pilot feels: shaken, pressed into the seat, wounded, and deafened, each from 0 to 1.
    pub fn body(&mut self, rough: f32, strain: f32, wound: f32, deaf: f32) {
        self.change(|k| (k.rough, k.strain, k.wound, k.deaf) = (rough, strain, wound, deaf));
    }

    /// The nearest other plane and the nearest missile.
    pub fn near(&mut self, near: [Near; 2]) {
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
            assert!(rms(&after[start..start + 18 * ms]) > engine * 2.);
        }
        assert!(rms(&after[1000 * ms..]) < engine * 1.25);
    }

    #[test]
    fn every_clip_makes_a_sound_and_none_is_broken() {
        let sounds = Sounds::new();
        for clip in sounds.clips.iter().chain(&sounds.words) {
            let loudest = clip.samples().iter().fold(0_f32, |a, b| a.max(b.abs()));
            assert!(loudest > 0.05 && loudest <= 1.6, "{loudest}");
            assert!(clip.samples().iter().all(|s| s.is_finite()));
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
