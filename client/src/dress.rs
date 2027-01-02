//! What a plane leaves in the air: flames, vapour, smoke, and a bang.

use std::collections::hash_map::Entry;

use dogfight_rules::damage::bits;
use dogfight_rules::flight::sound_speed;
use dogfight_rules::message::doing;
use dogfight_rules::planes::plane;
use dogfight_rules::smooth;
use glam::{Vec3, vec3};

use crate::effects::vapour::{collar, damp};
use crate::effects::{Bead, flame};
use crate::game::Game;
use crate::gfx::assets::{BREAKABLE, PART_LEFT_TIP, PART_RIGHT_TIP};
use crate::gfx::{Beam, Dot};
use crate::sound::Cue;
use crate::surfaces;
use crate::sync::Seen;
use crate::weather::lamp;

impl Game {
    /// Nozzles, vapour and smoke of one plane.
    pub fn dress(&mut self, p: &Seen, number: u8, beams: &mut Vec<Beam>, dots: &mut Vec<Dot>, puff: bool) {
        let plane = plane(number);
        let clock = (self.now / 1000.) as f32;
        let boost = p.doing & doing::BOOST != 0;
        let engine_hit = p.damage & bits::ENGINE != 0;
        let sputter = if p.slot == self.me {
            self.flight.sputter()
        } else if engine_hit {
            ((clock * 11.3 + f32::from(p.slot)).sin() * (clock * 4.7 + 1.1).sin()).max(0.) * 0.7
        } else {
            0.
        };
        let heat = (if boost { 1. } else { f32::from(p.throttle) / 100. * 0.12 }) * (1. - 0.55 * sputter);
        let back = p.turn * Vec3::Z;
        let sides: &[f32] = if plane.nozzle.x > 0. { &[1., -1.] } else { &[1.] };
        if heat > 0.2 {
            for side in sides {
                let at = p.at + p.turn * (plane.nozzle * vec3(*side, 1., 1.));
                let (beam, dot) = flame(at, back, plane.nozzle_radius, heat, f32::from(p.slot) + side);
                beams.push(beam);
                dots.push(dot);
            }
        }
        let speed = p.velocity.length();
        let load = p.load;
        let high_g = p.doing & doing::HIGH_G != 0;
        let mut damp = damp(load, speed, p.at.y, self.gfx.air.mist.w);
        if high_g {
            // High-G / AoA-Drift pulls dramatic condensation sheets and strake vortices over the wings.
            damp.sheet = (damp.sheet + 0.45).min(1.);
            damp.tips = (damp.tips + 0.42).min(1.);
            damp.roots = (damp.roots + 0.48).min(1.);
        }
        let far = p.at.distance(self.camera.view.eye);
        let seed = f32::from(p.slot) * 1.37 % 10.;
        let up = p.turn * Vec3::Y;
        let wing = surfaces::tip(number, plane, self.surfaces.of(p.slot));
        let broken = self.broken.get(&p.slot).copied().unwrap_or(0);
        for (i, side, tip_part) in [(0, 1., PART_RIGHT_TIP), (1, -1., PART_LEFT_TIP)] {
            if broken & (1 << tip_part) != 0 {
                continue;
            }
            let tip = p.at + p.turn * (wing * vec3(side, 1., 1.));
            // Lift pushes the air down, and the two vortices swing around each other.
            let swing = clock * 5.5 + side + seed;
            let drift =
                up * (-0.9 * load.clamp(-9., 9.) + swing.sin() * 1.1) + p.turn * Vec3::X * (swing * 0.83).cos() * 1.3;
            let life = 2.2 + 1.8 * damp.tips;
            self.effects.trail(
                (u32::from(p.slot), i),
                Bead::new(tip, damp.tips, drift, life),
                if far < 700. { 6. } else { 15. },
            );
        }
        // High up the steam of the engines freezes at once.
        let cold = smooth(3000., 3800., p.at.y) * 0.85;
        for (i, side) in (2..).zip(sides) {
            let at = p.at + p.turn * (plane.nozzle * vec3(*side, 1., 1.) + Vec3::Z * 9.);
            self.effects.trail((u32::from(p.slot), i), Bead::new(at, cold, Vec3::ZERO, 6.), 16.);
        }
        let inside = self.inside() && p.slot == self.me;
        if !inside {
            self.night_lights(p, wing, plane.nozzle.z, broken, dots);
        }
        if damp.roots > 0.04 && load > 0. && far < 1600. {
            self.effects.strakes(plane, p.at, p.turn, damp.roots, clock, seed);
        }
        if far < 3200. {
            // Air that hits the wings this hard never flows evenly.
            let shakes = (clock * 23. + seed).sin() * (clock * 14.3 + seed * 2.).sin();
            let press = damp.sheet * (1. + 0.14 * shakes);
            if press > 0.03 {
                let side = if load < 0. { -1. } else { 1. };
                self.effects.sheet(p.at, p.turn, wing, press, side, seed);
            }
            let ring = collar(speed, p.at.y);
            if !inside && ring > 0.02 {
                self.effects.collar(p.at, p.turn, -plane.nose * 2., ring, seed);
            }
        }
        self.sonic(p, speed, -plane.nose * 2.);
        if puff && p.at.y < 32. && speed > 90. && self.over_sea(p.at) {
            self.effects.spray((p.at - back * 14.).with_y(0.3), p.velocity, smooth(32., 6., p.at.y));
        }
        let ground = self.gfx.land.ground(p.at.x, p.at.z);
        if puff && ground > 0.5 && p.at.y - ground < 30. && speed > 90. {
            let at = p.at - back * 12.;
            let at = at.with_y(self.gfx.land.surface(at) + 0.5);
            let snow = self.gfx.sky().snow();
            self.effects.kick_up(at, p.velocity, smooth(30., 6., p.at.y - ground), snow);
        }
        if puff && broken != 0 {
            // Smoke and embers pour directly from the torn wing/fin stumps!
            let idx = usize::from(number).min(self.gfx.parts.len() - 1);
            let mut emitted = 0;
            for &part_idx in &BREAKABLE {
                if broken & (1 << part_idx) != 0 && emitted < 2 {
                    let seam = self.gfx.parts[idx][part_idx].seam;
                    let at = p.at + p.turn * seam;
                    self.effects.smoke(at, p.velocity * 0.16, 2.4, 5.2, 0.04, 0.80);
                    if p.health < 65 {
                        self.effects.fire(at, p.velocity * 0.68, 2.0, 0.44);
                    }
                    if (clock * 14. + f32::from(p.slot)).sin() > -0.15 {
                        self.effects.spark_burst(at, p.velocity * 0.72, 8, 42.);
                    }
                    emitted += 1;
                }
            }
        }
        if puff && (p.health < 65 || engine_hit) {
            let bad = (1. - f32::from(p.health) / 65.).max(if engine_hit { 0.45 } else { 0. });
            let at = p.at + back * 3.;
            self.effects.smoke(
                at,
                p.velocity * 0.12,
                2.2 + bad * 2.6,
                4.2 + bad * 3.8,
                (0.05 - bad * 0.035).max(0.014),
                (0.66 + bad * 0.28).min(0.94),
            );
            if p.health < 48 || (engine_hit && sputter > 0.15) {
                self.effects.fire(at, p.velocity * 0.72, 2.0 + bad * 1.2, 0.52);
            }
            if p.health < 45 || (engine_hit && sputter > 0.20) {
                self.effects.spark_burst(at, p.velocity * 0.70, 8, 46.);
            }
        }
    }

    /// Red on the left wing, green on the right one, white at the back, and flashes on both wings.
    fn night_lights(&self, p: &Seen, wing: Vec3, back: f32, broken: u16, dots: &mut Vec<Dot>) {
        let eye = self.camera.view.eye;
        let dark = 0.35 + 0.65 * self.gfx.air.sunlight.w;
        let phase = ((self.now / 1250.) as f32 + f32::from(p.slot) * 0.37).fract();
        let flash = phase < 0.045 || (0.12..0.165).contains(&phase);
        for (side, color, tip_part) in
            [(-1., vec3(5., 0.25, 0.15), PART_LEFT_TIP), (1., vec3(0.2, 4.2, 1.1), PART_RIGHT_TIP)]
        {
            if broken & (1 << tip_part) != 0 {
                continue;
            }
            let tip = p.at + p.turn * (wing * vec3(side, 1., 1.) + vec3(side * 0.12, 0., 0.));
            lamp(dots, eye, tip, color * dark * 0.8, 0.30, 3800.);
            if flash {
                lamp(dots, eye, tip + p.turn * Vec3::Z * 0.6, vec3(9., 9.5, 11.) * dark, 1.15, 6000.);
            }
        }
        lamp(dots, eye, p.at + p.turn * vec3(0., 0.7, back + 0.3), vec3(1.4, 1.4, 1.5) * dark, 0.17, 3000.);
    }

    /// The gun of a plane at work: empty cases, and smoke once it is too hot.
    pub fn gun_smoke(&mut self, puff: bool) {
        let nose = self.plane().nose;
        let flight = &self.flight;
        let muzzle = flight.at + flight.turn * vec3(0.9, 0.05, nose * 0.55);
        if puff && (self.jammed || self.heat > 0.72) {
            let solid = if self.jammed { 0.34 } else { 0.16 };
            self.effects.smoke(muzzle, flight.velocity * 0.93, 0.35, 0.5, 0.62, solid);
        }
    }

    fn over_sea(&self, at: Vec3) -> bool {
        self.gfx.land.ground(at.x, at.z) < -0.5
    }

    /// Notice when a plane becomes faster than sound. It has to get well below it before it counts again.
    fn sonic(&mut self, p: &Seen, speed: f32, long: f32) {
        let sound = sound_speed(p.at.y);
        let through = match self.ahead.entry(p.slot) {
            Entry::Vacant(new) => {
                new.insert(speed >= sound);
                false
            }
            Entry::Occupied(mut ahead) => {
                let before = *ahead.get();
                let now = speed >= sound || before && speed > sound * 0.95;
                ahead.insert(now);
                now && !before
            }
        };
        if !through {
            return;
        }
        self.effects.barrier(p.at, p.turn, p.velocity, long);
        if p.at.y < 90. && self.over_sea(p.at) {
            self.effects.slap(p.at.with_y(0.5), p.velocity, smooth(90., 25., p.at.y));
        }
        if p.slot == self.me && self.aboard() {
            self.sounds.play(Cue::Sonic, 0.96);
            self.camera.shake.shock(0.5);
            self.camera.shake.kick(vec3(0., 0.4, 3.2));
            // The plane leaves its own cloud, and the camera flies through it.
            self.battle.wet = self.battle.wet.max(0.22);
        } else {
            self.sounds.play_at(Cue::Sonic, 1., p.at, &self.camera.view);
        }
    }
}
