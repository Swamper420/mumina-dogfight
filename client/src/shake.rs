//! What flying does to the pilot's head: it hangs on a spring and gets pushed around by the
//! forces of the flight, and trembles where the ride is rough.

use dogfight_rules::flight::{Flight, GRAVITY, sound_speed};
use dogfight_rules::smooth;
use glam::{Vec3, vec3};

/// What makes the ride rough besides the flight itself.
#[derive(Clone, Copy, Default)]
pub struct Rough {
    /// Metres of air below.
    pub height: f32,
    pub brake: bool,
    pub shooting: bool,
    /// 1 is about to fall apart.
    pub damage: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Sway {
    /// Metres to the right, up and back, as the plane sees it.
    pub shift: Vec3,
    /// Radians up, to the left and to the left side.
    pub turn: Vec3,
}

#[derive(Default)]
pub struct Shake {
    clock: f32,
    head: Vec3,
    pace: Vec3,
    /// Tilt of the head, and how fast it changes.
    tilt: Vec3,
    tilting: Vec3,
    force: Vec3,
    last: Option<Vec3>,
    /// From 0 to 1, after something loud. Fades by itself.
    shock: f32,
    rumble: f32,
    fast: f32,
}

/// Uneven waves between -1 and 1, about `pace` of them in a second.
fn noise(clock: f32, pace: f32, seed: f32) -> f32 {
    let t = clock * pace * std::f32::consts::TAU;
    ((t + seed).sin() + (t * 1.618 + seed * 2.7).sin() * 0.7 + (t * 2.41 + seed * 5.1).sin() * 0.45) / 2.15
}

fn noises(clock: f32, pace: f32, seed: f32) -> Vec3 {
    vec3(noise(clock, pace, seed), noise(clock, pace * 0.93, seed + 11.), noise(clock, pace * 1.09, seed + 23.))
}

impl Shake {
    /// Something loud nearby.
    pub fn shock(&mut self, strength: f32) {
        self.shock = self.shock.max(strength.min(1.));
    }

    /// Push the head, in metres per second to the right, up and back.
    pub fn kick(&mut self, push: Vec3) {
        self.pace = (self.pace + push).clamp_length_max(9.);
        self.tilting += vec3(push.y + push.z * 0.4, -push.x * 0.5, -push.x) * 0.06;
    }

    /// How badly things are being shaken right now, from 0 to 1.
    pub fn jolt(&self) -> f32 {
        (self.shock + self.rumble * 0.22).min(1.)
    }

    /// The same without what is over at once.
    pub fn rumble(&self) -> f32 {
        self.rumble.min(1.)
    }

    pub fn calm(&mut self) {
        *self = Self { clock: self.clock, ..Self::default() };
    }

    /// Time passes while the player only watches.
    pub fn watch(&mut self, seconds: f32) -> Vec3 {
        self.clock += seconds;
        self.shock *= (-2.6 * seconds).exp();
        noises(self.clock, 8., 1.) * self.shock * self.shock * 0.028
    }

    pub fn ride(&mut self, flight: &Flight, rough: Rough, seconds: f32) -> Sway {
        if seconds <= 0. {
            return self.sway();
        }
        self.clock += seconds;
        self.shock *= (-2.9 * seconds).exp();

        // Specific force in the cockpit, relative to sitting upright at one g.
        let before = self.last.replace(flight.velocity).unwrap_or(flight.velocity);
        let force = (flight.velocity - before) / seconds + Vec3::Y * GRAVITY;
        let felt = flight.turn.inverse() * force - Vec3::Y * GRAVITY;
        let felt = felt.clamp_length_max(14. * GRAVITY) / GRAVITY;
        self.force += (felt - self.force) * (1. - (-13. * seconds).exp());

        // The head lags behind, sinks, comes back too far and settles.
        let goal = -self.force * vec3(0.085, 0.085, 0.16);
        let nod =
            vec3(-self.force.y * 0.0042, 0., 0.) + vec3(0., flight.rates.y, flight.rates.z) * vec3(0., 0.02, 0.022);
        let steps = (seconds / 0.008).ceil().max(1.);
        let dt = seconds / steps;
        for _ in 0..steps as u32 {
            self.pace += ((goal - self.head) * 150. - self.pace * 9.5) * dt;
            self.head += self.pace * dt;
            self.tilting += ((nod - self.tilt) * 170. - self.tilting * 11.) * dt;
            self.tilt += self.tilting * dt;
        }
        self.head = self.head.clamp_length_max(1.9);
        self.tilt = self.tilt.clamp_length_max(0.12);

        let speed = flight.speed();
        self.fast = smooth(150., 430., speed);
        let pull = flight.load().abs();
        // Air that lets go of the wings, first a flutter and then a hammering.
        let mut rumble = smooth(4.5, 10.5, pull) * 0.85;
        rumble += (1. - (speed - sound_speed(flight.at.y)).abs() / 24.).max(0.) * 0.55;
        rumble += smooth(130., 12., rough.height) * self.fast * 0.42;
        rumble += (flight.power - 1.).max(0.) * 0.16;
        rumble += smooth(105., 72., speed) * 0.5;
        // Shortly before the stall the air tears at the wings.
        rumble += smooth(0.6, 1., flight.strain()) * smooth(60., 160., speed) * 0.6;
        rumble += flight.high_g() * 0.55;
        rumble += flight.buffet() * 0.50;
        rumble += flight.sputter() * 0.45;
        rumble += if rough.brake { smooth(90., 260., speed) * 0.45 } else { 0. };
        rumble += if rough.shooting { 0.42 } else { 0. };
        rumble += rough.damage * rough.damage * 0.4;
        self.rumble += (rumble.min(1.7) - self.rumble) * (1. - (-9. * seconds).exp());
        self.sway()
    }

    fn sway(&self) -> Sway {
        let shock = self.shock * self.shock;
        let t = self.clock;
        // Bumps come in gusts, not evenly.
        let gusts = 0.65 + 0.35 * noise(t, 1.3, 4.);
        let rough = self.rumble * gusts;
        let fine = noises(t, 13., 1.);
        let coarse = noises(t, 5.5, 7.);
        Sway {
            shift: self.head + (fine * 0.09 + coarse * 0.10) * rough + coarse * shock * 0.75,
            turn: self.tilt
                + (fine * 0.0021 + coarse * 0.0027) * rough
                + coarse * vec3(1., 1., 1.7) * shock * 0.036
                + noises(t, 0.35, 2.) * 0.0022 * self.fast,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dogfight_rules::flight::Stick;
    use dogfight_rules::planes::PLANES;

    /// The furthest the head goes, and the most it turns, in a flight of three seconds.
    fn fly(stick: Stick, rate: f32) -> (Vec3, f32) {
        let mut flight = Flight::new(Vec3::Y * 2000., Vec3::NEG_Z, 260.);
        let mut shake = Shake::default();
        let (mut most, mut turn) = (Vec3::ZERO, 0_f32);
        for _ in 0..(3. * rate) as u32 {
            flight.step(&PLANES[0], &stick, 1. / rate);
            let sway = shake.ride(&flight, Rough { height: 2000., ..Rough::default() }, 1. / rate);
            assert!(sway.shift.is_finite() && sway.turn.is_finite());
            most = most.max(sway.shift.abs());
            turn = turn.max(sway.turn.length());
        }
        (most, turn)
    }

    #[test]
    fn hard_turns_push_the_head_down_and_calm_flight_does_not() {
        let (calm, calm_turn) = fly(Stick { throttle: 0.8, ..Stick::default() }, 60.);
        let (hard, hard_turn) = fly(Stick { throttle: 0.8, pitch: 1., ..Stick::default() }, 60.);
        assert!(calm.length() < 0.25 && calm_turn < 0.012, "{calm} {calm_turn}");
        assert!(hard.y > 0.35 && hard_turn > calm_turn * 2., "{hard} {hard_turn}");
        assert!(hard.length() < 2.6 && hard_turn < 0.14, "{hard} {hard_turn}");
    }

    #[test]
    fn it_feels_the_same_at_any_frame_rate() {
        let stick = Stick { throttle: 1., boost: true, pitch: 0.8, ..Stick::default() };
        let (slow, _) = fly(stick, 30.);
        let (fast, _) = fly(stick, 540.);
        assert!((slow - fast).length() < 0.35, "{slow} {fast}");
    }
}
