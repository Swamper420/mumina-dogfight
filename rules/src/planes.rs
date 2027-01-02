//! The aircraft. Each represents a fixed combat weight. The flight parameters
//! mix published limits and game estimates, as described in the README.

use crate::maneuver::Maneuver;
use glam::{Vec3, Vec4, vec3, vec4};

/// A type of aircraft. Lengths match `assets/models.bin`, which has them in the same order.
#[derive(Debug)]
pub struct Plane {
    pub name: &'static str,
    pub about: &'static str,
    pub maneuver: Maneuver,
    /// Metres per second with full throttle, and with the afterburner.
    pub cruise: f32,
    pub top: f32,
    /// Approximate thrust-to-weight ratio in afterburner.
    pub thrust: f32,
    /// Clean, one-g stall speed at sea level, in m/s.
    pub stall: f32,
    /// Positive and negative normal load limits, in g.
    pub max_g: f32,
    pub min_g: f32,
    /// Peak roll rate in radians per second.
    pub roll: f32,
    /// Angle of attack with the most lift, in degrees. The flight computer stops there.
    pub alpha: f32,
    /// Whether its nozzles turn and move the nose when there is too little air for the rudders.
    pub vectors: bool,
    /// How much it rocks near the stall, in radians per second. New ones have computers against that.
    pub rocks: f32,
    /// Low-observable radar/IR signature reduction (0.0 conventional .. 0.45 fifth-gen stealth).
    pub stealth: f32,
    /// Close-coupled canards: faster pitch onset & stronger vortex lift at high AoA.
    pub canards: bool,
    /// Variable-sweep wings (F-14): unswept for low-speed lift, swept back for high-speed wave drag.
    pub sweep: bool,
    /// Digital fly-by-wire damage-compensation authority (0.55 analog-era .. 0.98 modern digital).
    pub fbw: f32,
    /// Share of the damage it takes.
    pub armor: f32,
    pub missiles: u8,
    pub flares: u8,
    /// The right nozzle and its radius. The left one mirrors it.
    pub nozzle: Vec3,
    pub nozzle_radius: f32,
    /// Of the right wing.
    pub tip: Vec3,
    pub nose: f32,
    /// Where missiles hang: the middle of one, and how far above it the pylon ends in the plane. Those
    /// on the right have a twin on the left. The first missile to leave comes from the last pair.
    pub racks: &'static [Vec4],
}

impl Plane {
    /// The rack of this missile, counted from 0, with the length of its pylon.
    #[must_use]
    pub fn rack(&self, missile: u8) -> (Vec3, f32) {
        // One in the middle is alone, and the last to leave.
        let alone = self.racks[0].x == 0.;
        let place = usize::from(missile) + usize::from(alone);
        let rack = self.racks[(place / 2).min(self.racks.len() - 1)];
        let side = if place.is_multiple_of(2) { -1. } else { 1. };
        (rack.truncate() * vec3(side, 1., 1.), rack.w)
    }
    /// Short tactical capability badge for the hangar card.
    #[must_use]
    pub fn capability(&self) -> &'static str {
        match (self.stealth >= 0.3, self.vectors, self.canards, self.sweep) {
            (true, true, _, _) => "STEALTH  /  THRUST VECTORING",
            (true, false, true, _) => "STEALTH  /  CANARD DELTA",
            (true, false, false, _) => "STEALTH  /  SENSOR FUSION",
            (false, true, _, _) => "THRUST VECTORING  /  SUPERMANEUVER",
            (false, false, true, _) => "CANARD DELTA  /  HIGH INSTANT TURN",
            (false, false, false, true) => "VARIABLE SWEEP WING",
            _ if self.top >= 600. => "MACH 2+ INTERCEPTOR  /  SPEED KING",
            _ if self.top >= 505. && self.max_g >= 8.5 => "DIGITAL FBW  /  ENERGY FIGHTER",
            _ if self.max_g <= 6.0 => "HEAVY INTERCEPTOR  /  HIGH SPEED",
            _ => "AGILE DOGFIGHTER",
        }
    }
}

pub const PLANES: [Plane; 12] = [
    Plane {
        name: "F-16C Viper",
        about: "Nimble and razor-sharp. Born for a dogfight.",
        maneuver: Maneuver::Roll,
        cruise: 300.,
        top: 510.,
        thrust: 1.24,
        stall: 66.,
        max_g: 9.,
        min_g: -3.,
        roll: 4.5,
        alpha: 25.,
        vectors: false,
        rocks: 0.,
        stealth: 0.,
        canards: false,
        sweep: false,
        fbw: 0.92,
        armor: 1.0,
        missiles: 5,
        flares: 3,
        nozzle: vec3(0., -0.14, 7.25),
        nozzle_radius: 0.56,
        tip: vec3(4.98, 0.02, 2.55),
        nose: -7.5,
        racks: &[vec4(0., -0.95, 1., 0.42), vec4(1.9, -0.45, 0.8, 0.44), vec4(3.2, -0.45, 1.5, 0.44)],
    },
    Plane {
        name: "F-14 Tomcat",
        about: "Heavy, with the most missiles.",
        maneuver: Maneuver::Break,
        cruise: 300.,
        top: 540.,
        thrust: 1.08,
        stall: 72.,
        max_g: 7.5,
        min_g: -3.,
        roll: 3.5,
        alpha: 24.,
        vectors: false,
        rocks: 0.12,
        stealth: 0.,
        canards: false,
        sweep: true,
        fbw: 0.76,
        armor: 0.85,
        missiles: 7,
        flares: 3,
        nozzle: vec3(1.34, -0.12, 9.23),
        nozzle_radius: 0.55,
        tip: vec3(10.17, 0.42, 4.53),
        nose: -10.15,
        racks: &[
            vec4(0., -0.98, 1., 0.49),
            vec4(1.3, -1.41, 0.6, 0.48),
            vec4(1.3, -1.44, 5.1, 0.48),
            vec4(2.35, -0.71, 2.9, 0.7),
        ],
    },
    Plane {
        name: "Eurofighter",
        about: "Turns tightly and climbs like a rocket.",
        maneuver: Maneuver::Roll,
        cruise: 330.,
        top: 525.,
        thrust: 1.30,
        stall: 64.,
        max_g: 9.,
        min_g: -3.,
        roll: 4.2,
        alpha: 24.,
        vectors: false,
        rocks: 0.,
        stealth: 0.12,
        canards: true,
        sweep: false,
        fbw: 0.95,
        armor: 1.05,
        missiles: 4,
        flares: 3,
        nozzle: vec3(0.51, 0.2, 6.83),
        nozzle_radius: 0.37,
        tip: vec3(5.28, -0.21, 3.5),
        nose: -7.89,
        racks: &[vec4(2.2, -0.67, 1.8, 0.44), vec4(3.6, -0.66, 2.3, 0.45)],
    },
    Plane {
        name: "Rafale",
        about: "Quick to point its nose. Many flares.",
        maneuver: Maneuver::Roll,
        cruise: 295.,
        top: 485.,
        thrust: 1.18,
        stall: 63.,
        max_g: 9.,
        min_g: -3.2,
        roll: 4.4,
        alpha: 26.,
        vectors: false,
        rocks: 0.,
        stealth: 0.15,
        canards: true,
        sweep: false,
        fbw: 0.95,
        armor: 1.05,
        missiles: 4,
        flares: 4,
        nozzle: vec3(0.65, -0.14, 6.51),
        nozzle_radius: 0.48,
        tip: vec3(5.34, -0.58, 5.42),
        nose: -7.62,
        racks: &[vec4(2.4, -0.79, 2.5, 0.48), vec4(3.9, -0.9, 3.2, 0.47)],
    },
    Plane {
        name: "F-35A Lightning II",
        about: "Stealth multirole. Tough, steady and heavily armed.",
        maneuver: Maneuver::Break,
        cruise: 300.,
        top: 475.,
        thrust: 1.16,
        stall: 65.,
        max_g: 9.,
        min_g: -3.,
        roll: 3.7,
        alpha: 27.,
        vectors: false,
        rocks: 0.,
        stealth: 0.40,
        canards: false,
        sweep: false,
        fbw: 0.98,
        armor: 0.86,
        missiles: 6,
        flares: 4,
        nozzle: vec3(0., -0.06, 7.45),
        nozzle_radius: 0.64,
        tip: vec3(5.35, 0.0, 2.42),
        nose: -7.85,
        racks: &[vec4(0.85, -1.05, 0.8, 0.44), vec4(2.15, -0.45, 1.2, 0.45), vec4(3.55, -0.45, 1.8, 0.45)],
    },
    Plane {
        name: "MiG-29",
        about: "Agile, and at home in a turning fight.",
        maneuver: Maneuver::Roll,
        cruise: 295.,
        top: 515.,
        thrust: 1.22,
        stall: 66.,
        max_g: 9.,
        min_g: -3.,
        roll: 3.8,
        alpha: 24.,
        vectors: false,
        rocks: 0.15,
        stealth: 0.,
        canards: false,
        sweep: false,
        fbw: 0.68,
        armor: 0.98,
        missiles: 4,
        flares: 3,
        nozzle: vec3(0.93, -0.3, 6.75),
        nozzle_radius: 0.45,
        tip: vec3(5.71, -0.16, 4.12),
        nose: -8.06,
        racks: &[vec4(2.5, -0.47, 1.8, 0.47), vec4(3.8, -0.54, 2.5, 0.46)],
    },
    Plane {
        name: "JAS 39 Gripen",
        about: "Compact Nordic delta. Quick rolls and sharp turns.",
        maneuver: Maneuver::Roll,
        cruise: 300.,
        top: 500.,
        thrust: 1.16,
        stall: 61.,
        max_g: 9.,
        min_g: -3.,
        roll: 4.7,
        alpha: 25.,
        vectors: false,
        rocks: 0.,
        stealth: 0.12,
        canards: true,
        sweep: false,
        fbw: 0.96,
        armor: 1.12,
        missiles: 4,
        flares: 4,
        nozzle: vec3(0., -0.08, 6.75),
        nozzle_radius: 0.50,
        tip: vec3(4.20, -0.10, 4.00),
        nose: -7.05,
        racks: &[vec4(1.65, -0.52, 2.0, 0.44), vec4(2.75, -0.54, 2.6, 0.44)],
    },
    Plane {
        name: "J-20",
        about: "Stealth long-range interceptor. Fast and lethal.",
        maneuver: Maneuver::Break,
        cruise: 350.,
        top: 560.,
        thrust: 1.20,
        stall: 76.,
        max_g: 8.5,
        min_g: -3.,
        roll: 3.6,
        alpha: 25.,
        vectors: false,
        rocks: 0.,
        stealth: 0.36,
        canards: true,
        sweep: false,
        fbw: 0.94,
        armor: 0.95,
        missiles: 6,
        flares: 3,
        nozzle: vec3(0.76, -0.22, 9.4),
        nozzle_radius: 0.51,
        tip: vec3(6.51, -0.13, 5.86),
        nose: -10.2,
        racks: &[vec4(0.75, -1.49, 0., 0.44), vec4(2.7, -0.5, 3.2, 0.45), vec4(4., -0.54, 4.2, 0.45)],
    },
    Plane {
        name: "F-22 Raptor",
        about: "Strong acceleration and tight low-speed turns.",
        maneuver: Maneuver::PowerLoop,
        cruise: 370.,
        top: 550.,
        thrust: 1.36,
        stall: 61.,
        max_g: 9.,
        min_g: -3.,
        roll: 4.1,
        alpha: 29.,
        vectors: true,
        rocks: 0.,
        stealth: 0.45,
        canards: false,
        sweep: false,
        fbw: 0.98,
        armor: 1.08,
        missiles: 4,
        flares: 3,
        nozzle: vec3(0.94, -0.12, 7.72),
        nozzle_radius: 0.43,
        tip: vec3(6.78, 0., 2.98),
        nose: -9.45,
        racks: &[vec4(2.7, -0.47, 1., 0.45), vec4(4.1, -0.49, 1.6, 0.47)],
    },
    Plane {
        name: "MiG-31 Foxhound",
        about: "Fastest jet alive. Mach 2+ interceptor — strike and vanish.",
        maneuver: Maneuver::Break,
        cruise: 430.,
        top: 680.,
        thrust: 1.38,
        stall: 84.,
        max_g: 6.8,
        min_g: -2.5,
        roll: 3.1,
        alpha: 20.,
        vectors: false,
        rocks: 0.12,
        stealth: 0.,
        canards: false,
        sweep: false,
        fbw: 0.78,
        armor: 0.75,
        missiles: 6,
        flares: 4,
        nozzle: vec3(1.05, -0.24, 10.1),
        nozzle_radius: 0.73,
        tip: vec3(6.73, 0., 4.62),
        nose: -11.35,
        racks: &[vec4(0.8, -1.64, 0., 0.46), vec4(2.9, -0.48, 2.2, 0.46), vec4(4.4, -0.49, 2.4, 0.45)],
    },
    Plane {
        name: "Su-35S Flanker-E",
        about: "Strong in a slow fight. Six missiles.",
        maneuver: Maneuver::Cobra,
        cruise: 300.,
        top: 530.,
        thrust: 1.24,
        stall: 62.,
        max_g: 9.,
        min_g: -3.,
        roll: 3.65,
        alpha: 28.,
        vectors: true,
        rocks: 0.,
        stealth: 0.08,
        canards: false,
        sweep: false,
        fbw: 0.92,
        armor: 0.96,
        missiles: 6,
        flares: 3,
        nozzle: vec3(1.48, -0.37, 8.82),
        nozzle_radius: 0.59,
        tip: vec3(7.35, 0., 4.65),
        nose: -10.95,
        racks: &[vec4(3.2, -0.48, 1.6, 0.46), vec4(4.5, -0.49, 2., 0.46), vec4(5.8, -0.48, 2.6, 0.44)],
    },
    Plane {
        name: "Su-57 Felon",
        about: "Fast on dry thrust. Agile at medium speed.",
        maneuver: Maneuver::Cobra,
        cruise: 350.,
        top: 535.,
        thrust: 1.28,
        stall: 65.,
        max_g: 9.,
        min_g: -3.,
        roll: 3.95,
        alpha: 28.,
        vectors: true,
        rocks: 0.,
        stealth: 0.35,
        canards: false,
        sweep: false,
        fbw: 0.95,
        armor: 1.,
        missiles: 5,
        flares: 4,
        nozzle: vec3(1.63, -0.28, 8.46),
        nozzle_radius: 0.56,
        tip: vec3(7.05, 0., 3.75),
        nose: -10.05,
        racks: &[vec4(0., -0.96, 0., 0.44), vec4(3.3, -0.47, 1.2, 0.45), vec4(4.7, -0.48, 1.8, 0.46)],
    },
];

/// The aircraft with this number, or the first one.
#[must_use]
pub fn plane(number: u8) -> &'static Plane {
    PLANES.get(usize::from(number)).unwrap_or(&PLANES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_missile_has_a_rack_of_its_own() {
        for plane in &PLANES {
            let racks: Vec<Vec3> = (0..plane.missiles).map(|k| plane.rack(k).0).collect();
            for (k, a) in racks.iter().enumerate() {
                assert!(a.x.abs() < plane.tip.x, "{}", plane.name);
                // Fins of neighbours stay apart, unless one hangs behind the other.
                for b in &racks[..k] {
                    assert!((a.x - b.x).abs() > 0.8 || (a.z - b.z).abs() > 4., "{} {a} {b}", plane.name);
                }
            }
            // As many on the left as on the right.
            assert!(racks.iter().map(|r| r.x).sum::<f32>().abs() < 1e-4, "{}", plane.name);
            assert_eq!(plane.racks.len(), usize::from(plane.missiles).div_ceil(2), "{}", plane.name);
        }
    }
}
