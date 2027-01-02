//! Aerial refueling tankers and real fuel consumption rules.
//!
//! Tankers orbit deterministically from synchronized match time so every client and the server
//! agree on their exact position, bank angle, velocity, and refueling boom tip.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3, vec3};

use crate::flight::{GRAVITY, look};

/// Full fuel tank capacity, measured in seconds of full afterburner (3 minutes = 180 s).
pub const FUEL_CAPACITY: f32 = 180.;
/// Fuel burned per second at full afterburner (180 s / 1.0 = 3 minutes).
pub const AFTERBURNER_BURN: f32 = 1.0;
/// Baseline fuel burned per second at idle dry throttle.
pub const DRY_IDLE_BURN: f32 = 0.04;
/// Additional fuel burned per second at 100% dry military throttle.
pub const DRY_THROTTLE_BURN: f32 = 0.14;
/// Fuel transferred per second while hooked up to an aerial tanker (full tank in 6 s).
pub const TANKER_REFUEL_RATE: f32 = 30.0;
/// Fuel transferred per second while flying through a friendly base/carrier repair zone.
pub const BASE_REFUEL_RATE: f32 = 12.0;

/// Local offset of the refueling boom nozzle tip on `assets/air_tanker.bin`.
pub const BOOM_TIP_LOCAL: Vec3 = vec3(0., -6.1, 26.8);

/// Fuel burn rate in tank-seconds per real second.
#[must_use]
pub fn burn_rate(throttle: f32, boost: bool) -> f32 {
    if boost { AFTERBURNER_BURN } else { DRY_IDLE_BURN + DRY_THROTTLE_BURN * throttle.clamp(0., 1.) }
}

#[derive(Clone, Copy, Debug)]
pub struct Tanker {
    pub callsign: &'static str,
    pub at: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
    pub boom_tip: Vec3,
}

impl Tanker {
    /// True when an aircraft at `plane_at` is inside this tanker's aerial refueling envelope
    /// behind the flying boom / wingtip drogues.
    #[must_use]
    pub fn in_refuel_zone(&self, plane_at: Vec3) -> bool {
        let rel = self.turn.inverse() * (plane_at - self.at);
        (14.0..=185.0).contains(&rel.z) && rel.x.abs() <= 85.0 && (-75.0..=35.0).contains(&rel.y)
    }

    /// World-space direction the tanker is flying.
    #[must_use]
    pub fn forward(&self) -> Vec3 {
        self.turn * Vec3::NEG_Z
    }
}

struct Orbit {
    callsign: &'static str,
    altitude: f32,
    radius: f32,
    speed: f32,
    phase: f32,
}

const ORBITS: [Orbit; 2] = [
    Orbit { callsign: "TEXACO 1", altitude: 2_200., radius: 5_200., speed: 145., phase: 0. },
    Orbit { callsign: "SHELL 2", altitude: 2_600., radius: 5_200., speed: 145., phase: PI },
];

/// Current state of all patrolling aerial refueling tankers at synchronized match time `now_ms`.
#[must_use]
pub fn tankers(now_ms: f64) -> [Tanker; 2] {
    let t = (now_ms * 0.001) as f32;
    ORBITS.map(|o| {
        let omega = o.speed / o.radius;
        let angle = (o.phase + omega * t).rem_euclid(TAU);
        let (sin, cos) = angle.sin_cos();
        // Counter-clockwise orbit in XZ plane: tangent is (-sin, 0, -cos) when moving from +X toward -Z.
        let at = vec3(o.radius * cos, o.altitude, -o.radius * sin);
        let forward = vec3(-sin, 0., -cos);
        let velocity = forward * o.speed;
        // Coordinated bank angle into the left-hand turn: tan(phi) = v^2 / (r * g).
        let bank = (o.speed * o.speed / (o.radius * GRAVITY)).atan();
        let turn = (look(forward, Vec3::Y) * Quat::from_rotation_z(bank)).normalize();
        let boom_tip = at + turn * BOOM_TIP_LOCAL;
        Tanker { callsign: o.callsign, at, turn, velocity, boom_tip }
    })
}

/// Returns the aerial tanker currently refueling an aircraft at `plane_at`, if any.
#[must_use]
pub fn active_refueler(now_ms: f64, plane_at: Vec3) -> Option<Tanker> {
    tankers(now_ms).into_iter().find(|t| t.in_refuel_zone(plane_at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_afterburner_lasts_exactly_three_minutes() {
        let mut fuel = FUEL_CAPACITY;
        let dt = 1. / 60.;
        for _ in 0..(180 * 60) {
            fuel = (fuel - burn_rate(1., true) * dt).max(0.);
        }
        assert!(fuel < 0.05, "3 minutes of full AB should empty the tank, left {fuel}");
        // Dry cruise burns far slower than afterburner.
        assert!(burn_rate(0.62, false) < 0.15 * burn_rate(1., true));
    }

    #[test]
    fn tankers_orbit_smoothly_and_refuel_behind_boom() {
        let a = tankers(0.);
        let b = tankers(1_000.);
        assert_eq!(a[0].callsign, "TEXACO 1");
        assert_eq!(a[1].callsign, "SHELL 2");
        // Tankers move roughly at their cruising speed along their forward vector.
        let step = b[0].at - a[0].at;
        assert!((step.length() - 145.).abs() < 2.0, "moved {}", step.length());
        assert!(step.normalize().dot(a[0].forward()) > 0.99);
        // A jet positioned 60 m behind and 10 m below the tanker is in the refueling envelope.
        let behind = a[0].at + a[0].turn * vec3(0., -10., 60.);
        assert!(a[0].in_refuel_zone(behind));
        assert!(active_refueler(0., behind).is_some());
        // Ahead of the tanker is not in the refueling envelope.
        let ahead = a[0].at + a[0].turn * vec3(0., 0., -50.);
        assert!(!a[0].in_refuel_zone(ahead));
    }
}
