//! Short, pilot-triggered control sequences. Only the Cobra separates the
//! aircraft's pitch from the flight path. The other moves use normal inputs.

use std::f32::consts::TAU;

use crate::flight::{Flight, Stick};
use crate::planes::Plane;
use crate::smooth;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maneuver {
    Cobra,
    PowerLoop,
    Roll,
    Break,
}

impl Maneuver {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Cobra => "COBRA",
            Self::PowerLoop => "POWER LOOP",
            Self::Roll => "BARREL ROLL",
            Self::Break => "BREAK",
        }
    }

    fn rest(self) -> f32 {
        match self {
            Self::Cobra => 10.,
            Self::PowerLoop => 12.,
            Self::Roll => 4.,
            Self::Break => 6.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Ready,
    Active,
    Cooling(f32),
    Blocked(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    kind: Maneuver,
    direction: f32,
    time: f32,
    angle: f32,
}

const RISE: f32 = 1.15;
const FALL: f32 = 1.6;
const PEAK_END: f32 = RISE + 0.35;
const END: f32 = PEAK_END + FALL;
const LOOP_FUEL: f32 = 21.;

impl Flight {
    /// Conditions are game limits. Height is clearance above local terrain.
    #[must_use]
    pub fn status(&self, plane: &Plane, height: f32, fuel: f32) -> Status {
        use Maneuver::*;
        if self.run.is_some() {
            return Status::Active;
        }
        if self.rest > 0. {
            return Status::Cooling(self.rest);
        }
        let speed = self.speed();
        let kind = plane.maneuver;
        let clearance = match kind {
            PowerLoop => 600.,
            Cobra => 250.,
            Roll | Break => 150.,
        };
        if height < clearance {
            return Status::Blocked("CLIMB");
        }
        if matches!(kind, Cobra | PowerLoop)
            && (self.up().y < 0.96 || self.velocity.y.abs() > 0.12 * speed || self.rates.z.abs() > 0.35)
        {
            return Status::Blocked("LEVEL OUT");
        }
        if speed < 1.5 * plane.stall_speed(self.at.y) {
            return Status::Blocked("SPEED UP");
        }
        match kind {
            Cobra if speed > 180. => Status::Blocked("BELOW 648 KM/H"),
            PowerLoop if self.at.y > 2600. => Status::Blocked("BELOW 2600 M"),
            PowerLoop if speed > 320. => Status::Blocked("BELOW 1152 KM/H"),
            PowerLoop if speed < 195. => Status::Blocked("ABOVE 702 KM/H"),
            PowerLoop if fuel < LOOP_FUEL => Status::Blocked("NEED BOOST"),
            _ => Status::Ready,
        }
    }

    /// Press again to take the controls back. A Cobra must first lower its nose.
    pub fn toggle(&mut self, plane: &Plane, height: f32, fuel: f32, roll: f32) {
        if let Some(run) = &mut self.run {
            if run.kind == Maneuver::Cobra {
                if run.time < PEAK_END {
                    run.time = END - FALL * (run.time / RISE).min(1.);
                }
            } else {
                self.rest = run.kind.rest();
                self.run = None;
            }
        } else if self.status(plane, height, fuel) == Status::Ready {
            let side = if roll.abs() > 0.01 { roll } else { -self.right().y };
            let direction = if side < 0. { -1. } else { 1. };
            self.run = Some(Run { kind: plane.maneuver, direction, time: 0., angle: 0. });
        }
    }

    /// How much further than usual the nose goes up during a Cobra, and how quickly that changes.
    pub(super) fn rearing(&self, dt: f32) -> (f32, f32) {
        let Some(run) = self.run.filter(|run| run.kind == Maneuver::Cobra) else {
            return (0., 0.);
        };
        let angle = |t: f32| 107_f32.to_radians() * smooth(0., RISE, t) * smooth(END, PEAK_END, t);
        (angle(run.time), (angle(run.time + dt) - angle(run.time)) / dt)
    }

    pub(super) fn commands(&self, input: &Stick) -> Stick {
        let Some(run) = self.run else { return *input };
        let mut stick = Stick { throttle: input.throttle, boost: input.boost, ..Stick::default() };
        match run.kind {
            Maneuver::Cobra => {
                stick.boost = false;
                stick.throttle = if run.time < PEAK_END { 0.1 } else { 1. };
            }
            Maneuver::PowerLoop => {
                stick.pitch = 1.;
                // Hold near corner speed for a tight, snappy vertical loop; pour on afterburner
                // when climbing over the top so the jet never stalls inverted.
                let climbing = self.velocity.y > 0. || self.up().y < 0.;
                stick.throttle = if climbing || self.speed() < 260. { 1. } else { 0.4 };
                stick.boost = (climbing && self.speed() < 295.) || self.speed() < 235.;
            }
            Maneuver::Roll => {
                stick.roll = run.direction;
                // Pulling smoothly through the roll carves a defensive helical barrel roll
                // that displaces off the pursuer's gun line and bleeds closing speed.
                stick.pitch = 0.48 * smooth(0., 0.22, run.time);
            }
            Maneuver::Break => {
                let bank = (-self.right().y).atan2(self.up().y);
                let error = 75_f32.to_radians() * run.direction - bank;
                stick.roll = (2. * error + 0.18 * self.rates.z).clamp(-1., 1.);
                stick.pitch = smooth(0.9, 0.2, error.abs());
            }
        }
        stick
    }

    pub(super) fn advance(&mut self, dt: f32) {
        self.rest = (self.rest - dt).max(0.);
        let Some(run) = &mut self.run else { return };
        run.time += dt;
        // Allow for the decay of roll rate and lift after releasing the stick.
        let done = match run.kind {
            Maneuver::Cobra => run.time >= END,
            Maneuver::PowerLoop => {
                run.angle += self.bend.x * dt;
                run.angle + self.bend.x * 0.2 >= TAU || run.time >= LOOP_FUEL - 0.2
            }
            Maneuver::Roll => {
                run.angle -= self.rates.z * dt * run.direction;
                run.angle + self.rates.z.abs() / 15. >= TAU || run.time >= 6.
            }
            Maneuver::Break => run.time >= 2.8,
        };
        if done {
            self.rest = run.kind.rest();
            self.run = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planes::PLANES;
    use glam::Vec3;

    #[test]
    fn cobra_separates_attitude_from_momentum_and_recovers() {
        for plane in PLANES.iter().filter(|p| p.maneuver == Maneuver::Cobra) {
            for hz in [30, 60, 120] {
                let mut f = Flight::new(Vec3::Y * 1500., Vec3::NEG_Z, 155.);
                f.toggle(plane, 1500., 22., 0.);
                assert_eq!(f.status(plane, 1500., 22.), Status::Active);
                for frame in 0..4 * hz {
                    f.step(plane, &Stick::default(), 1. / hz as f32);
                    assert!(f.velocity.z < -70. && f.turn.is_normalized());
                    if frame == 13 * hz / 10 {
                        assert!(f.forward().y > 0.85 && f.forward().z > 0.);
                        assert!(f.alpha().to_degrees() > 105.);
                        assert!((1.5..5.).contains(&f.load()));
                    }
                }
                assert!(f.speed() < 130. && f.at.y > 1400.);
                // Slow planes hold their noses a little above where they go.
                assert!(f.alpha().to_degrees().abs() < 12., "{}", f.alpha());
                f.toggle(plane, 1500., 22., 0.);
                assert!(matches!(f.status(plane, 1500., 22.), Status::Cooling(_)));
            }
        }
    }

    #[test]
    fn cobra_rejects_bad_entries_and_cancels_without_snapping() {
        let p = &PLANES[10];
        let mut f = Flight::new(Vec3::Y * 1000., Vec3::NEG_Z, 260.);
        f.toggle(p, 1000., 22., 0.);
        assert!(f.run.is_none());
        f.velocity = Vec3::NEG_Z * 140.;
        f.toggle(p, 20., 22., 0.);
        assert!(f.run.is_none());
        f.toggle(p, 1000., 22., 0.);
        for _ in 0..36 {
            f.step(p, &Stick::default(), 1. / 60.);
        }
        let angle = f.alpha();
        f.toggle(p, 1000., 22., 0.);
        assert!(angle > 0.5 && (angle - f.alpha()).abs() < 1e-5);
        for _ in 0..60 {
            f.step(p, &Stick::default(), 1. / 60.);
        }
        assert!(f.alpha().abs() < 0.15);
    }

    #[test]
    fn roll_and_break_follow_the_selected_side() {
        for plane in &PLANES {
            for side in [-1., 1.] {
                let mut f = Flight::new(Vec3::Y * 1200., Vec3::NEG_Z, plane.cruise);
                f.toggle(plane, 1200., 22., side);
                let mut roll = 0.;
                for _ in 0..300 {
                    f.step(plane, &Stick::default(), 1. / 60.);
                    roll -= f.rates.z / 60.;
                }
                match plane.maneuver {
                    Maneuver::Roll => assert!((roll * side - TAU).abs() < 0.12),
                    Maneuver::Break => assert!(f.forward().x * side > 0.18),
                    _ => continue,
                }
                assert!(f.run.is_none());
            }
        }
    }

    #[test]
    fn loop_consumes_boost_and_comes_back_around() {
        let plane = &PLANES[8];
        for altitude in [700., 1700., 2600.] {
            for speed in [195., 240., 310., 320.] {
                let mut f = Flight::new(Vec3::Y * altitude, Vec3::NEG_Z, speed);
                f.toggle(plane, altitude, 22., 0.);
                let mut peak = altitude;
                let mut inverted = false;
                let mut used = 0.;
                for _ in 0..2640 {
                    let stick = f.step(plane, &Stick::default(), 1. / 120.);
                    if stick.boost {
                        used += 1. / 120.;
                    }
                    peak = f.at.y.max(peak);
                    inverted |= f.up().y < -0.95;
                }
                assert!(peak > altitude + 700.);
                assert!(f.velocity.angle_between(Vec3::NEG_Z).to_degrees() < 2.5, "{altitude} {speed}");
                assert!(inverted && used < LOOP_FUEL);
            }
        }
    }
}
