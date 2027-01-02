//! What moves on the planes while they turn: rudders, ailerons, flaps, tailplanes, and the wings of
//! the F-14. Which corners turn around which hinge is in `assets/models.bin`, see
//! `tools/blender_jets.py`.

use std::collections::HashMap;

use dogfight_rules::flight::{SLIP, Stick};
use dogfight_rules::message::{Slot, doing};
use dogfight_rules::planes::Plane;
use dogfight_rules::smooth;
use glam::{Quat, Vec3, Vec4, vec3, vec4};

use crate::sync::Seen;

/// The one whose wings sweep back.
const TOMCAT: u8 = 1;
/// Where they turn on the right side, and how far, as in `tools/blender_jets.py`.
const SWEEP_AT: Vec3 = vec3(2.9, 0.42, 2.2);
const SWEEP: f32 = 46.;

/// Of each plane: nose up, right wing down, nose right, each from -1 to 1, and airbrake or sweep
/// from 0 to 1.
#[derive(Default)]
pub struct Surfaces {
    now: HashMap<Slot, Vec4>,
}

fn last(number: u8, brake: bool, speed: f32) -> f32 {
    if number == TOMCAT { smooth(215., 345., speed) } else { f32::from(u8::from(brake)) }
}

/// What the stick asks for.
pub fn asked(number: u8, stick: &Stick, speed: f32) -> Vec4 {
    vec4(stick.pitch, stick.roll, stick.yaw, last(number, stick.brake, speed))
}

/// What somebody else must be doing to turn like this.
pub fn seen(number: u8, plane: &Plane, p: &Seen) -> Vec4 {
    let speed = p.velocity.length();
    vec4(
        (p.load - 1.) / (plane.max_g - 1.),
        -p.rates.z / plane.roll * 1.3,
        // The rudder is what holds the nose out of the wind.
        -(p.turn.inverse() * p.velocity).x / speed.max(30.) / SLIP * 1.6,
        last(number, p.doing & doing::BRAKE != 0, speed),
    )
}

/// The pilot in the menu checks one after the other.
pub fn check(seconds: f32) -> Vec4 {
    let t = seconds * 0.55;
    let turn = |k: f32| {
        let phase = (t / 4. + k / 4.).fract() * 4.;
        if phase < 1. { phase * std::f32::consts::TAU } else { 0. }
    };
    vec4(turn(0.).sin(), turn(1.).sin(), turn(2.).sin(), (1. - turn(3.).cos()) / 2.)
}

impl Surfaces {
    /// Move towards `goal` as quickly as hydraulics allow (`hydraulics` in `0.4..=1.0`).
    pub fn step(&mut self, slot: Slot, goal: Vec4, hydraulics: f32, seconds: f32) -> Vec4 {
        let now = self.now.entry(slot).or_default();
        let goal = goal.clamp(Vec4::NEG_ONE, Vec4::ONE);
        let h = hydraulics.clamp(0.4, 1.);
        // Wings as large as those take their time.
        let quick = |rate: f32| 1. - (-rate * seconds).exp();
        *now += (goal - *now) * vec4(quick(13. * h), quick(13. * h), quick(11. * h), quick(3. * h));
        *now
    }

    pub fn of(&self, slot: Slot) -> Vec4 {
        self.now.get(&slot).copied().unwrap_or_default()
    }
}

/// Where the tip of the right wing is right now.
pub fn tip(number: u8, plane: &Plane, controls: Vec4) -> Vec3 {
    if number != TOMCAT {
        return plane.tip;
    }
    let turn = Quat::from_rotation_y(-(SWEEP * controls.w).to_radians());
    SWEEP_AT + turn * (plane.tip - SWEEP_AT)
}

#[cfg(test)]
mod tests {
    use dogfight_rules::planes::PLANES;

    use super::*;

    #[test]
    fn swept_wings_point_backwards() {
        let plane = &PLANES[usize::from(TOMCAT)];
        assert!((tip(TOMCAT, plane, Vec4::ZERO) - plane.tip).length() < 1e-4);
        let swept = tip(TOMCAT, plane, Vec4::W);
        assert!(swept.x < plane.tip.x - 1.5 && swept.z > plane.tip.z + 3., "{swept}");
    }

    #[test]
    fn they_follow_the_stick() {
        let mut surfaces = Surfaces::default();
        let goal = asked(0, &Stick { pitch: 1., roll: -1., brake: true, ..Stick::default() }, 200.);
        for _ in 0..60 {
            surfaces.step(3, goal, 1., 1. / 60.);
        }
        assert!((surfaces.of(3) - vec4(1., -1., 0., 1.)).length() < 0.1, "{}", surfaces.of(3));
    }
}
