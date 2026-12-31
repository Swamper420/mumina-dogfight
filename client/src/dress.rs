//! What a plane leaves in the air: flames, vapour, smoke, and a bang.

use std::collections::hash_map::Entry;

use dogfight_rules::message::doing;
use dogfight_rules::planes::plane;
use dogfight_rules::smooth;
use glam::{Vec3, vec3};

use crate::effects::flame;
use crate::effects::vapour::collar;
use crate::game::{Doing, Game};
use crate::gfx::{Beam, Dot};
use crate::shake::SOUND;
use crate::sound::Cue;
use crate::surfaces;
use crate::sync::Seen;

impl Game {
    /// Nozzles, vapour and smoke of one plane.
    pub fn dress(&mut self, p: &Seen, number: u8, beams: &mut Vec<Beam>, dots: &mut Vec<Dot>, puff: bool) {
        let plane = plane(number);
        let boost = p.doing & doing::BOOST != 0;
        let heat = if boost { 1. } else { f32::from(p.throttle) / 100. * 0.12 };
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
        // How much the way it flies differs from the way it points tells how hard it turns.
        let slip = p.forward().angle_between(p.velocity);
        let pull = smooth(0.12, 0.27, slip) * smooth(120., 200., speed);
        let cold = smooth(3000., 3800., p.at.y) * 0.8;
        let wing = surfaces::tip(number, plane, self.surfaces.of(p.slot));
        for (i, side) in [(0, 1.), (1, -1.)] {
            let tip = p.at + p.turn * (wing * vec3(side, 1., 1.));
            self.effects.trail((u32::from(p.slot), i), tip, pull.max(cold));
        }
        let inside = self.camera.inside && p.slot == self.me;
        if !inside && p.at.distance(self.camera.view.eye) < 1800. {
            let seed = f32::from(p.slot) * 1.37 % 10.;
            let press = smooth(0.08, 0.20, slip) * smooth(120., 200., speed);
            if press > 0.04 {
                let side = if p.velocity.dot(p.turn * Vec3::Y) > 0. { -1. } else { 1. };
                self.effects.sheet(p.at, p.turn, wing, press, side, seed);
            }
            let ring = collar(speed, p.at.y);
            if ring > 0.02 {
                self.effects.collar(p.at, p.turn, -plane.nose * 2., ring, seed);
            }
        }
        self.sonic(p, speed, -plane.nose * 2.);
        if puff && p.at.y < 32. && speed > 90. && self.over_sea(p.at) {
            self.effects.spray((p.at - back * 14.).with_y(0.3), p.velocity, smooth(32., 6., p.at.y));
        }
        if puff && p.health < 48 {
            let bad = 1. - f32::from(p.health) / 48.;
            let at = p.at + back * 3.;
            self.effects.smoke(
                at,
                p.velocity * 0.12,
                1.1 + bad * 1.3,
                2.2 + bad * 2.,
                0.13 - bad * 0.07,
                0.35 + bad * 0.4,
            );
            if p.health < 25 {
                self.effects.fire(at, p.velocity * 0.75, 1.5, 0.35);
            }
        }
    }

    fn over_sea(&self, at: Vec3) -> bool {
        self.gfx.land.ground(at.x, at.z) < -0.5
    }

    /// Notice when a plane becomes faster than sound. It has to get well below it before it counts again.
    fn sonic(&mut self, p: &Seen, speed: f32, long: f32) {
        let through = match self.ahead.entry(p.slot) {
            Entry::Vacant(new) => {
                new.insert(speed >= SOUND);
                false
            }
            Entry::Occupied(mut ahead) => {
                let before = *ahead.get();
                let now = speed >= SOUND || before && speed > SOUND * 0.95;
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
        if p.slot == self.me && self.doing == Doing::Fly {
            self.sounds.play(Cue::Far, 0.9);
            self.sounds.play(Cue::Deep, 0.7);
            self.camera.shake.shock(0.5);
            self.camera.shake.kick(vec3(0., 0.4, 3.2));
            // The plane leaves its own cloud, and the camera flies through it.
            self.battle.wet = self.battle.wet.max(0.22);
        } else {
            self.sounds.play_at(Cue::Far, 0.8, p.at, &self.camera.view);
        }
    }
}
