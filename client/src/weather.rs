//! What comes out of the sky: snow, rain, lightning and thunder. And the lamps on runways, ships and
//! towers that show the way when it is dark.

use dogfight_rules::land::Land;
use dogfight_rules::message::{Sky, WeatherKind};
use dogfight_rules::{Random, smooth};
use glam::{Quat, Vec3, Vec4, vec3};

use crate::effects::{GLOW, LINE};
use crate::game::Game;
use crate::gfx::{Beam, Dot, View};
use crate::sound::Cue;

/// Metres of precipitation around the eye.
const AROUND: f32 = 48.;
/// Drops never fall out of blue air.
const CLOUDS: f32 = 1750.;
/// Seconds that a stroke of lightning shows.
const STROKE: f32 = 0.7;

struct Bolt {
    /// From where to where, and half the width.
    lines: Vec<(Vec3, Vec3, f32)>,
    top: Vec3,
    age: f32,
}

pub struct Weather {
    dice: Random,
    /// Seconds until the next lightning.
    wait: f32,
    bolt: Option<Bolt>,
    /// Where the eye was, and how it moves.
    eye: Vec3,
    velocity: Vec3,
}

impl Weather {
    pub fn new() -> Self {
        Self { dice: Random(0x57A6_33F1_0DDB), wait: 2., bolt: None, eye: Vec3::ZERO, velocity: Vec3::ZERO }
    }

    /// Two strokes behind each other. More would flicker too much for some eyes.
    fn light(&self) -> f32 {
        self.bolt.as_ref().map_or(0., |bolt| {
            let second = if bolt.age > 0.17 { 0.7 * (-(bolt.age - 0.17) * 9.).exp() } else { 0. };
            ((-bolt.age * 13.).exp() + second) * smooth(STROKE, STROKE * 0.6, bolt.age)
        })
    }

    /// Lightning strikes somewhere ahead of the eye.
    fn strike(&mut self, view: &View, land: &Land) -> Vec3 {
        let dice = &mut self.dice;
        let way = Quat::from_rotation_y(dice.both() * 0.85) * view.forward.with_y(0.).normalize_or(Vec3::X);
        let far = 2300. + dice.roll() * 4200.;
        let below = view.eye + way * far;
        let foot = below.with_y(land.surface(below));
        let top = vec3(below.x + dice.both() * 500., CLOUDS + 150., below.z + dice.both() * 500.);
        let mut lines = Vec::new();
        fork(dice, top, foot, 2.9, &mut lines);
        self.bolt = Some(Bolt { lines, top, age: 0. });
        foot.lerp(top, 0.3)
    }

    fn step(&mut self, view: &View, seconds: f32) {
        if seconds > 0. {
            let velocity = (view.eye - self.eye) / seconds;
            // The camera jumped.
            let velocity = if velocity.length() > 900. { Vec3::ZERO } else { velocity };
            self.velocity += (velocity - self.velocity) * (1. - (-9. * seconds).exp());
        }
        self.eye = view.eye;
        if let Some(bolt) = &mut self.bolt {
            bolt.age += seconds;
        }
        self.bolt.take_if(|bolt| bolt.age > STROKE);
    }

    /// Everything of this moment. `light` is how bright lightning is.
    pub fn paint(&self, sky: Sky, seconds: f32, beams: &mut Vec<Beam>, dots: &mut Vec<Dot>) {
        let storm = sky.weather == WeatherKind::Storm;
        let snow = sky.snow();
        if !storm && !snow {
            return;
        }
        let light = self.light();
        if let Some(bolt) = &self.bolt {
            let color = Vec4::new(30., 36., 58., 0.) * light;
            for (a, b, wide) in &bolt.lines {
                let color = (color * (wide / 2.9).min(1.)).to_array();
                let more = [LINE, 0., 0., 0.];
                beams.push(Beam { a: a.extend(*wide), b: b.extend(*wide), color_a: color, color_b: color, more });
                // The air around it glows, too.
                let color = color.map(|c| c * 0.035);
                beams.push(Beam {
                    a: a.extend(wide * 14.),
                    b: b.extend(wide * 14.),
                    color_a: color,
                    color_b: color,
                    more,
                });
            }
            let color = [0.9 * light, 1.1 * light, 1.9 * light, 0.];
            dots.push(Dot { at: bolt.top, size: 1500., color, more: [0., 0., GLOW, 0.] });
        }
        let density = smooth(CLOUDS + 350., CLOUDS - 100., self.eye.y);
        if density > 0.02 {
            self.drops(snow, density, light, seconds, beams);
        }
    }

    /// Drops hang on a grid that falls and repeats, so nothing has to be remembered. Each is drawn
    /// as the streak that it leaves on film, flagged (`more.x = 5.`) so `effects.wgsl` lights it by
    /// sun, moonlight, lightning, explosions, afterburners, and portals!
    fn drops(&self, snow: bool, density: f32, light: f32, seconds: f32, beams: &mut Vec<Beam>) {
        // Shorter, wider glints reveal flakes even at flying speed.
        let (fall, exposure, width, tint) = if snow {
            (vec3(3., -1.7, 1.4), 0.002, 0.026, Vec4::new(1.9, 2.1, 2.4, 0.))
        } else {
            (vec3(5., -11., 2.5), 0.0125, 0.011, Vec4::new(0.80, 0.92, 1.06, 0.))
        };
        let streak = (fall - self.velocity).clamp_length_max(330.) * exposure;
        let mut dice = Random(0x0D20_9B1E_55A3);
        for _ in 0..(900. * density) as u32 {
            let home = vec3(dice.roll(), dice.roll(), dice.roll()) * AROUND;
            let apart = (home + fall * seconds - self.eye).rem_euclid(Vec3::splat(AROUND)) - AROUND / 2.;
            let far = apart.length();
            let shows = smooth(AROUND * 0.5, AROUND * 0.3, far) * smooth(1.2, 4., far) * (0.15 + 0.20 * dice.roll());
            if shows < 0.01 {
                continue;
            }
            let color = (tint * shows * (1. + light * 3.)).to_array();
            let (a, b) = (self.eye + apart - streak * 0.5, self.eye + apart + streak * 0.5);
            // Kind 5 = lit precipitation streak in effects.wgsl.
            let more = [5., 0., 0., 0.];
            beams.push(Beam { a: a.extend(width), b: b.extend(width), color_a: color, color_b: color, more });
        }
    }
}

/// A crooked line with branches.
fn fork(dice: &mut Random, from: Vec3, to: Vec3, wide: f32, lines: &mut Vec<(Vec3, Vec3, f32)>) {
    const STEPS: u32 = 34;
    let long = from.distance(to) / STEPS as f32;
    let mut at = from;
    for i in 1..=STEPS {
        let t = i as f32 / STEPS as f32;
        let off = if i < STEPS { dice.ball() * vec3(1., 0.4, 1.) * long * 1.1 } else { Vec3::ZERO };
        let next = from.lerp(to, t) + off;
        lines.push((at, next, wide * (1. - 0.45 * t)));
        if wide > 2. && i > 2 && i < STEPS - 3 && dice.roll() < 0.22 {
            let way = vec3(dice.both(), -0.55 - 0.4 * dice.roll(), dice.both());
            let far = long * (6. + dice.roll() * 9.);
            fork(dice, next, next + way * far, wide * 0.4, lines);
        }
        at = next;
    }
}

/// A lamp that can be seen from far away: it never gets smaller than a few pixels.
pub fn lamp(dots: &mut Vec<Dot>, eye: Vec3, at: Vec3, color: Vec3, size: f32, reach: f32) {
    let far = at.distance(eye);
    let shows = smooth(reach, reach * 0.6, far);
    if shows > 0.01 {
        let color = (color * shows).extend(0.).to_array();
        dots.push(Dot { at, size: size.max(far * 0.0034), color, more: [0., 0., GLOW, 0.] });
    }
}

/// Lamps on the ground. `dark` is 1 at night and 0 on a clear day.
pub fn beacons(land: &Land, eye: Vec3, dark: f32, seconds: f32, dots: &mut Vec<Dot>) {
    const REACH: f32 = 11_000.;
    if dark < 0.05 {
        return;
    }
    let (white, green, red) = (vec3(3.2, 2.6, 1.8) * dark, vec3(0.4, 4.2, 1.6) * dark, vec3(6., 0.35, 0.2) * dark);
    let layout = land.map.layout();
    if eye.distance(layout.field) < REACH + 1500. {
        let field = Quat::from_rotation_y(layout.field_turn);
        let on = |across: f32, along: f32| {
            let at = layout.field + field * vec3(across, 0., along);
            at.with_y(land.surface(at) + 0.9)
        };
        let along = (field.inverse() * (eye - layout.field)).z;
        for side in [-1., 1.] {
            for k in -21..=21 {
                lamp(dots, eye, on(side * 31.5, k as f32 * 60.), white, 0.8, REACH);
            }
            // Green where the runway starts, red where it ends.
            let color = if along * side > 0. { green } else { red };
            for k in -3..=3 {
                lamp(dots, eye, on(k as f32 * 9., side * 1306.), color, 1., REACH);
            }
            // Flashes run towards it.
            let run = (seconds * 1.4).fract() * 12.;
            for k in 0..9 {
                let lit = smooth(1.6, 0., (run - (8 - k) as f32).abs());
                lamp(dots, eye, on(0., side * (1360. + k as f32 * 45.)), vec3(3.5, 4., 5.) * lit * dark, 1.3, REACH);
            }
        }
        let tower = layout.field + field * vec3(150., 39., -560.);
        lamp(dots, eye, tower, red * blink(seconds, 0.), 1.6, REACH);
    }
    for (i, (base, turn)) in layout.bases.iter().zip(layout.turns).enumerate() {
        if base.distance(eye) > REACH {
            continue;
        }
        let ship = Quat::from_rotation_y(turn);
        if !layout.carriers {
            for side in [-1., 1.] {
                for k in -7..=7 {
                    let at = *base + ship * vec3(24. * side, 1., k as f32 * 50.);
                    lamp(dots, eye, at, white, 0.8, REACH);
                }
            }
            lamp(dots, eye, *base + ship * vec3(112., 32., -195.), red * blink(seconds, 0.), 1.6, REACH);
            continue;
        }
        for (x, y, z) in DECK {
            for side in [-1., 1.] {
                lamp(dots, eye, *base + ship * vec3(x * side, y, z), vec3(1.2, 2.6, 4.4) * dark, 0.45, REACH);
            }
        }
        lamp(dots, eye, *base + ship * MAST, red * blink(seconds, i as f32 * 0.7), 1.3, REACH);
    }
}

fn blink(seconds: f32, phase: f32) -> f32 {
    0.12 + 0.88 * smooth(0.2, 0.7, ((seconds + phase) * 2.6).sin())
}

/// Lamps along the edge of a deck, seen from the middle of the ship at sea level.
const DECK: [(f32, f32, f32); 12] = [
    (8.7, 12., -68.),
    (9.3, 12., -56.),
    (12.3, 12., -44.),
    (12.5, 12., -32.),
    (12.5, 12., -20.),
    (12.5, 12., -8.),
    (12.5, 12., 4.),
    (12.5, 12., 16.),
    (12.5, 12., 28.),
    (12.5, 12., 40.),
    (12.4, 12., 52.),
    (12., 12., 64.),
];
/// The highest point of the ship.
const MAST: Vec3 = vec3(15.2, 38., -27.2);

impl Game {
    pub fn weather(&mut self, seconds: f32) {
        let view = self.camera.view;
        let rain = self.gfx.air.rim.w;
        self.weather.step(&view, seconds);
        if rain > 0. {
            self.weather.wait -= seconds;
            if self.weather.wait < 0. {
                self.weather.wait = 3.5 + self.weather.dice.roll() * 7.;
                let at = self.weather.strike(&view, &self.gfx.land);
                // It is heard sooner than in nature, or nobody would know what it belongs to.
                let heard = view.eye.lerp(at, 0.3);
                self.sounds.play_at(Cue::Thunder, 6.5, heard, &view);
                self.sounds.play_at(Cue::Deep, 3.2, heard, &view);
            }
            if view.eye.y < CLOUDS + 200. {
                self.battle.wet = self.battle.wet.max(0.40 * rain);
            }
        } else {
            self.weather.bolt = None;
        }
        // Everything shows it, not only the bolt.
        self.gfx.air.core.w = self.weather.light() * 1.1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightning_reaches_the_ground_and_goes_out() {
        let land = dogfight_rules::land::Map::Island.detailed();
        let mut weather = Weather::new();
        let view = View { eye: Vec3::Y * 500., forward: Vec3::X, up: Vec3::Y, fov: 1., wide: 1.8 };
        weather.strike(&view, &land);
        let lines = &weather.bolt.as_ref().expect("it just struck").lines;
        assert!(lines.len() > 20 && lines.len() < 700, "{}", lines.len());
        assert!(lines.iter().any(|(_, b, _)| (b.y - land.surface(*b)).abs() < 1.));
        assert!(weather.light() > 0.9);
        for _ in 0..80 {
            weather.step(&view, 0.01);
        }
        assert_eq!(weather.light(), 0.);
    }

    #[test]
    fn the_red_lamp_is_on_top_of_the_ship() {
        let (corners, models) = crate::gfx::assets::models();
        let ship = &models[crate::gfx::assets::CARRIER];
        let place = |i: u32| {
            let at = corners[i as usize].at;
            vec3(f32::from(at[0]), f32::from(at[1]), f32::from(at[2])) / 32767. * ship.scale - Vec3::Y * 5.5
        };
        let top = (ship.first..ship.first + ship.count).map(place).max_by(|a, b| a.y.total_cmp(&b.y));
        let top = top.expect("the ship has corners");
        assert!(top.distance(MAST) < 2., "{top}");
    }

    #[test]
    fn rain_and_snow_stay_below_the_clouds_and_within_budget() {
        let mut weather = Weather::new();
        let mut count = |sky, high: f32| {
            weather.eye = Vec3::Y * high;
            let mut beams = Vec::new();
            weather.paint(sky, 3., &mut beams, &mut Vec::new());
            beams.len()
        };
        for sky in [Sky::STORM, Sky::WINTER] {
            assert!((150..=900).contains(&count(sky, 400.)));
            assert_eq!(count(sky, 3000.), 0);
        }
        assert_eq!(count(Sky::DAY, 400.), 0);
    }
}
