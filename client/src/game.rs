//! Puts it all together: our own flight, the others, what happens and what it looks like.

use std::cell::Cell;
use std::collections::HashMap;

use dogfight_rules::flight::{Flight, Stick, steer};
use dogfight_rules::land::Map;
use dogfight_rules::message::{Ace, Mode, Pilot, Pose, Settings, Slot, Stage, ToClient, ToServer, doing, pack, unpack};
use dogfight_rules::planes::{Plane, plane};
use dogfight_rules::{EDGE, gun, lead, missile, smooth};
use glam::{Quat, Vec2, Vec3, vec2, vec3};
use mumina_arcade_sdk::{ClientEvent, ClientGame, ClientStart, Screen, Wake, client};

use crate::battlefield::Battle;
use crate::camera::Camera;
use crate::controls::{Controls, Pad, STICK};
use crate::effects::{Effects, flame, vapour};
use crate::gfx::assets::MISSILE;
use crate::gfx::ui::Page;
use crate::gfx::{self, Bend, Gfx, Lamp, Mood, Quality, Shot, Thing};
use crate::news::News;
use crate::prefs::Prefs;
use crate::replay::Replay;
use crate::ride::Ride;
use crate::scenery;
use crate::shake::Rough;
use crate::sound::{Cue, Say, Sounds};
use crate::surfaces::{self, Surfaces};
use crate::sync::{Seen, Sync};
use crate::weather::{self, Weather};

const WIND: Vec3 = vec3(4., 0., 2.);
/// Seconds of afterburner, and until it is full again.
pub const FUEL: f32 = 9.;
const REFUEL: f32 = 14.;
/// Keys know no half strength, and nobody wants a barrel roll for each touch.
const ROLL: f32 = 0.52;
/// Gas without any key: about the speed at which planes turn best.
const GLIDE: f32 = 0.62;
const HERE_MS: f64 = 33.;

pub const BLUE: Vec3 = vec3(0.05, 0.26, 0.85);
pub const RED: Vec3 = vec3(0.80, 0.045, 0.03);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Doing {
    Menu,
    Fly,
    Dead { by: Option<Slot>, at: Vec3, since: f64 },
}

pub struct Game {
    pub gfx: Gfx,
    pub page: Option<Page>,
    pub sounds: Sounds,
    pub effects: Effects,
    pub sync: Sync,
    pub controls: Controls,
    pub camera: Camera,
    pub prefs: Prefs,
    pub news: News,
    pub screen: Screen,
    pub touch: bool,

    pub me: Slot,
    pub pilots: Vec<Pilot>,
    pub settings: Settings,
    pub host: Slot,
    pub stage: Stage,
    pub aces: Vec<Ace>,

    pub doing: Doing,
    pub flight: Flight,
    pub stick: Stick,
    pub health: f32,
    pub missiles: f32,
    pub flares: f32,
    pub fuel: f32,
    /// Of the gun, from 0 to 1. Once too hot it has to cool down.
    pub heat: f32,
    pub jammed: bool,
    pub firing: bool,
    pub target: Option<Slot>,
    /// Seconds in the sight.
    pub lock: f32,
    launched: f64,
    since_round: f32,
    hits: HashMap<Slot, u8>,
    hits_sent: f64,
    here_sent: f64,
    /// Since when the server doesn't have us in the air.
    missing: Option<f64>,
    missile_ids: Vec<u16>,

    /// In ms.
    pub now: f64,
    pub planes: Vec<Seen>,
    pub show_scores: bool,
    /// Show how loud it is until then.
    pub volume_until: f64,
    pub menu_plane: f32,
    /// The row of the menu that the arrow keys change. 0 are the planes.
    pub menu_row: usize,
    /// Rows drawn so far.
    pub menu_rows: Cell<usize>,
    pub grey: f32,
    pub red: f32,
    slow: f32,
    pub battle: Battle,
    pub weather: Weather,
    pub replay: Replay,
    /// The missile that the camera follows.
    pub ride: Option<Ride>,
    pub surfaces: Surfaces,
    /// Who is faster than sound.
    pub ahead: HashMap<Slot, bool>,
    still: Vec<(usize, Thing)>,
    puff_clock: f32,
    #[cfg(feature = "demo")]
    demo: bool,
    /// No instruments in the picture.
    #[cfg(feature = "demo")]
    bare: bool,
}

/// Where the arrow keys or a thumb point the plane when it flies by itself. Never so steeply that it
/// would tip over and have to roll upright again.
fn key_aim(flight: &Flight, pull: Vec2) -> Vec3 {
    let nose = flight.forward();
    let flat = nose.with_y(0.);
    let ahead = flat.normalize_or(Vec3::X);
    let climbs = nose.y / flat.length().max(0.1);
    // A turn slowly comes back to level.
    let climbs = if pull.x.abs() < 0.02 { climbs } else { climbs * 0.75 };
    let aim = ahead + ahead.cross(Vec3::Y) * pull.x + Vec3::Y * (climbs + pull.y).clamp(-1.3, 1.3);
    aim.normalize_or(nose)
}

/// Like `steer`, but never upside down.
fn easy_steer(flight: &Flight, aim: Vec3, stick: &mut Stick) {
    steer(flight, aim, stick);
    let level = flight.forward().with_y(0.).length().max(0.1);
    // 1 with level wings, 0 with a wing straight down.
    let upright = flight.up().y / level;
    let lower = -flight.right().y.signum();
    let limit = smooth(0.06, 0.30, upright);
    if stick.roll * lower > 0. {
        stick.roll *= limit;
    }
    stick.roll -= lower * (1. - limit) * 0.7;
}

fn tell(message: &ToServer) {
    client::send_bytes(pack(message));
}

impl ClientGame for Game {
    fn start(start: ClientStart) -> Self {
        let touch = start.screen.touch;
        let prefs = Prefs::load(touch);
        #[allow(unused_mut, reason = "only for pictures")]
        let mut gfx = Gfx::new(&start, Quality(prefs.quality));
        let still = scenery::stand(&gfx.land, &gfx.models);
        let battle = Battle::new(&gfx.land);
        #[cfg(feature = "demo")]
        {
            // Behind the hangars and the tower.
            let town = still.get(30).map_or(Vec3::ZERO, |t| t.1.at);
            // From where there is no mountain in the way.
            let ways = (0..16).map(|k| Quat::from_rotation_y(k as f32 * std::f32::consts::FRAC_PI_8) * Vec3::X);
            let worst =
                |way: &Vec3| (1..14).map(|k| gfx.land.surface(town + *way * k as f32 * 100.)).fold(0., f32::max);
            let way = ways.min_by(|a, b| worst(a).total_cmp(&worst(b)));
            gfx.town = (town, way.unwrap_or(Vec3::X));
        }
        let mut camera = Camera::new();
        camera.inside = prefs.inside;
        let mut game = Self {
            gfx,
            page: Some(Page::new()),
            sounds: Sounds::new(),
            effects: Effects::new(),
            sync: Sync::default(),
            controls: Controls::default(),
            camera,
            prefs,
            news: News::default(),
            screen: start.screen,
            touch,
            me: 0,
            pilots: Vec::new(),
            settings: Settings::default(),
            host: 0,
            stage: Stage::Fight { until_ms: 0 },
            aces: Vec::new(),
            doing: Doing::Menu,
            flight: Flight::new(vec3(0., 2500., 0.), Vec3::X, 200.),
            stick: Stick::default(),
            health: 100.,
            missiles: 0.,
            flares: 0.,
            fuel: FUEL,
            heat: 0.,
            jammed: false,
            firing: false,
            target: None,
            lock: 0.,
            launched: 0.,
            since_round: 0.,
            hits: HashMap::new(),
            hits_sent: 0.,
            here_sent: 0.,
            missing: None,
            missile_ids: Vec::new(),
            now: 0.,
            planes: Vec::new(),
            show_scores: false,
            volume_until: 0.,
            menu_plane: 0.,
            menu_row: 0,
            menu_rows: Cell::new(0),
            grey: 0.,
            red: 0.,
            slow: 0.,
            battle,
            weather: Weather::new(),
            replay: Replay::default(),
            ride: None,
            surfaces: Surfaces::default(),
            ahead: HashMap::new(),
            still,
            puff_clock: 0.,
            #[cfg(feature = "demo")]
            demo: false,
            #[cfg(feature = "demo")]
            bare: false,
        };
        game.measure();
        game
    }

    fn event(&mut self, event: ClientEvent) -> Wake {
        self.controls.hear(&event);
        let wake = match event {
            ClientEvent::Frame { now_ms } => {
                self.frame(now_ms);
                Wake::NextFrame
            }
            ClientEvent::Screen(screen) => {
                self.screen = screen;
                self.touch = screen.touch;
                self.gfx.resize(screen);
                self.measure();
                Wake::NextFrame
            }
            ClientEvent::Message(data) => {
                if let Some(message) = unpack::<ToClient>(&data) {
                    self.hear(message);
                }
                Wake::NextFrame
            }
            ClientEvent::Focus(on) => {
                self.sounds.run(on || self.touch);
                Wake::NextFrame
            }
            ClientEvent::Stop => {
                self.prefs.save();
                Wake::Idle
            }
            _ => Wake::NextFrame,
        };
        wake.or_sooner(self.sounds.pump())
    }
}

impl Game {
    /// Letters as large as the screen allows.
    fn measure(&mut self) {
        let size = self.gfx.size();
        let fits = (size.x / 1180.).min(size.y / if self.touch { 560. } else { 660. });
        let scale = if self.touch { fits } else { fits.min(self.screen.scale * 1.7) };
        let scale = scale.max(0.35);
        self.controls.scale = scale;
        self.controls.size = size / scale;
    }

    pub fn pilot(&self, slot: Slot) -> Option<&Pilot> {
        self.pilots.iter().find(|p| p.slot == slot)
    }

    pub fn foe(&self, slot: Slot) -> bool {
        let team = |slot| self.pilot(slot).map(|p| p.team);
        slot != self.me && (self.settings.mode == Mode::Alone || team(slot) != team(self.me))
    }

    pub fn plane(&self) -> &'static Plane {
        plane(self.pilot(self.me).map_or(self.prefs.plane, |p| p.plane))
    }

    pub fn fly(&mut self) {
        tell(&ToServer::Fly { plane: self.prefs.plane });
        self.prefs.save();
    }

    pub fn set(&mut self, settings: Settings) {
        if self.me == self.host && settings.valid() {
            self.settings = settings;
            tell(&ToServer::Set(settings));
        }
    }

    pub fn set_quality(&mut self, quality: u8) {
        self.prefs.quality = quality.min(3);
        self.gfx.set_quality(Quality(self.prefs.quality));
    }

    fn hear(&mut self, message: ToClient) {
        let view = self.camera.view;
        match message {
            ToClient::Welcome { you, .. } => self.me = you,
            ToClient::Roster { pilots, settings, host, stage, sky } => {
                if self.gfx.land.map != settings.map {
                    self.gfx.set_map(settings.map, sky);
                    self.still = scenery::stand(&self.gfx.land, &self.gfx.models);
                    self.battle = Battle::new(&self.gfx.land);
                    self.sync = Sync::default();
                    self.planes.clear();
                    self.replay.forget();
                    self.ride = None;
                    self.weather = Weather::new();
                    self.effects = Effects::new();
                    self.missile_ids.clear();
                    self.hits.clear();
                    self.target = None;
                    self.lock = 0.;
                    self.news = News::default();
                    if self.doing != Doing::Menu {
                        // The old position may now be inside a hill. Wait for a fresh spawn.
                        self.doing = Doing::Menu;
                        self.fly();
                    }
                } else {
                    self.gfx.set_sky(sky);
                }
                self.pilots = pilots;
                self.settings = settings;
                self.host = host;
                if matches!((self.stage, stage), (Stage::Fight { .. }, Stage::Over { .. })) {
                    self.sounds.play(Cue::Kill, 1.2);
                    self.sounds.play(Cue::Deep, 0.8);
                    self.round_ends(stage);
                    self.start_replay();
                } else if matches!((self.stage, stage), (Stage::Over { .. }, Stage::Fight { .. })) {
                    self.replay.forget();
                    self.effects.clean();
                }
                self.stage = stage;
            }
            ToClient::World(world) => {
                let here = world.planes.iter().find(|p| p.slot == self.me);
                if let Some(here) = here {
                    self.health = f32::from(here.health);
                    self.missing = None;
                } else if self.doing == Doing::Fly {
                    self.missing.get_or_insert(self.now);
                }
                self.sync.hear(world, self.now);
            }
            ToClient::Up { slot, pose } if slot == self.me => self.take_off(&pose),
            ToClient::Up { .. } => {}
            ToClient::Down { slot, by, weapon, at, velocity } => {
                let mut at = at;
                if slot == self.me {
                    at = self.flight.at;
                    self.effects.wreck(at, self.flight.velocity);
                    self.camera.shake.shock(1.);
                    self.doing = Doing::Dead { by: by.filter(|by| *by != self.me), at, since: self.now };
                    self.sounds.gun(0.);
                    self.sounds.warn(0., 0.);
                } else {
                    let seen = self.planes.iter().find(|p| p.slot == slot);
                    at = seen.map_or(at, |p| p.at);
                    self.effects.wreck(at, velocity);
                }
                if at.y < 25. && self.gfx.land.ground(at.x, at.z) < 0. {
                    self.effects.splash(at.with_y(0.), 2.6);
                } else if at.y < self.gfx.land.surface(at) + 14. {
                    self.effects.scorch(at, 28.);
                }
                if let Some(by) = by.filter(|by| *by != slot) {
                    let velocity = if slot == self.me { self.flight.velocity } else { velocity };
                    self.replay.caught(self.now, (by, slot), weapon, at, velocity);
                }
                self.sounds.play_at(Cue::Boom, 1.5, at, &view);
                self.sounds.play_at(Cue::Far, 1.8, at, &view);
                self.felt(at, 1.);
                self.down_news(slot, by, weapon);
            }
            ToClient::Hurt { by, health, .. } => {
                let hard = self.health - f32::from(health);
                self.health = f32::from(health);
                self.red = (self.red + hard * 0.025).min(1.);
                self.camera.shake.shock(0.35 + hard * 0.02);
                let from = self.planes.iter().find(|p| p.slot == by).map_or(Vec3::ZERO, |p| p.at - self.flight.at);
                let away = self.flight.turn.inverse() * -from.normalize_or(Vec3::Y);
                self.camera.shake.kick(away * (1.2 + hard * 0.09).min(6.));
                self.sounds.play(Cue::Hurt, (0.3 + hard * 0.02).min(1.2));
                self.sounds.play(Cue::Hit, 0.4);
                self.sounds.play(Cue::Static, 0.5);
                self.battle.hurt(hard);
                if let Some(from) = self.planes.iter().find(|p| p.slot == by) {
                    self.news.hurt_from = Some((from.at, 1.4));
                }
            }
            ToClient::Hurting { weapon, .. } => self.hit_news(weapon),
            ToClient::Boom { at } => {
                self.effects.explosion(at, Vec3::ZERO, 0.62);
                if self.gfx.land.surface(at) + 12. > at.y && self.gfx.land.ground(at.x, at.z) < 0. {
                    self.effects.splash(at.with_y(0.), 1.6);
                } else if self.gfx.land.surface(at) + 7. > at.y {
                    self.effects.scorch(at, 11.);
                }
                self.sounds.play_at(Cue::Crack, 1.6, at, &view);
                self.sounds.play_at(Cue::Boom, 0.7, at, &view);
                let far = at.distance(view.eye);
                let near = smooth(420., 20., far);
                self.felt(at, 0.62);
                let away = self.flight.turn.inverse() * (self.flight.at - at).normalize_or(Vec3::Y);
                self.camera.shake.kick(away * near * 6.);
            }
            ToClient::Flares { slot } => {
                if slot != self.me
                    && let Some(p) = self.planes.iter().find(|p| p.slot == slot)
                {
                    self.effects.flares(p.at, p.turn, p.velocity);
                    self.sounds.play_at(Cue::Flare, 0.8, p.at, &view);
                }
            }
            ToClient::Aces(aces) => self.aces = aces,
        }
    }

    fn take_off(&mut self, pose: &Pose) {
        self.flight = Flight::new(pose.at, pose.forward(), pose.velocity.length());
        let plane = plane(self.prefs.plane);
        self.doing = Doing::Fly;
        self.missing = None;
        self.health = 100.;
        self.missiles = f32::from(plane.missiles);
        self.flares = f32::from(plane.flares);
        self.fuel = FUEL;
        self.heat = 0.;
        self.jammed = false;
        self.target = None;
        self.lock = 0.;
        self.camera.jump(&self.flight);
        self.battle.calm();
        self.sounds.say(Say::Go, self.now);
    }

    fn frame(&mut self, now: f64) {
        let seconds = ((now - self.now) / 1000.).clamp(0., 0.1) as f32;
        self.now = now;
        self.watch_speed(seconds);
        self.planes = self.sync.planes(now);
        let seconds = self.show_replay(seconds);
        self.controls.flying = self.doing == Doing::Fly;
        self.keys();
        match self.doing {
            Doing::Fly if self.aboard() => self.pilot_plane(seconds),
            _ => {
                self.stick = Stick::default();
                self.firing = false;
                self.lock = 0.;
                self.sounds.gun(0.);
                self.sounds.warn(0., 0.);
            }
        }
        if !self.replay.plays() {
            let own = self.aboard().then(|| self.own());
            self.record(own);
        }
        self.others_shoot(seconds);
        self.move_bullets();
        self.effects.step(&self.gfx.land, WIND, seconds);
        self.effects.catapults(self.gfx.land.map.layout(), self.camera.view.eye, seconds);
        self.move_camera(seconds);
        self.news.step(seconds);
        self.happen(seconds);
        self.weather(seconds);
        self.grey -= self.grey * (seconds * 1.2).min(1.);
        self.red -= self.red * (seconds * 1.6).min(1.);
        self.draw(seconds);
        self.controls.done();
        let music = if !self.prefs.music || !self.prefs.sound {
            0.
        } else if self.doing == Doing::Menu {
            0.34
        } else {
            0.19
        };
        self.sounds.music(music);
        self.sounds.volume(self.prefs.volume);
    }

    /// Slow devices get simpler pictures.
    fn watch_speed(&mut self, seconds: f32) {
        self.slow += (seconds - self.slow) * 0.02;
        if self.prefs.automatic && self.now > 5000. && self.slow > 0.030 && self.prefs.quality > 0 {
            self.set_quality(self.prefs.quality - 1);
            // Time to see whether it helped.
            self.slow = 0.012;
        }
    }

    fn keys(&mut self) {
        let hit = |names: &[&str], pad| self.controls.hit(names, pad);
        let (menu, look, music, target) =
            (hit(&["Escape"], Some(Pad::Menu)), hit(&["v"], Some(Pad::Look)), hit(&["m"], None), hit(&["t"], None));
        let louder = i32::from(hit(&["+", "="], None)) - i32::from(hit(&["-"], None));
        let again = hit(&["Space", "Enter"], None) || !self.controls.taps.is_empty();
        #[cfg(feature = "demo")]
        if hit(&["F9"], None) {
            self.demo = !self.demo;
        }
        #[cfg(feature = "demo")]
        if hit(&["0"], None) {
            self.bare = !self.bare;
        }
        #[cfg(feature = "demo")]
        let views = match self.gfx.land.map {
            Map::Toholampi => [
                (vec3(4550., 180., 6650.), vec3(1., -0.12, 0.58)),
                (vec3(-8000., 235., 2040.), vec3(0.72, -0.09, 0.70)),
                (vec3(-1350., 610., -2450.), vec3(1., -0.24, 0.56)),
                (vec3(3650., 780., 4120.), vec3(-0.4, -0.25, -1.)),
                (vec3(1410., 155., 610.), vec3(0.1, -0.16, -1.)),
                (vec3(2720., 230., -10300.), vec3(-0.23, -0.07, -1.)),
            ],
            Map::Aavasaksa => [
                (vec3(2080., 175., 7170.), vec3(0., -0.07, 1.)),
                (vec3(-4080., 200., 4210.), vec3(0.98, -0.09, 0.22)),
                (vec3(2200., 550., -2900.), vec3(0.25, -0.16, -1.)),
                (vec3(5850., 960., -8900.), vec3(-0.74, -0.29, 1.)),
                (vec3(1050., 360., 3200.), vec3(0.36, -0.19, -1.)),
                (vec3(2780., 80., -3970.), vec3(0., -0.05, -1.)),
            ],
            Map::Island => [
                (vec3(6300., 90., -1100.), vec3(0.25, -0.12, -1.)),
                (vec3(3920., 150., 6900.), vec3(-0.343, -0.07, -0.94)),
                (vec3(-3000., 330., -5200.), vec3(0.5, -0.1, 1.)),
                (vec3(-4300., 2050., 4000.), vec3(0.7, 0., -0.7)),
                (self.gfx.town.0 + self.gfx.town.1 * 1100. + Vec3::Y * 330., -self.gfx.town.1 - Vec3::Y * 0.24),
                (vec3(6300., 13., 500.), vec3(0.25, 0., -1.)),
            ],
        };
        #[cfg(feature = "demo")]
        for (i, (at, way)) in views.into_iter().enumerate() {
            if hit(&[&format!("F{}", i + 1)], None) {
                self.flight = Flight::new(at, way, 230.);
                self.camera.jump(&self.flight);
            }
        }
        #[cfg(feature = "demo")]
        if hit(&["F10"], None) {
            // Nearly as fast as sound.
            self.flight.velocity = self.flight.forward() * 318.;
            self.fuel = FUEL;
        }
        #[cfg(feature = "demo")]
        if hit(&["F11"], None) {
            self.flight = Flight::new(vec3(0., 2150., 0.), vec3(0.4, 0., -1.), 260.);
            self.camera.jump(&self.flight);
        }
        #[cfg(feature = "demo")]
        for (key, sky) in ["1", "2", "3", "4", "6"].into_iter().zip(&dogfight_rules::message::Sky::ALL[1..]) {
            if hit(&[key], None) {
                self.gfx.set_sky(*sky);
                tell(&ToServer::Set(Settings { sky: *sky, ..self.settings }));
            }
        }
        #[cfg(feature = "demo")]
        let film = hit(&["5"], None);
        #[cfg(feature = "demo")]
        let (wreck, flares) = (hit(&["F7"], None), hit(&["F8"], None));
        #[cfg(feature = "demo")]
        if film {
            self.start_replay();
        }
        #[cfg(feature = "demo")]
        if wreck {
            let at = self.flight.at + self.flight.forward() * 420. + self.flight.right() * 60.;
            let at = at.with_y(at.y.max(self.gfx.land.surface(at) + 25.));
            self.effects.wreck(at, self.flight.velocity * 0.8);
            self.felt(at, 1.);
        }
        #[cfg(feature = "demo")]
        if flares {
            let at = self.flight.at + self.flight.forward() * 150.;
            self.effects.flares(at, self.flight.turn, self.flight.velocity * 1.3);
        }
        if menu && self.replay.plays() {
            self.end_replay();
            return;
        }
        self.show_scores = self.controls.key(&["Tab"]);
        if look {
            self.camera.inside = !self.camera.inside;
            self.prefs.inside = self.camera.inside;
        }
        if louder != 0 {
            self.prefs.volume = (i32::from(self.prefs.volume) + louder).clamp(0, 10) as u8;
            self.volume_until = self.now + 1400.;
        }
        if music {
            self.prefs.music = !self.prefs.music;
        }
        if target {
            self.next_target();
        }
        match self.doing {
            Doing::Menu => {}
            Doing::Fly => {
                if menu {
                    self.doing = Doing::Menu;
                    self.controls.let_go();
                    // Nobody flies it any more.
                    tell(&ToServer::Crash);
                } else if self.missing.is_some_and(|since| self.now - since > 700.) {
                    // A new round started.
                    self.missing = Some(self.now);
                    self.fly();
                }
            }
            Doing::Dead { since, .. } => {
                let waited = self.now - since;
                if menu {
                    self.doing = Doing::Menu;
                } else if waited > 5500. || (again && waited > 3550.) {
                    self.doing = Doing::Dead {
                        by: None,
                        at: self.camera.view.eye + self.camera.view.forward * 60.,
                        since: self.now - 4500.,
                    };
                    self.fly();
                }
            }
        }
    }

    fn next_target(&mut self) {
        let mut near: Vec<(Slot, f32)> = self
            .planes
            .iter()
            .filter(|p| self.foe(p.slot))
            .map(|p| (p.slot, self.camera.view.forward.angle_between(p.at - self.flight.at)))
            .collect();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        let now = near.iter().position(|(slot, _)| Some(*slot) == self.target);
        self.target = near.get(now.map_or(0, |i| (i + 1) % near.len().max(1))).map(|n| n.0);
        self.lock = 0.;
    }

    /// Where the player wants to go, and how hard they pull.
    fn aim(&self) -> (Vec3, f32) {
        let flight = &self.flight;
        // Small movements for aiming, large ones for turning.
        let curve = |pull: Vec2| pull * pull.length() * 0.62;
        if let Some((from, to)) = self.controls.stick() {
            let pull = vec2(to.x - from.x, from.y - to.y) / STICK;
            let pull = curve(pull.clamp_length_max(1.));
            return (key_aim(flight, pull), pull.length());
        }
        if self.touch {
            return (flight.forward().with_y(0.).normalize_or(Vec3::X), 0.);
        }
        let arrows = self.controls.arrows * vec2(1., if self.prefs.climb { 1. } else { -1. });
        let pull = curve(arrows.clamp_length_max(1.));
        (key_aim(flight, pull), pull.length())
    }

    /// Phones have no keys for a stick.
    fn easy(&self) -> bool {
        self.touch || self.prefs.easy
    }

    /// Keys are coarse: close to the point to shoot at, the nose drifts there while nobody pulls.
    fn nudge(&self, stick: &mut Stick) {
        let Some((at, far)) = self.pip() else {
            return;
        };
        let local = self.flight.turn.inverse() * (at - self.flight.at).normalize_or(self.flight.forward());
        let off = Vec3::NEG_Z.angle_between(local);
        let help = smooth(0.14, 0.04, off) * smooth(gun::RANGE * 1.25, gun::RANGE * 0.9, far);
        let free = |pull: f32| help * (1. - pull.abs() * 0.85);
        stick.pitch = (stick.pitch + local.y * 7. * free(stick.pitch)).clamp(-1., 1.);
        stick.yaw = (stick.yaw + local.x * 9. * free(stick.yaw)).clamp(-1., 1.);
    }

    /// Keys and thumbs are coarse: close to the point to shoot at, the nose finds it.
    fn helped(&self, aim: Vec3, pull: f32) -> Vec3 {
        let Some((at, far)) = self.pip() else {
            return aim;
        };
        let ideal = (at - self.flight.at).normalize_or(aim);
        let off = self.flight.forward().angle_between(ideal);
        let help =
            smooth(0.15, 0.05, off) * smooth(0.40, 0.10, pull) * smooth(gun::RANGE * 1.25, gun::RANGE * 0.9, far);
        aim.lerp(ideal, help * 0.7).normalize_or(aim)
    }

    fn pilot_plane(&mut self, seconds: f32) {
        self.controls.step(seconds);
        let plane = self.plane();
        let controls = &self.controls;
        let easy = self.easy();
        let (aim, pull) = self.aim();
        let mut aim = self.helped(aim, pull);
        let out = self.flight.at.x.abs().max(self.flight.at.z.abs()) > EDGE + 900.;
        if out {
            aim = (vec3(0., 1500., 0.) - self.flight.at).normalize();
        }
        // Thumbs have no key for more gas.
        let gas = if controls.key(&["w"]) {
            1.
        } else if self.touch {
            0.9
        } else {
            GLIDE
        };
        let mut stick = Stick { throttle: gas, ..Stick::default() };
        if easy || out {
            easy_steer(&self.flight, aim, &mut stick);
            let key = |names: &[&str]| f32::from(u8::from(controls.key(names)));
            let roll = key(&["d"]) - key(&["a"]);
            if roll != 0. {
                stick.roll = roll;
            }
            if controls.hands.y != 0. {
                stick.yaw = controls.hands.y;
            }
        } else {
            // The keys are the stick itself. Without any the plane stays as it is.
            stick.roll = controls.hands.x * ROLL;
            stick.pitch = controls.arrows.y * if self.prefs.climb { 1. } else { -1. };
            stick.yaw = controls.hands.y;
            self.nudge(&mut stick);
        }
        let wants = controls.key(&["Shift"]) || controls.pad(Pad::Boost);
        stick.brake = controls.key(&["Control", "s"]) || controls.pad(Pad::Brake);
        if stick.brake {
            stick.throttle = 0.1;
        }
        let mut trigger = controls.gun();
        let mut rocket = controls.hit(&["f", "r", "Enter"], Some(Pad::Missile));
        let flare = controls.hit(&["x", "c", "g"], Some(Pad::Flare));
        stick.boost = wants && !stick.brake && self.fuel > if self.stick.boost { 0. } else { 1. };
        #[cfg(feature = "demo")]
        if self.demo {
            self.fly_alone(&mut stick, &mut trigger, &mut rocket);
        }
        // Nobody is at war while the scores are up.
        let fighting = matches!(self.stage, Stage::Fight { .. });
        trigger &= fighting;
        rocket &= fighting;
        self.fuel =
            if stick.boost { (self.fuel - seconds).max(0.) } else { (self.fuel + seconds * FUEL / REFUEL).min(FUEL) };
        self.stick = stick;
        for _ in 0..2 {
            self.flight.step(plane, &stick, seconds / 2.);
        }
        let load = self.flight.load();
        self.grey = self.grey.max(smooth(8.2, 13., load) * 0.75);

        self.seek(seconds);
        self.shoot(trigger, seconds);
        if rocket {
            self.launch();
        }
        if flare && self.flares >= 1. {
            self.flares -= 1.;
            tell(&ToServer::Flare);
            self.effects.flares(self.flight.at, self.flight.turn, self.flight.velocity);
            self.sounds.play(Cue::Flare, 0.9);
        }
        let team = (self.settings.mode == Mode::Teams).then(|| self.pilot(self.me).map_or(0, |p| p.team));
        let faster = if self.gfx.land.map.layout().repairs(self.flight.at, team) { 4. } else { 1. };
        self.missiles = (self.missiles + seconds * faster / missile::RELOAD).min(f32::from(plane.missiles));
        self.flares = (self.flares + seconds * faster / missile::FLARE_RELOAD).min(f32::from(plane.flares));

        let nose = self.flight.at + self.flight.forward() * -plane.nose * 0.8;
        let tip = self.flight.at + self.flight.turn * plane.tip;
        let other = self.flight.at + self.flight.turn * (plane.tip * vec3(-1., 1., 1.));
        let land = &self.gfx.land;
        let crashed = [nose, tip, other, self.flight.at].iter().any(|at| at.y < land.surface(*at));
        if crashed {
            tell(&ToServer::Crash);
            // The server answers in a moment.
            self.flight.at.y = self.flight.at.y.max(land.surface(self.flight.at) + 1.);
        }
        if self.now - self.here_sent >= HERE_MS {
            self.here_sent = self.now;
            let flags = (u8::from(stick.boost) * doing::BOOST)
                | (u8::from(self.firing) * doing::FIRE)
                | (u8::from(stick.brake) * doing::BRAKE);
            tell(&ToServer::Here {
                pose: Pose::new(self.flight.at, self.flight.turn, self.flight.velocity),
                doing: flags,
                throttle: (self.flight.power.min(1.) * 100.) as u8,
            });
        }
        let speed = self.flight.speed();
        let loud = if self.camera.inside { 0.5 } else { 0.75 };
        self.sounds.engine(self.flight.power, loud, smooth(120., 420., speed) * 0.5 + smooth(4., 9., load) * 0.25);
        let alarm = self.threat().map_or(0., |far| 1. - (far / 2600.).min(0.99));
        let lock = (self.lock / missile::LOCK_SECONDS).min(1.);
        self.sounds.warn(alarm, if self.missiles >= 1. { lock } else { 0. });
    }

    /// Distance of the nearest missile that follows us.
    pub fn threat(&self) -> Option<f32> {
        let missiles = self.sync.latest()?.missiles.iter().filter(|m| m.to == Some(self.me));
        missiles.map(|m| m.at.distance(self.flight.at)).min_by(f32::total_cmp)
    }

    /// Keep a target, and get a lock on it.
    fn seek(&mut self, seconds: f32) {
        let forward = self.flight.forward();
        let cost = |p: &Seen| {
            let apart = p.at - self.flight.at;
            apart.length() * (0.35 + 2.2 * forward.angle_between(apart))
        };
        let foes = || self.planes.iter().filter(|p| self.foe(p.slot));
        let best = foes().min_by(|a, b| cost(a).total_cmp(&cost(b)));
        let now = foes().find(|p| Some(p.slot) == self.target);
        // Don't jump between two that are about as good.
        let next = match (now, best) {
            (Some(now), Some(best)) if cost(best) * 1.9 > cost(now) => Some(now),
            (_, best) => best,
        };
        let (slot, seen) = (next.map(|p| p.slot), next.map(|p| p.at - self.flight.at));
        if slot != self.target {
            self.target = slot;
            self.lock = 0.;
        }
        let in_sight =
            seen.is_some_and(|apart| apart.length() < missile::RANGE && forward.angle_between(apart) < missile::CONE);
        self.lock = if in_sight {
            (self.lock + seconds).min(missile::LOCK_SECONDS)
        } else {
            (self.lock - seconds * 2.5).max(0.)
        };
    }

    pub fn locked(&self) -> bool {
        self.lock >= missile::LOCK_SECONDS
    }

    fn launch(&mut self) {
        if self.missiles < 1. || self.now - self.launched < f64::from(missile::PAUSE) * 1000. {
            return;
        }
        self.launched = self.now;
        self.missiles -= 1.;
        tell(&ToServer::Missile { at: self.target.filter(|_| self.locked()) });
        // It leaves from one wing.
        let side = if (self.missiles as u32).is_multiple_of(2) { 1. } else { -1. };
        self.sounds.play_from(Cue::Thud, 0.9, side * 0.4);
        self.sounds.play_from(Cue::Launch, 1., side * 0.25);
        self.sounds.say(Say::Fox, self.now);
        self.camera.shake.shock(0.3);
        self.camera.shake.kick(vec3(side * 1.1, 0.9, 0.8));
    }

    /// Where to shoot so that the rounds and the target meet.
    pub fn pip(&self) -> Option<(Vec3, f32)> {
        let target = self.planes.iter().find(|p| Some(p.slot) == self.target)?;
        let far = target.at.distance(self.flight.at);
        let at = lead(self.flight.at, self.flight.velocity, target.at, target.velocity, gun::SPEED);
        (far < gun::RANGE * 1.25).then_some((at, far))
    }

    fn shoot(&mut self, trigger: bool, seconds: f32) {
        self.firing = trigger && !self.jammed;
        self.heat += if self.firing { seconds / gun::HEAT } else { -seconds / 2.3 };
        if self.heat >= 1. {
            self.jammed = true;
        } else if self.heat <= 0.25 {
            self.jammed = false;
        }
        self.heat = self.heat.clamp(0., 1.);
        self.sounds.gun(f32::from(u8::from(self.firing)));
        if !self.firing {
            self.since_round = 0.;
            return;
        }
        let forward = self.flight.forward();
        let from = self.flight.at + self.flight.turn * vec3(0.9, -0.1, self.plane().nose * 0.55);
        // Rounds bend a little towards where they should go.
        let mut way = forward;
        if let Some((at, _)) = self.pip() {
            let ideal = (at - from).normalize_or(forward);
            let off = forward.angle_between(ideal);
            let help = if self.touch { 0.085 } else { 0.065 };
            if off < help * 1.7 {
                way = forward
                    .lerp(ideal, (help / off.max(1e-3)).min(1.) * smooth(help * 1.7, help * 0.8, off))
                    .normalize();
            }
        }
        self.since_round += seconds;
        let mut dice = dogfight_rules::Random(self.now.to_bits() | 1);
        dice.roll();
        while self.since_round > 0. {
            self.camera.shake.kick(vec3(dice.both() * 0.10, dice.both() * 0.10, 0.16));
            self.since_round -= 1. / gun::RATE;
            let spread = dice.ball() * 0.0045;
            let velocity = (way + spread).normalize() * gun::SPEED + self.flight.velocity;
            self.effects.shoot(from + velocity * (self.since_round + 1. / gun::RATE), velocity, true, true);
            self.effects.glow(from + forward * 1.5, self.flight.velocity, 1.7, 0.045, vec3(9., 5.5, 2.4));
            self.effects.light(from + forward * 1.2, self.flight.velocity, 26., 0.05, vec3(16., 9., 3.8));
            self.effects.casing(from - forward * 2.2, self.flight.turn, self.flight.velocity);
        }
    }

    /// Show the rounds of everybody else.
    fn others_shoot(&mut self, seconds: f32) {
        let mut dice = dogfight_rules::Random((self.now * 7.) as u64 | 1);
        dice.roll();
        for p in &self.planes {
            let own = p.slot == self.me && !self.replay.plays();
            if own || p.doing & doing::FIRE == 0 || dice.roll() > seconds * gun::RATE {
                continue;
            }
            let plane = plane(self.pilots.iter().find(|q| q.slot == p.slot).map_or(0, |q| q.plane));
            let from = p.at + p.turn * vec3(0.9, -0.1, plane.nose * 0.55);
            let velocity = (p.forward() + dice.ball() * 0.012).normalize() * gun::SPEED + p.velocity;
            self.effects.shoot(from, velocity, false, true);
            self.effects.glow(from, p.velocity, 2.2, 0.06, vec3(9., 5.5, 2.4));
            if from.distance(self.camera.view.eye) < 260. {
                self.effects.casing(from - p.forward() * 2., p.turn, p.velocity);
            }
            if dice.roll() < 0.3 {
                self.sounds.play_at(Cue::Hit, 0.35, p.at, &self.camera.view);
            }
        }
    }

    fn move_bullets(&mut self) {
        let mut struck = Vec::new();
        let foes: Vec<&Seen> = self.planes.iter().filter(|p| self.foe(p.slot)).collect();
        let size = if self.touch { 9.5 } else { 7.5 };
        // Rounds move at the end of the frame, so look at the way they are about to go.
        self.effects.bullets.retain(|b| {
            if !b.mine || b.age > gun::RANGE / gun::SPEED {
                return true;
            }
            let hit = foes.iter().find(|p| missile::closest(b.at, b.velocity, p.at, p.velocity, 0.034) < size);
            if let Some(p) = hit {
                struck.push((p.slot, p.at, p.velocity));
            }
            hit.is_none()
        });
        for (slot, at, velocity) in struck {
            *self.hits.entry(slot).or_default() += 1;
            let mut dice = dogfight_rules::Random(self.now.to_bits() ^ u64::from(slot) << 7 | 1);
            dice.roll();
            self.effects.hit(at + dice.ball() * 3., velocity);
        }
        if self.now - self.hits_sent > 100. && !self.hits.is_empty() {
            self.hits_sent = self.now;
            for (who, rounds) in self.hits.drain() {
                tell(&ToServer::Hit { who, rounds });
            }
        }
    }

    fn move_camera(&mut self, seconds: f32) {
        let size = self.gfx.size();
        self.camera.view.wide = size.x / size.y.max(1.);
        if self.replay.plays() {
            self.film(seconds);
            self.sounds.engine(0.15, 0.25, 0.25);
            return;
        }
        if self.doing == Doing::Fly {
            if self.follow_missile(seconds) {
                return;
            }
        } else {
            self.ride = None;
        }
        match self.doing {
            Doing::Menu => {
                let (at, _) = self.show_place();
                let angle = (self.now / 1000. * 0.16) as f32 + 2.4;
                // The menu covers the left side.
                self.camera.circle(at, 31., angle, 0.16 + 0.08 * (angle * 0.7).sin(), &self.gfx.land, seconds);
                self.sounds.engine(0.5, 0.22, 0.12);
            }
            Doing::Fly => {
                let plane = self.plane();
                let long = -plane.nose * 2.;
                let ground = self.gfx.land.surface(self.camera.view.eye);
                let below = self.flight.at.y - self.gfx.land.surface(self.flight.at);
                let rough = Rough {
                    height: below,
                    brake: self.stick.brake,
                    shooting: self.firing,
                    damage: 1. - self.health / 100.,
                };
                self.camera.level = self.easy();
                self.camera.strength = f32::from(self.prefs.shake.min(2)) / 2.;
                self.camera.follow(&self.flight, long.max(15.), ground, rough, seconds);
            }
            Doing::Dead { by, at, since } => {
                let killer = by.and_then(|by| self.planes.iter().find(|p| p.slot == by));
                match killer {
                    Some(p) if self.now - since > 1300. => {
                        let (at, forward) = (p.at, p.forward());
                        self.camera.chase(at, forward, seconds);
                    }
                    _ => {
                        let angle = ((self.now - since) / 1000. * 0.25) as f32 + 0.6;
                        let high = self.gfx.land.surface(at) + 25.;
                        self.camera.circle(at.with_y(at.y.max(high)), 85., angle, 0.3, &self.gfx.land, seconds);
                    }
                }
                self.sounds.engine(0., 0., 0.15);
            }
        }
    }

    /// Where the plane in the menu flies.
    pub fn show_place(&self) -> (Vec3, Quat) {
        let angle = (self.now / 1000. * 0.016) as f32 + 2.2;
        let at = match self.gfx.land.map {
            Map::Island => vec3(angle.cos() * 7400., 430., angle.sin() * 7400.),
            Map::Toholampi => vec3(630. + angle.cos() * 1650., 385., -940. + angle.sin() * 1650.),
            Map::Aavasaksa => vec3(3350. + angle.cos() * 2400., 510., -5700. + angle.sin() * 2400.),
        };
        let way = vec3(-angle.sin(), 0.02, angle.cos());
        let at = at.with_y(at.y.max(self.gfx.land.surface(at) + 220.));
        (at, gfx::towards(way) * Quat::from_rotation_z(-0.14))
    }

    fn sun_shows(&self) -> f32 {
        let eye = self.camera.view.eye;
        let mut clear: f32 = 1.;
        for k in 1..60 {
            let at = eye + self.gfx.air.sun.truncate() * (k * k) as f32 * 3.;
            if at.y > 2000. {
                break;
            }
            clear = clear.min(smooth(-12., 12., at.y - self.gfx.land.surface(at)));
        }
        clear
    }

    /// Our own plane, like the others.
    fn own(&self) -> Seen {
        Seen {
            slot: self.me,
            at: self.flight.at,
            turn: self.flight.turn,
            velocity: self.flight.velocity,
            rates: self.flight.rates,
            doing: (u8::from(self.stick.boost) * doing::BOOST) | (u8::from(self.firing) * doing::FIRE),
            throttle: 90,
            health: self.health as u8,
        }
    }

    fn plane_thing(&self, number: u8, at: Vec3, turn: Quat, color: Vec3, heat: f32, damage: f32) -> (usize, Thing) {
        let index = usize::from(number).min(7);
        let model = &self.gfx.models[index];
        let mut thing = Thing::new(at, turn, Vec3::splat(model.scale), color);
        thing.paint[3] = model.top;
        let camouflage = [0., 0., 0., 3., 2., 1., 2., 3.][index];
        thing.state = [heat, damage, camouflage, plane(number).tip.x];
        (index, thing)
    }

    fn draw(&mut self, seconds: f32) {
        let eye = self.camera.view.eye;
        let mut things = scenery::nearby(&self.still, eye, (self.now / 1000.) as f32);
        let (mut dots, mut beams) = (Vec::new(), Vec::new());
        self.puff_clock += seconds;
        let puff = self.puff_clock > 0.035;
        if puff {
            self.puff_clock = 0.;
        }
        let mut focus = eye + self.camera.view.forward * 20.;
        let mut planes = std::mem::take(&mut self.planes);
        planes.retain(|p| p.slot != self.me || self.replay.plays());
        for p in &planes {
            let number = self.pilot(p.slot).map_or(0, |q| q.plane);
            let color = if self.foe(p.slot) { RED } else { BLUE };
            let heat = if p.doing & doing::BOOST != 0 { 1. } else { 0.15 };
            let mut thing = self.plane_thing(number, p.at, p.turn, color, heat, 1. - f32::from(p.health) / 100.);
            thing.1.controls = self.surfaces.step(p.slot, surfaces::seen(number, plane(number), p), seconds).to_array();
            things.push(thing);
            self.dress(p, number, &mut beams, &mut dots, puff);
        }
        if self.aboard() {
            let own = self.own();
            let inside = self.inside();
            let number = self.pilot(self.me).map_or(self.prefs.plane, |p| p.plane);
            let asked = surfaces::asked(number, &self.stick, self.flight.speed());
            let controls = self.surfaces.step(self.me, asked, seconds);
            if !inside {
                let heat = 0.12 + (self.flight.power - 0.9).max(0.) * 0.8;
                let mut thing = self.plane_thing(number, own.at, own.turn, BLUE, heat, 1. - self.health / 100.);
                thing.1.controls = controls.to_array();
                things.push(thing);
            }
            let others = beams.len();
            self.dress(&own, number, &mut beams, &mut dots, puff && !inside);
            if inside {
                beams.truncate(others);
            } else {
                self.gun_smoke(puff);
            }
            focus = own.at;
        }
        if self.doing == Doing::Menu {
            let (at, turn) = self.show_place();
            let mut thing = self.plane_thing(self.prefs.plane, at, turn, BLUE, 1., 0.);
            thing.1.controls = surfaces::check((self.now / 1000.) as f32).to_array();
            things.push(thing);
            let plane = plane(self.prefs.plane);
            let sides: &[f32] = if plane.nozzle.x > 0. { &[1., -1.] } else { &[1.] };
            for side in sides {
                let nozzle = at + turn * (plane.nozzle * vec3(*side, 1., 1.));
                let (beam, dot) = flame(nozzle, turn * Vec3::Z, plane.nozzle_radius, 0.8, *side);
                beams.push(beam);
                dots.push(dot);
            }
            focus = at;
        }
        self.planes = planes;
        if let Some(at) = self.film_focus() {
            focus = at;
        }

        let missiles = self.missiles_seen();
        for m in &missiles {
            let way = m.velocity.normalize_or(Vec3::X);
            let mut thing = Thing::new(m.at, gfx::towards(way), Vec3::splat(2.6), Vec3::ONE);
            thing.state[0] = 1.;
            things.push((MISSILE, thing));
            self.effects.trail((u32::from(m.id) + 1000, 10), m.at - way * 2., 1.);
            // Its fire would blind a camera right behind it.
            let near = self.ride.as_ref().is_some_and(|ride| ride.id == m.id);
            let (power, glow) = if near { (0.30, 1.1) } else { (1.3, 7.) };
            let (beam, mut dot) = flame(m.at - way * 2.2, -way, 0.34, power, f32::from(m.id));
            dot.size = glow;
            beams.push(beam);
            dots.push(dot);
            if !self.missile_ids.contains(&m.id) && m.from != self.me {
                self.sounds.play_at(Cue::Launch, 1., m.at, &self.camera.view);
            }
        }
        self.missile_ids = missiles.iter().map(|m| m.id).collect();
        self.effects.paint(&mut things, &mut dots, &mut beams);
        vapour::scraps(eye, &mut dots);
        let clock = (self.now / 1000.) as f32;
        let air = self.gfx.air;
        self.weather.paint(self.gfx.sky(), clock, &mut beams, &mut dots);
        weather::beacons(&self.gfx.land, eye, air.sunlight.w, clock, &mut dots);
        let fogs = self.effects.take_fogs();
        let mut lamps: Vec<Lamp> = Vec::new();
        self.effects.lamps(&mut lamps);
        for m in &missiles {
            lamps.push(Lamp { at: m.at, reach: 110., color: vec3(6., 3.2, 1.4) });
        }
        let film = self.replay.plays();
        let burning = self.planes.iter().filter(|p| p.doing & doing::BOOST != 0 && (film || p.slot != self.me));
        let burning = burning.map(|p| (p.at, p.forward()));
        let own = (self.aboard() && self.stick.boost).then(|| (self.flight.at, self.flight.forward()));
        for (at, forward) in burning.chain(own) {
            lamps.push(Lamp { at: at - forward * 11., reach: 75., color: vec3(3.0, 1.8, 2.0) });
        }

        let mut page = self.page.take().expect("it is always put back");
        page.clear(self.gfx.size(), self.controls.scale);
        match self.doing {
            Doing::Menu => self.menu(&mut page, seconds),
            #[cfg(feature = "demo")]
            _ if self.bare => {}
            _ => self.hud(&mut page),
        }
        let speed = self.flight.speed();
        let flying = self.aboard();
        let mood = Mood {
            grey: if flying { self.grey } else { 0. },
            red: if flying { self.red.max(smooth(28., 5., self.health) * 0.35) } else { 0. },
            rush: if flying { smooth(330., 460., speed) + f32::from(u8::from(self.stick.boost)) * 0.35 } else { 0. },
            jolt: self.camera.shake.jolt() * self.camera.strength,
            wet: self.battle.wet,
            flash: self.battle.flash,
            glitch: if flying { self.battle.glitch } else { 0. },
            stop: self.film_stop(),
        };
        let blasts = self.effects.blasts();
        let outside = flying && !self.camera.inside && self.ride.is_none();
        let gun = (outside && self.heat > 0.55).then(|| {
            let at = self.flight.at + self.flight.turn * vec3(0.9, 0.5, self.plane().nose * 0.5);
            Bend { at, radius: 2.6, strength: (self.heat - 0.55) * 0.045 }
        });
        let heat = (outside && self.flight.power > 1.05).then(|| {
            let plane = self.plane();
            let at = self.flight.at + self.flight.turn * (plane.nozzle * vec3(0., 1., 1.) + Vec3::Z * 3.);
            Bend { at, radius: 4.2 + plane.nozzle.x, strength: (self.flight.power - 1.) * 0.030 }
        });
        let sun_shows = self.sun_shows();
        self.gfx.draw(&mut Shot {
            view: self.camera.view,
            seconds: (self.now / 1000.) as f32,
            things: &mut things,
            focus,
            dots: &mut dots,
            beams: &beams,
            fogs: &fogs,
            mood,
            sun_shows,
            lamps: &mut lamps,
            blasts: &blasts,
            heat: [heat, gun],
            scorches: &self.effects.scorches(),
            ink: &page.ink,
        });
        self.page = Some(page);
    }

    /// Flies by itself, for pictures and tests.
    #[cfg(feature = "demo")]
    fn fly_alone(&mut self, stick: &mut Stick, trigger: &mut bool, rocket: &mut bool) {
        let at = self.flight.at;
        let mut aim = (vec3(0., 1300., 0.) - at).normalize();
        *trigger = false;
        if let Some((pip, far)) = self.pip() {
            aim = (pip - at).normalize();
            *trigger = self.flight.forward().angle_between(aim) < 0.08 && far < 1200.;
        } else if let Some(p) = self.planes.iter().find(|p| Some(p.slot) == self.target) {
            aim = (p.at - at).normalize();
        }
        *rocket = self.locked() && self.now - self.launched > 4000.;
        for ahead in [1., 2.2, 3.6] {
            let there = at + self.flight.velocity * ahead;
            if there.y - self.gfx.land.surface(there) < 130. {
                aim = (aim.with_y(0.) * 0.4 + Vec3::Y).normalize();
            }
        }
        steer(&self.flight, aim, stick);
        stick.throttle = 0.9;
        stick.boost = self.fuel > 3. && self.target.is_some();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dogfight_rules::planes::PLANES;

    /// Hold the arrow keys for some seconds. Gives how far the plane turned and climbed.
    fn hold(pull: Vec2, seconds: f32) -> (f32, f32, Flight) {
        let mut flight = Flight::new(vec3(0., 1000., 0.), Vec3::NEG_Z, 230.);
        let mut turned = 0.;
        for _ in 0..(seconds * 120.) as u32 {
            let before = flight.forward().with_y(0.).normalize();
            let mut stick = Stick { throttle: 0.9, ..Stick::default() };
            easy_steer(&flight, key_aim(&flight, pull), &mut stick);
            flight.step(&PLANES[0], &stick, 1. / 120.);
            assert!(flight.up().y > -0.05, "upside down");
            turned += before.cross(flight.forward().with_y(0.).normalize()).dot(Vec3::NEG_Y);
        }
        (turned, flight.at.y - 1000., flight)
    }

    #[test]
    fn a_turn_with_the_keys_keeps_its_height() {
        for side in [-1., 1.] {
            let (turned, climbed, _) = hold(vec2(0.62 * side, 0.), 6.);
            assert!(turned * side > 1.5, "{turned}");
            assert!(climbed.abs() < 90., "{climbed}");
        }
    }

    #[test]
    fn up_climbs_and_down_dives_without_ever_tipping_over() {
        let (_, climbed, _) = hold(vec2(0., 0.62), 8.);
        assert!(climbed > 700., "{climbed}");
        let (_, climbed, _) = hold(vec2(0., -0.62), 2.);
        assert!(climbed < -100., "{climbed}");
        // Both keys at once climb in a turn.
        let (turned, climbed, _) = hold(vec2(0.5, 0.45), 3.);
        assert!(turned > 0.5 && climbed > 100., "{turned} {climbed}");
    }
}
