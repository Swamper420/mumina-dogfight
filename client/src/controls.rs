//! Keyboard and fingers. The mouse is only for the menu.

use std::collections::{HashMap, HashSet};

use dogfight_rules::flight::Stick;
use glam::{Vec2, vec2};
use mumina_arcade_sdk::{Button, ClientEvent, PointerKind};

/// What a finger started to do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hold {
    Stick { from: Vec2 },
    Pad(Pad),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pad {
    Gun,
    Missile,
    Flare,
    Boost,
    Brake,
    Maneuver,
    Look,
    Menu,
    /// Along with a missile.
    Ride,
}

/// Buttons for thumbs: where from the right and bottom (or the left and top, when negative), and
/// their size, in points.
pub const PADS: [(Pad, Vec2, f32, &str); 9] = [
    (Pad::Gun, vec2(104., 118.), 56., "GUN"),
    (Pad::Missile, vec2(226., 78.), 43., "MISSILE"),
    (Pad::Flare, vec2(222., 184.), 35., "FLARE"),
    (Pad::Boost, vec2(88., 246.), 43., "BOOST"),
    (Pad::Maneuver, vec2(330., 166.), 41., ""),
    (Pad::Brake, vec2(322., 66.), 33., "BRAKE"),
    (Pad::Look, vec2(-128., -36.), 22., "VIEW"),
    (Pad::Menu, vec2(-52., -36.), 26., "MENU"),
    (Pad::Ride, vec2(-196., -36.), 22., "CHASE"),
];

pub fn pad_at(place: Vec2, size: Vec2) -> Vec2 {
    vec2(if place.x < 0. { -place.x } else { size.x - place.x }, if place.y < 0. { -place.y } else { size.y - place.y })
}

/// How far a thumb moves for full deflection, in points.
pub const STICK: f32 = 74.;

#[derive(Default)]
pub struct Controls {
    /// In points.
    pub mouse: Option<Vec2>,
    /// Smoothed keyboard inputs, right and up, plus rudder.
    axes: Vec2,
    rudder: f32,
    held: HashSet<String>,
    fingers: HashMap<u32, (Hold, Vec2)>,
    /// Since the last picture.
    pub pressed: Vec<String>,
    pub taps: Vec<Vec2>,
    /// Where the mouse button or a finger is held in the menu.
    pub drag: Option<Vec2>,
    pads: Vec<Pad>,
    /// Pixels in a point, and size in points.
    pub scale: f32,
    pub size: Vec2,
    /// Fingers steer instead of pressing buttons in the menu.
    pub flying: bool,
}

impl Controls {
    pub fn hear(&mut self, event: &ClientEvent) {
        match event {
            ClientEvent::Pointer { id, kind, x, y, button } => {
                let at = vec2(*x, *y) / self.scale.max(0.01);
                if *id == 0 {
                    self.mouse(*kind, at, *button);
                } else {
                    self.finger(*id, *kind, at);
                }
            }
            ClientEvent::Key { down, repeat, key, .. } => {
                if *down {
                    self.held.insert(key.clone());
                    if !repeat {
                        self.pressed.push(key.clone());
                    }
                } else {
                    self.held.remove(key);
                }
            }
            ClientEvent::Focus(false) => self.let_go(),
            _ => {}
        }
    }

    pub fn let_go(&mut self) {
        self.held.clear();
        self.fingers.clear();
        self.axes = Vec2::ZERO;
        self.rudder = 0.;
    }

    /// Keys are on or off, but a short touch should only move the nose a little.
    pub fn step(&mut self, seconds: f32) {
        let key = |name: &str| f32::from(u8::from(self.held.contains(name)));
        let goal = vec2(key("ArrowRight") - key("ArrowLeft"), key("ArrowUp") - key("ArrowDown"));
        let roll = (goal.x + key("d") - key("a")).clamp(-1., 1.);
        let slide = |now: f32, goal: f32, pull_pace: f32, release_pace: f32| {
            // Smooth, deliberate pull-in with crisp release/reversal for steady aiming.
            let pace = if goal * now > 0. || now == 0. { pull_pace } else { release_pace };
            now + (goal - now).clamp(-pace * seconds, pace * seconds)
        };
        self.axes = vec2(slide(self.axes.x, roll, 5.6, 16.), slide(self.axes.y, goal.y, 4.2, 14.));
        self.rudder = slide(self.rudder, key("e") - key("q"), 5.0, 14.);
    }

    /// The thumb and keys directly control roll and pitch. Give the centre
    /// of the stick finer control for small aiming corrections.
    pub fn flight_stick(&self, climb: bool) -> Stick {
        let axes = self.stick().map_or_else(
            || {
                let curve = |v: f32, linear: f32| v * (linear + (1. - linear) * v.abs());
                vec2(curve(self.axes.x, 0.45), curve(self.axes.y, 0.35))
            },
            |(from, to)| {
                let pull = ((to - from) * vec2(1., -1.) / STICK).clamp_length_max(1.);
                pull * (0.35 + 0.65 * pull.length())
            },
        );
        let yaw = self.rudder * (0.5 + 0.5 * self.rudder.abs());
        Stick { roll: axes.x * 0.76, pitch: if climb { axes.y } else { -axes.y }, yaw, ..Stick::default() }
    }

    fn mouse(&mut self, kind: PointerKind, at: Vec2, button: Button) {
        self.mouse = (kind != PointerKind::Gone && !self.flying).then_some(at);
        if kind == PointerKind::Down && button == Button::Left && !self.flying {
            self.taps.push(at);
        }
        self.slide(kind, at, button == Button::Left);
    }

    fn slide(&mut self, kind: PointerKind, at: Vec2, holds: bool) {
        self.drag = match kind {
            _ if self.flying => None,
            PointerKind::Down if holds => Some(at),
            PointerKind::Move => self.drag.map(|_| at),
            PointerKind::Down => self.drag,
            _ => None,
        };
    }

    fn finger(&mut self, id: u32, kind: PointerKind, at: Vec2) {
        self.slide(kind, at, true);
        match kind {
            PointerKind::Down => {
                self.taps.push(at);
                let pad = PADS.iter().find(|(_, place, size, _)| pad_at(*place, self.size).distance(at) < size * 1.2);
                let hold = match pad {
                    _ if !self.flying => Hold::Nothing,
                    Some((pad, ..)) => {
                        self.pads.push(*pad);
                        Hold::Pad(*pad)
                    }
                    None if at.x < self.size.x * 0.55 => Hold::Stick { from: at },
                    None => Hold::Nothing,
                };
                self.fingers.insert(id, (hold, at));
            }
            PointerKind::Move => {
                if let Some(finger) = self.fingers.get_mut(&id) {
                    finger.1 = at;
                    // The stick follows a thumb that wanders off.
                    if let Hold::Stick { from } = &mut finger.0 {
                        let pull = at - *from;
                        *from += pull - pull.clamp_length_max(STICK * 1.15);
                    }
                }
            }
            PointerKind::Up | PointerKind::Gone => {
                self.fingers.remove(&id);
            }
        }
    }

    pub fn key(&self, names: &[&str]) -> bool {
        names.iter().any(|name| self.held.contains(*name))
    }

    pub fn pad(&self, pad: Pad) -> bool {
        self.fingers.values().any(|(hold, _)| *hold == Hold::Pad(pad))
    }

    /// Was one of these keys or this button pressed since the last picture?
    pub fn hit(&self, names: &[&str], pad: Option<Pad>) -> bool {
        self.pressed.iter().any(|key| names.contains(&key.as_str())) || pad.is_some_and(|pad| self.pads.contains(&pad))
    }

    /// Where the thumb pulls the stick from and to.
    pub fn stick(&self) -> Option<(Vec2, Vec2)> {
        self.fingers.values().find_map(|(hold, at)| match hold {
            Hold::Stick { from } => Some((*from, *at)),
            _ => None,
        })
    }

    pub fn gun(&self) -> bool {
        self.pad(Pad::Gun) || self.key(&["Space"])
    }

    /// Forget what was pressed.
    pub fn done(&mut self) {
        self.pressed.clear();
        self.taps.clear();
        self.pads.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finger(id: u32, kind: PointerKind, x: f32, y: f32) -> ClientEvent {
        ClientEvent::Pointer { id, kind, x, y, button: Button::Left }
    }

    #[test]
    fn arrows_build_up_and_the_mouse_does_nothing_in_flight() {
        let key = |down, key: &str| ClientEvent::Key { down, repeat: false, key: key.into(), text: String::new() };
        let mut controls = Controls { scale: 1., size: vec2(1000., 500.), flying: true, ..Controls::default() };
        controls.hear(&key(true, "ArrowLeft"));
        controls.step(0.05);
        assert!(controls.axes.x < -0.1 && controls.axes.x > -0.4, "{}", controls.axes);
        for _ in 0..20 {
            controls.step(0.05);
        }
        assert_eq!(controls.axes, vec2(-1., 0.));
        controls.hear(&key(false, "ArrowLeft"));
        for _ in 0..5 {
            controls.step(0.05);
        }
        assert_eq!(controls.axes, Vec2::ZERO);
        controls.hear(&finger(0, PointerKind::Down, 10., 10.));
        assert!(controls.mouse.is_none() && controls.taps.is_empty() && !controls.gun());
    }

    #[test]
    fn keyboard_pitch_has_fine_center_control_and_reaches_full_deflection() {
        let key = |down, key: &str| ClientEvent::Key { down, repeat: false, key: key.into(), text: String::new() };
        let mut controls = Controls { scale: 1., size: vec2(1000., 500.), flying: true, ..Controls::default() };
        controls.hear(&key(true, "ArrowDown"));
        controls.step(0.05);
        let tap = controls.flight_stick(false).pitch;
        assert!(tap > 0.05 && tap < 0.15, "short tap should give fine pitch adjustment: {tap}");
        for _ in 0..20 {
            controls.step(0.05);
        }
        assert_eq!(controls.flight_stick(false).pitch, 1.);
    }

    #[test]
    fn thumb_roll_and_pitch_are_independent_and_release_to_neutral() {
        let mut controls = Controls { scale: 1., size: vec2(1000., 500.), flying: true, ..Controls::default() };
        controls.hear(&finger(1, PointerKind::Down, 200., 300.));
        controls.hear(&finger(1, PointerKind::Move, 200. + STICK, 300.));
        let bank = controls.flight_stick(false);
        assert!(bank.roll > 0. && bank.pitch == 0. && bank.yaw == 0.);
        controls.hear(&finger(1, PointerKind::Move, 200., 300. + STICK));
        assert_eq!(controls.flight_stick(false).pitch, 1.);
        assert_eq!(controls.flight_stick(true).pitch, -1.);
        assert_eq!(controls.flight_stick(false).roll, 0.);
        controls.hear(&finger(1, PointerKind::Up, 200., 300. + STICK));
        assert_eq!(controls.flight_stick(false), Stick::default());
    }

    #[test]
    fn holding_the_maneuver_pad_does_not_cancel_it_next_frame() {
        let mut controls = Controls { scale: 1., size: vec2(1200., 560.), flying: true, ..Controls::default() };
        controls.hear(&finger(1, PointerKind::Down, 870., 394.));
        assert!(controls.hit(&["j"], Some(Pad::Maneuver)));
        controls.done();
        assert!(controls.pad(Pad::Maneuver));
        assert!(!controls.hit(&["j"], Some(Pad::Maneuver)));
    }

    #[test]
    fn two_thumbs_steer_and_shoot() {
        let mut controls = Controls { scale: 2., size: vec2(1000., 500.), flying: true, ..Controls::default() };
        controls.hear(&finger(1, PointerKind::Down, 300., 600.));
        controls.hear(&finger(1, PointerKind::Move, 340., 600.));
        assert_eq!(controls.stick(), Some((vec2(150., 300.), vec2(170., 300.))));
        controls.hear(&finger(2, PointerKind::Down, 2000. - 208., 1000. - 236.));
        assert!(controls.gun());
        controls.hear(&finger(2, PointerKind::Up, 1800., 764.));
        assert!(!controls.gun());
        controls.hear(&finger(3, PointerKind::Down, 2000. - 452., 1000. - 156.));
        assert!(controls.hit(&[], Some(Pad::Missile)));
        controls.done();
        assert!(!controls.hit(&[], Some(Pad::Missile)));
    }
}
