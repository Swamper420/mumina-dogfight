//! Along with our own missile, while the key is held.

use dogfight_rules::message::MissileNow;
use dogfight_rules::smooth;
use glam::{Vec2, Vec3, vec2};

use crate::controls::Pad;
use crate::game::Game;
use crate::gfx::text::Font::{Mono, Title};
use crate::gfx::ui::Align::{Left, Middle, Right};
use crate::gfx::ui::{Color, Page};

/// Seconds to look at where it hit.
const STAY: f32 = 1.7;

pub struct Ride {
    pub id: u16,
    at: Vec3,
    way: Vec3,
    speed: f32,
    /// Seconds since it was there.
    gone: f32,
}

impl Game {
    /// The last of our missiles that still flies.
    pub fn own_missile(&self) -> Option<MissileNow> {
        self.launches.flown.iter().filter(|m| m.known).map(|m| m.now).rfind(|m| m.from == self.me)
    }

    /// Whether the camera sits in our own cockpit.
    pub fn inside(&self) -> bool {
        self.camera.inside && self.ride.is_none() && !self.replay.plays()
    }

    /// Move the camera with the missile. False when there is none, or nobody wants to see it.
    pub fn follow_missile(&mut self, seconds: f32) -> bool {
        let fighting = self.stage.fighting();
        let wants = fighting && (self.controls.key(&["z", "b"]) || self.controls.pad(Pad::Ride));
        let had = self.ride.is_some();
        self.ride.take_if(|ride| !wants || ride.gone > STAY);
        let me = self.me;
        let own = || self.launches.flown.iter().filter(|m| m.known).map(|m| m.now).filter(|m| m.from == me);
        let now = match &self.ride {
            Some(ride) => own().find(|m| m.id == ride.id),
            None if wants && !had => own().next_back(),
            None => None,
        };
        if let Some(m) = now {
            let way = m.velocity.normalize_or(Vec3::X);
            self.ride = Some(Ride { id: m.id, at: m.at, way, speed: m.velocity.length(), gone: 0. });
        } else if let Some(ride) = &mut self.ride {
            ride.gone += seconds;
        }
        let Some(ride) = &self.ride else {
            if had {
                self.camera.jump(&self.flight);
            }
            return false;
        };
        if ride.gone > 0. {
            // Back off, or there would be nothing but fire.
            let ground = self.gfx.land.surface(self.camera.view.eye) + 4.;
            self.camera.back_off(ride.at, ride.way, ground, seconds);
        } else {
            self.camera.ride(ride.at, ride.way, self.settings.miku, !had, seconds);
        }
        true
    }

    pub fn ride_page(&self, page: &mut Page) {
        let Some(ride) = &self.ride else {
            return;
        };
        let size = page.size;
        let color = Color::HUD;
        // The corners of a small screen.
        let half = vec2(size.x * 0.36, size.y * 0.33);
        for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            let corner = size / 2. + vec2(x, y) * half;
            page.line(corner, corner - vec2(x * 34., 0.), 1.8, color.fade(0.8));
            page.line(corner, corner - vec2(0., y * 34.), 1.8, color.fade(0.8));
        }
        let top = size / 2. - half;
        if !((self.now / 400.) as u64).is_multiple_of(2) {
            page.disc(top + vec2(20., 20.), 5., Color::RED);
        }
        page.text(top + vec2(34., 26.), 17., Left, color, Title, "MISSILE CAMERA");
        if ride.gone > 0. {
            return;
        }
        let below = size / 2. + half * vec2(1., 1.);
        page.text(below - vec2(14., 14.), 14., Right, color, Mono, &format!("{:.0} KM/H", ride.speed * 3.6));
        let target = self.own_missile().filter(|m| m.id == ride.id).and_then(|m| m.to);
        let Some(target) = target.and_then(|t| self.planes.iter().find(|p| p.slot == t)) else {
            return;
        };
        let far = target.at.distance(ride.at);
        let left = size / 2. + half * vec2(-1., 1.);
        page.text(left + vec2(14., -14.), 14., Left, color, Mono, &format!("{far:.0} M"));
        let (on, deep) = self.camera.view.project(target.at);
        if deep > 1. {
            let at: Vec2 = on * size;
            let box_ = 15. + 60. * smooth(1200., 60., far);
            page.frame(at - box_, Vec2::splat(box_ * 2.), 1.8, Color::RED);
            page.text(at + vec2(0., box_ + 16.), 13., Middle, Color::RED, Title, &self.name_of(target.slot));
        }
    }
}
