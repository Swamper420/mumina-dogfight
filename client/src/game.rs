//! Puts it all together: our own flight, the others, what happens and what it looks like.

use std::cell::Cell;
use std::collections::HashMap;

use dogfight_rules::damage::{Damage, bits};
use dogfight_rules::flight::{Env, Flight, Stick, look, steer};
use dogfight_rules::grape::{self, GrapeCluster, GrapeEvent, GrapeStage};
use dogfight_rules::land::Map;
use dogfight_rules::maneuver::Status;
#[cfg(feature = "demo")]
use dogfight_rules::message::Sky;
use dogfight_rules::message::{
    Ace, Mode, Pilot, Pose, RADAR_SITE, SAM_A, SAM_B, STRIKE_LOCK_RANGE, Settings, Slot, Stage, Strike, ToClient,
    ToServer, Weapon, WeatherKind, doing, pack, unpack,
};
use dogfight_rules::planes::{PLANES, Plane, plane};
use dogfight_rules::tanker;
use dogfight_rules::{EDGE, gun, lead, missile, smooth};
use glam::{Quat, Vec3, vec3};
use mumina_arcade_sdk::{ClientEvent, ClientGame, ClientStart, Screen, Wake, client};

use crate::battlefield::Battle;
use crate::camera::Camera;
use crate::controls::{Controls, Pad};
use crate::effects::{AirframeState, Bead, Effects, GLOW, LINE, flame, vapour};
use crate::gfx::assets::{AIR_TANKER, BREAKABLE, PORTAL_DISC, part_model};
use crate::gfx::ui::Page;
use crate::gfx::{self, Beam, Bend, Dot, Gfx, Lamp, Mood, Quality, Shot, Stir, Thing, View};
use crate::launches::{self, Launches, Load};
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
/// Full fuel tank capacity: 180 seconds (3 minutes) of full afterburner usage.
pub const FUEL: f32 = tanker::FUEL_CAPACITY;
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

/// Lifecycle of our 1-per-round portal weapon (`1` key).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PortalState {
    /// Ready to shoot the ground portal (1st press of `1`).
    Ready,
    /// Portal bolt streaking toward the ground.
    InFlight { at: Vec3, velocity: Vec3, age: f32 },
    /// Ground portal open; press `1` again to warp out of it and leave an air portal behind.
    Primed,
    /// 1 use spent for this round.
    Used,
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
    pub strike: Option<Strike>,
    pub aces: Vec<Ace>,

    pub doing: Doing,
    /// Plane slot currently being spectated while `Doing::Dead`.
    pub watching: Option<Slot>,
    pub flight: Flight,
    pub stick: Stick,
    pub health: f32,
    pub missiles: f32,
    pub flares: f32,
    pub portal: PortalState,
    pub grape_cooldown: f32,
    grapes: Vec<GrapeCluster>,
    pub fuel: f32,
    /// Callsign of the aerial tanker (or `"BASE"`) currently refueling us, if any.
    pub refueling: Option<&'static str>,
    /// Of the gun, from 0 to 1. Once too hot it has to cool down.
    pub heat: f32,
    pub jammed: bool,
    pub firing: bool,
    pub target: Option<Slot>,
    /// Seconds in the sight.
    pub lock: f32,
    /// True when locked target is inside the high-probability "SHOOT" kill envelope.
    pub lock_in_envelope: bool,
    /// True when seeker acquisition is degraded by stealth, NOE ground clutter, or clouds.
    pub lock_slowed: bool,
    /// Last lock target sent to server (for pre-launch RWR warnings).
    locked_sent: Option<Slot>,
    /// True when an enemy radar/IR seeker is currently locking onto us.
    pub rwr_locked: bool,
    launched: f64,
    since_round: f32,
    hits: HashMap<Slot, u8>,
    hits_sent: f64,
    here_sent: f64,
    /// Since when the server doesn't have us in the air.
    missing: Option<f64>,
    pub launches: Launches,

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
    /// Structural parts dynamically sheared off each plane in flight (bitmask over `0..PARTS`).
    pub broken: HashMap<Slot, u16>,
    /// Last observed health per slot, to detect fresh structural hits in real time.
    prev_health: HashMap<Slot, u8>,
    /// Per-life seed so every plane sheds parts in a unique, dynamic order.
    break_seed: HashMap<Slot, u32>,
    /// Previous Strike radar & SAM remaining hits, to trigger dynamic breakup on impact.
    prev_radar: Option<u8>,
    prev_sams: [u8; 2],
    still: scenery::MapAssets,
    puff_clock: f32,
    #[cfg(feature = "demo")]
    demo: bool,
    /// No instruments in the picture.
    #[cfg(feature = "demo")]
    bare: bool,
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
        let still = scenery::MapAssets::new(&gfx.land, &gfx.models);
        let battle = Battle::new(&gfx.land);
        #[cfg(feature = "demo")]
        {
            let town = scenery::towns(&gfx.land)[0];
            let town = town.with_y(gfx.land.surface(town));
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
            strike: None,
            stage: Stage::Fight { until_ms: 0 },
            aces: Vec::new(),
            doing: Doing::Menu,
            watching: None,
            flight: Flight::new(vec3(0., 2500., 0.), Vec3::X, 200.),
            stick: Stick::default(),
            health: 100.,
            missiles: 0.,
            flares: 0.,
            portal: PortalState::Ready,
            grape_cooldown: 0.,
            grapes: Vec::new(),
            fuel: FUEL,
            refueling: None,
            heat: 0.,
            jammed: false,
            firing: false,
            target: None,
            lock: 0.,
            lock_in_envelope: false,
            lock_slowed: false,
            locked_sent: None,
            rwr_locked: false,
            launched: 0.,
            since_round: 0.,
            hits: HashMap::new(),
            hits_sent: 0.,
            here_sent: 0.,
            missing: None,
            launches: Launches::default(),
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
            broken: HashMap::new(),
            prev_health: HashMap::new(),
            break_seed: HashMap::new(),
            prev_radar: None,
            prev_sams: [0; 2],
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

    pub fn attacking(&self) -> bool {
        self.strike.is_some_and(|s| self.pilot(self.me).is_some_and(|p| p.team == s.attackers))
    }

    pub fn stand_down(&self) {
        tell(&ToServer::StandDown);
    }

    pub fn fly(&mut self) {
        if self.strike.is_some() && self.settings.mode == Mode::Strike && !matches!(self.stage, Stage::Ready { .. }) {
            self.doing = Doing::Dead { by: None, at: self.settings.map.layout().radar(), since: self.now };
        }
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
            ToClient::Roster { pilots, settings, host, stage, strike, sky } => {
                if self.gfx.land.map != settings.map {
                    self.gfx.set_map(settings.map, sky);
                    self.still = scenery::MapAssets::new(&self.gfx.land, &self.gfx.models);
                    self.prev_radar = None;
                    self.prev_sams = [0; 2];
                    self.battle = Battle::new(&self.gfx.land);
                    self.sync = Sync::default();
                    self.planes.clear();
                    self.replay.forget();
                    self.ride = None;
                    self.weather = Weather::new();
                    self.effects = Effects::new();
                    self.portal = PortalState::Ready;
                    self.grape_cooldown = 0.;
                    self.grapes.clear();
                    self.launches = Launches::default();
                    self.broken.clear();
                    self.prev_health.clear();
                    self.break_seed.clear();
                    self.hits.clear();
                    self.target = None;
                    self.lock = 0.;
                    self.news = News::default();
                    if self.doing != Doing::Menu && strike.is_none() {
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
                if let Some(strike) = strike {
                    let layout = settings.map.layout();
                    if let Some(prev) = self.prev_radar
                        && strike.remaining < prev
                    {
                        let at = layout.radar();
                        scenery::break_radar(&mut self.effects, at, (self.now / 1000.) as f32, prev, strike.remaining);
                        if strike.remaining == 0 {
                            let base = at - Vec3::Y * 54.;
                            self.gfx.crater(base, 34., 4.8);
                            self.effects.earth_plume(base, 30.);
                        }
                    }
                    let had_shield = self.prev_sams[0] > 0 || self.prev_sams[1] > 0;
                    let sams = layout.sam_sites();
                    for idx in 0..2 {
                        if self.prev_sams[idx] > strike.sams[idx] {
                            scenery::break_sam(&mut self.effects, sams[idx], self.prev_sams[idx], strike.sams[idx]);
                            if strike.sams[idx] == 0 {
                                self.gfx.crater(sams[idx] - Vec3::Y * 16., 22., 3.2);
                            }
                        }
                    }
                    if had_shield && !strike.shield_up() && self.stage.fighting() {
                        self.tower("SAM network down. Command radar is vulnerable!");
                    }
                    self.prev_radar = Some(strike.remaining);
                    self.prev_sams = strike.sams;
                } else {
                    self.prev_radar = None;
                    self.prev_sams = [0; 2];
                }
                self.strike = strike;
                if matches!(stage, Stage::Ready { .. }) {
                    self.doing = Doing::Menu;
                    self.replay.forget();
                    self.ride = None;
                    self.effects.clean();
                    self.portal = PortalState::Ready;
                    self.grape_cooldown = 0.;
                    self.grapes.clear();
                    self.gfx.reset_land();
                    self.still = scenery::MapAssets::new(&self.gfx.land, &self.gfx.models);
                    self.broken.clear();
                    self.prev_health.clear();
                }
                if self.stage.fighting() && matches!(stage, Stage::Over { .. }) {
                    self.sounds.play(Cue::Kill, 1.2);
                    self.sounds.play(Cue::Deep, 0.8);
                    self.round_ends(stage);
                    if strike.is_none() {
                        self.start_replay();
                    } else {
                        self.ride = None;
                    }
                } else if matches!(self.stage, Stage::Over { .. }) && stage.fighting() {
                    self.replay.forget();
                    self.effects.clean();
                    self.portal = PortalState::Ready;
                    self.grape_cooldown = 0.;
                    self.grapes.clear();
                    self.gfx.reset_land();
                    self.still = scenery::MapAssets::new(&self.gfx.land, &self.gfx.models);
                }
                self.stage = stage;
            }
            ToClient::World(world) => {
                let here = world.planes.iter().find(|p| p.slot == self.me);
                if let Some(here) = here {
                    self.health = f32::from(here.health);
                    self.flight.damage = Damage::from_net(here.damage, self.health);
                    self.rwr_locked = here.doing & doing::LOCKED != 0;
                    self.missing = None;
                } else if self.doing == Doing::Fly {
                    self.rwr_locked = false;
                    self.missing.get_or_insert(self.now);
                } else {
                    self.rwr_locked = false;
                }
                self.sync.hear(world, self.now);
            }
            ToClient::Up { slot, pose } if slot == self.me => {
                self.broken.remove(&slot);
                self.prev_health.insert(slot, 100);
                *self.break_seed.entry(slot).or_insert(u32::from(slot).wrapping_mul(2654435761)) =
                    self.break_seed.get(&slot).copied().unwrap_or(0).wrapping_add(0x9E37_79B9);
                self.take_off(&pose);
            }
            ToClient::Up { slot, .. } => {
                self.broken.remove(&slot);
                self.prev_health.insert(slot, 100);
                *self.break_seed.entry(slot).or_insert(u32::from(slot).wrapping_mul(2654435761)) =
                    self.break_seed.get(&slot).copied().unwrap_or(0).wrapping_add(0x9E37_79B9);
            }
            ToClient::Down { slot, by, weapon, at, velocity } => {
                let mut at = at;
                let broken = self.broken.remove(&slot).unwrap_or(0);
                self.prev_health.remove(&slot);
                let controls = self.surfaces.of(slot).to_array();
                let (turn, vel, number, color) = if slot == self.me && self.doing != Doing::Menu {
                    at = self.flight.at;
                    let num = self.pilot(self.me).map_or(self.prefs.plane, |p| p.plane);
                    (self.flight.turn, self.flight.velocity, num, BLUE)
                } else {
                    let seen = self.planes.iter().find(|p| p.slot == slot);
                    at = seen.map_or(at, |p| p.at);
                    let turn = seen.map_or_else(|| gfx::towards(velocity.normalize_or(Vec3::NEG_Z)), |p| p.turn);
                    let num = self.pilot(slot).map_or(0, |p| p.plane);
                    let col = if self.foe(slot) { RED } else { BLUE };
                    (turn, velocity, num, col)
                };
                let (index, thing) = self.plane_thing(number, slot, (at, turn), color, 0., 1.);
                let frame = AirframeState {
                    plane: index,
                    at,
                    turn,
                    velocity: vel,
                    scale: thing.stretch.x,
                    paint: thing.paint,
                    state: thing.state,
                    controls,
                };
                self.effects.shatter_plane(frame, &self.gfx.parts[index], broken, weapon);
                if slot == self.me && self.doing != Doing::Menu {
                    self.camera.shake.shock(1.);
                    self.doing = Doing::Dead { by: by.filter(|by| *by != self.me), at, since: self.now };
                    self.rwr_locked = false;
                    self.sounds.gun(0.);
                    self.sounds.warn(0., 0., 0.);
                } else if weapon != Weapon::Ground {
                    self.battle.wreck(at, velocity);
                }
                // Whoever has the time gets out.
                if weapon != Weapon::Ground && at.y > self.gfx.land.surface(at) + 60. {
                    let color = if self.foe(slot) { RED } else { BLUE };
                    self.effects.eject(at, vel, color);
                }
                if at.y < 25. && self.gfx.land.ground(at.x, at.z) < 0. {
                    self.effects.splash(at.with_y(0.), 4.8);
                    self.sounds.play_at(Cue::Splash, 1.4, at.with_y(0.), &view);
                } else if at.y < self.gfx.land.surface(at) + 22. {
                    let ground_at = at.with_y(self.gfx.land.surface(at));
                    self.effects.scorch(ground_at, 46.);
                    self.effects.earth_plume(ground_at, 44.);
                    self.gfx.crater(ground_at, 42., 6.8);
                }
                if at.y < self.gfx.land.surface(at) + 120. {
                    self.still.blast(at, 105., 220., &mut self.effects, &self.gfx.parts);
                }
                if let Some(by) = by.filter(|by| *by != slot) {
                    self.replay.caught(self.now, (by, slot), weapon, at, turn, vel, number, broken, controls);
                }
                self.sounds.play_at(Cue::Boom, 1.5, at, &view);
                self.sounds.play_at(Cue::Far, 1.8, at, &view);
                let far = at.distance(view.eye);
                let near = smooth(900., 25., far);
                let away = self.flight.turn.inverse() * (self.flight.at - at).normalize_or(Vec3::Y);
                self.camera.shake.kick(away * near * 9.5);
                self.felt(at, 1.75);
                self.down_news(slot, by, weapon);
            }
            ToClient::Hurt { by, health, damage, newly_broken, weapon, from } => {
                let hard = (self.health - f32::from(health)).max(0.);
                self.health = f32::from(health);
                self.flight.damage = Damage::from_net(damage, self.health);
                self.red = (self.red + hard * 0.025).min(1.);
                self.camera.shake.shock(0.35 + hard * 0.02);
                let hit_pos = from.or_else(|| self.planes.iter().find(|p| Some(p.slot) == by).map(|p| p.at));
                let to_hit = hit_pos.map_or(Vec3::Z, |at| (at - self.flight.at).normalize_or(Vec3::Z));
                let local_hit = (self.flight.turn.inverse() * to_hit).normalize_or(Vec3::Z);
                // Physical ballistic/blast impact impulse rocks the airframe!
                let kick_mag = match weapon {
                    Weapon::Missile => 15.0,
                    Weapon::Debris => 8.5,
                    _ => (hard * 0.28).clamp(1.2, 6.5),
                };
                let vel_kick = -to_hit * kick_mag;
                let rate_kick = vec3(local_hit.y * 0.42, -local_hit.x * 0.48, local_hit.x * 1.15) * (kick_mag * 0.085);
                self.flight.impulse(vel_kick, rate_kick);
                if let Some(msg) = Damage::callout(newly_broken) {
                    self.news.caution = Some((msg, 3.2));
                    self.sounds.play(Cue::Shear, 0.95);
                }
                let away = self.flight.turn.inverse() * -to_hit;
                self.camera.shake.kick(away * (1.2 + hard * 0.09).min(6.));
                self.sounds.play(Cue::Hurt, (0.3 + hard * 0.02).min(1.2));
                self.sounds.play(Cue::Hit, 0.4);
                self.sounds.play(Cue::Static, 0.5);
                self.battle.hurt(hard);
                if weapon == Weapon::Debris {
                    let Flight { at, turn, velocity, .. } = self.flight;
                    self.effects.clang(at + turn * vec3(0., 0.6, self.plane().nose * 0.3), velocity);
                    self.sounds.play(Cue::Crack, 0.7);
                    self.sounds.play(Cue::Thud, 1.1);
                }
                if let Some(at) = hit_pos {
                    self.news.hurt_from = Some((at, 1.4));
                }
            }
            ToClient::Hurting { weapon, .. } => self.hit_news(weapon),
            ToClient::Boom { at } => {
                self.effects.explosion(at, Vec3::ZERO, 1.25);
                self.still.blast(at, 84., 170., &mut self.effects, &self.gfx.parts);
                if self.gfx.land.surface(at) + 12. > at.y && self.gfx.land.ground(at.x, at.z) < 0. {
                    self.effects.splash(at.with_y(0.), 3.4);
                    self.sounds.play_at(Cue::Splash, 1.1, at.with_y(0.), &view);
                } else if self.gfx.land.surface(at) + 18. > at.y {
                    let ground_at = at.with_y(self.gfx.land.surface(at));
                    self.effects.scorch(ground_at, 26.);
                    self.effects.earth_plume(ground_at, 30.);
                    self.gfx.crater(ground_at, 26., 4.5);
                }
                self.sounds.play_at(Cue::Crack, 1.6, at, &view);
                self.sounds.play_at(Cue::Boom, 1.4, at, &view);
                let far = at.distance(view.eye);
                let near = smooth(420., 20., far);
                self.felt(at, 1.25);
                let away = self.flight.turn.inverse() * (self.flight.at - at).normalize_or(Vec3::Y);
                self.camera.shake.kick(away * near * 6.);
            }
            ToClient::Flares { slot } => {
                if slot != self.me
                    && let Some(p) = self.planes.iter().find(|p| p.slot == slot)
                {
                    self.effects.flares(p.at, p.turn, p.velocity, self.settings.disco);
                    self.sounds.play_at(Cue::Flare, 0.8, p.at, &view);
                }
            }
            ToClient::Aces(aces) => self.aces = aces,
            ToClient::Bonus { kind, points } => self.bonus_news(kind, points),
            ToClient::Warp { slot, pose, from, to } => {
                self.effects.portal_warp(from, to);
                self.sounds.play_at(Cue::Portal, 1.1, from, &view);
                self.sounds.play_at(Cue::Sonic, 0.9, to, &view);
                if slot == self.me && self.doing == Doing::Fly {
                    self.flight.at = pose.at;
                    self.flight.turn = pose.turn();
                    self.flight.velocity = pose.velocity;
                    self.camera.jump(&self.flight);
                    self.camera.shake.shock(0.55);
                }
            }
            ToClient::GrapeBomb { owner, at, velocity, seed } => {
                self.grapes.push(GrapeCluster::drop(owner, at, velocity, seed));
                if owner != self.me {
                    self.sounds.play_at(Cue::Thud, 0.85, at, &view);
                }
            }
        }
    }

    fn take_off(&mut self, pose: &Pose) {
        self.flight = Flight::new(pose.at, pose.forward(), pose.velocity.length());
        let plane = plane(self.prefs.plane);
        self.doing = Doing::Fly;
        self.missing = None;
        self.health = 100.;
        self.ride = None;
        self.grey = 0.;
        self.grape_cooldown = 0.;
        self.missiles = f32::from(plane.missiles);
        self.flares = f32::from(plane.flares);
        self.fuel = FUEL;
        self.heat = 0.;
        self.jammed = false;
        self.target = None;
        self.lock = 0.;
        self.lock_in_envelope = false;
        self.lock_slowed = false;
        self.locked_sent = None;
        self.rwr_locked = false;
        self.news.caution = None;
        self.camera.jump(&self.flight);
        self.battle.calm();
        self.sounds.aircraft(self.prefs.plane);
        self.sounds.say(Say::Go, self.now);
        if self.news.tower.is_none() {
            self.tower("We have you on radar. Unfortunately.");
        }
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
            Doing::Fly if self.aboard() && (self.strike.is_none() || self.stage.fighting()) => {
                self.pilot_plane(seconds)
            }
            _ => {
                self.stick = Stick::default();
                self.firing = false;
                self.lock = 0.;
                if self.locked_sent.is_some() {
                    self.locked_sent = None;
                    tell(&ToServer::Lock { at: None });
                }
                self.sounds.gun(0.);
                self.sounds.warn(0., 0., 0.);
            }
        }
        if !self.replay.plays() {
            self.fly_missiles(seconds);
            let own = self.aboard().then(|| self.own());
            self.record(own);
        }
        self.others_shoot(seconds);
        self.move_bullets();
        self.step_portal_shot(seconds);
        self.grape_cooldown = (self.grape_cooldown - seconds).max(0.);
        self.step_grapes(seconds);
        self.effects.step(&self.gfx.land, WIND, seconds);
        self.still.step(seconds, &mut self.effects);
        self.still.step_chains(seconds, &mut self.effects, &self.gfx.parts);
        if !self.effects.craters.is_empty() {
            let craters = std::mem::take(&mut self.effects.craters);
            for (at, radius, depth) in craters {
                self.gfx.crater(at, radius, depth);
                self.still.blast(at, radius * 1.8, 70., &mut self.effects, &self.gfx.parts);
            }
        }
        self.effects.catapults(self.gfx.land.map.layout(), self.camera.view.eye, seconds);
        self.move_camera(seconds);
        self.news.step(seconds);
        self.happen(seconds);
        self.weather(seconds);
        self.grey -= self.grey * (seconds * 2.2).min(1.);
        self.red -= self.red * (seconds * 2.6).min(1.);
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
        for (key, sky) in ["1", "2", "3", "4", "6", "F12"].into_iter().zip(&[
            Sky::DAY,
            Sky::SUNSET,
            Sky::NIGHT,
            Sky::STORM,
            Sky::WINTER,
            Sky::MIST,
        ]) {
            if hit(&[key], None) {
                self.gfx.set_sky(*sky);
                tell(&ToServer::Set(Settings {
                    hour: Some(sky.hour),
                    day_of_year: Some(sky.day_of_year),
                    temp_c: Some(sky.temp_c),
                    humidity: Some(sky.humidity),
                    weather: sky.weather,
                    ..self.settings
                }));
            }
        }
        #[cfg(feature = "demo")]
        if hit(&["7"], None) {
            // Down to the tops of the trees.
            let ahead = self.flight.forward().with_y(0.).normalize_or(Vec3::X);
            let at = self.flight.at.with_y(self.gfx.land.surface(self.flight.at) + 24.);
            self.flight = Flight::new(at, ahead, 230.);
            self.camera.jump(&self.flight);
        }
        #[cfg(feature = "demo")]
        if hit(&["8"], None) {
            let now = Map::ALL.iter().position(|map| *map == self.settings.map).unwrap_or(0);
            tell(&ToServer::Set(Settings { map: Map::ALL[(now + 1) % Map::ALL.len()], ..self.settings }));
        }
        #[cfg(feature = "demo")]
        if hit(&["9"], None) {
            // Somebody under a parachute, and what a low plane leaves behind.
            let (ahead, right) = (self.flight.forward(), self.flight.right());
            self.effects.hang(self.flight.at + ahead * 130. + right * 9., RED);
            for k in 4..40 {
                let at = self.flight.at + ahead * k as f32 * 8. - right * 25.;
                let at = at.with_y(self.gfx.land.surface(at) + 0.5);
                self.effects.kick_up(at, ahead * 230., 1., self.gfx.sky().snow());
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
            let num = self.prefs.plane;
            let (index, thing) = self.plane_thing(num, Slot::MAX, (at, self.flight.turn), RED, 0., 1.);
            let frame = AirframeState {
                plane: index,
                at,
                turn: self.flight.turn,
                velocity: self.flight.velocity * 0.8,
                scale: thing.stretch.x,
                paint: thing.paint,
                state: thing.state,
                controls: [0.; 4],
            };
            self.effects.shatter_plane(frame, &self.gfx.parts[index], 0, Weapon::Missile);
            self.battle.wreck(at, self.flight.velocity * 0.8);
            self.effects.eject(at, self.flight.velocity * 0.8, RED);
            self.felt(at, 1.75);
        }
        #[cfg(feature = "demo")]
        if flares {
            let at = self.flight.at + self.flight.forward() * 150.;
            self.effects.flares(at, self.flight.turn, self.flight.velocity * 1.3, self.settings.disco);
        }
        if menu && self.replay.plays() {
            self.end_replay();
            return;
        }
        self.show_scores = self.controls.key(&["Tab"]);
        if look {
            self.camera.inside = !self.camera.inside;
            self.prefs.inside = self.camera.inside;
            self.sounds.play(Cue::Click, 0.45);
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
            self.sounds.play(Cue::Click, 0.4);
        }
        match self.doing {
            Doing::Menu => {}
            Doing::Fly => {
                if menu {
                    self.doing = Doing::Menu;
                    self.controls.let_go();
                    // Nobody flies it any more.
                    self.stand_down();
                } else if self.strike.is_none() && self.missing.is_some_and(|since| self.now - since > 700.) {
                    // A new round started.
                    self.missing = Some(self.now);
                    self.fly();
                }
            }
            Doing::Dead { since, .. } => {
                let waited = self.now - since;
                if menu {
                    self.doing = Doing::Menu;
                    if self.strike.is_some() {
                        self.stand_down();
                    }
                } else if self.strike.is_none() && (waited > 5500. || (again && waited > 3550.)) {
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

    pub fn maneuver_status(&self) -> Status {
        let height = self.flight.at.y - self.gfx.land.surface(self.flight.at);
        self.flight.status(self.plane(), height, self.fuel)
    }

    fn pilot_plane(&mut self, seconds: f32) {
        self.controls.step(seconds);
        let plane = self.plane();
        let controls = &self.controls;
        // Thumbs have no key for more gas.
        let gas = if controls.key(&["w"]) {
            1.
        } else if self.touch {
            0.9
        } else {
            GLIDE
        };
        let mut stick = controls.flight_stick(self.prefs.climb);
        stick.throttle = gas;
        // Outside the map, turn back towards the battle.
        let outside = self.flight.at.x.abs().max(self.flight.at.z.abs()) > EDGE + 900.;
        if outside {
            steer(&self.flight, vec3(0., 1500., 0.) - self.flight.at, &mut stick);
        }
        let wants = controls.key(&["Shift"]) || controls.pad(Pad::Boost);
        stick.brake = controls.key(&["Control", "s"]) || controls.pad(Pad::Brake);
        if stick.brake {
            stick.throttle = 0.1;
        }
        let mut trigger = controls.gun();
        let mut rocket = controls.hit(&["f", "r", "Enter"], Some(Pad::Missile));
        let flare = controls.hit(&["x", "c", "g"], Some(Pad::Flare));
        let portal_hit = self.stage.fighting() && controls.hit(&["1"], None);
        let grape_hit = self.stage.fighting() && controls.hit(&["2"], None);
        if portal_hit {
            self.trigger_portal();
        }
        if grape_hit && self.grape_cooldown <= 0. {
            self.trigger_grape_bomb();
        }
        if self.fuel <= 0. {
            // Flameout: no engine thrust or afterburner until refueled at an aerial tanker or base.
            stick.throttle = 0.;
            stick.boost = false;
        } else {
            stick.boost = wants && !stick.brake && self.fuel > if self.stick.boost { 0. } else { 1. };
        }
        #[cfg(feature = "demo")]
        if self.demo {
            self.fly_alone(&mut stick, &mut trigger, &mut rocket);
        }
        // Nobody is at war while the scores are up.
        let fighting = self.stage.fighting();
        trigger &= fighting;
        rocket &= fighting;
        let pressed = self.controls.hit(&["j"], Some(Pad::Maneuver));
        let allowed = fighting && !outside;
        let cancel = !allowed && self.maneuver_status() == Status::Active;
        if (pressed && allowed) || cancel {
            let height = self.flight.at.y - self.gfx.land.surface(self.flight.at);
            self.flight.toggle(plane, height, self.fuel, stick.roll);
            if pressed && allowed {
                self.sounds.play(Cue::Click, 0.65);
            }
        }
        let agl = (self.flight.at.y - self.gfx.land.surface(self.flight.at)).max(0.);
        let storm = if self.gfx.sky().weather == WeatherKind::Storm { 0.45 } else { 0. };
        let cloud = smooth(1600., 1850., self.flight.at.y) * smooth(3050., 2750., self.flight.at.y) * 0.22;
        let ridge = smooth(160., 20., agl) * 0.10;
        let env = Env { agl, turbulence: (storm + cloud + ridge).min(1.) };
        let ignited_boost = stick.boost && !self.stick.boost;
        let dt = seconds / 2.;
        for _ in 0..2 {
            self.stick = self.flight.step_env(plane, &stick, env, dt);
            let burn = tanker::burn_rate(self.stick.throttle, self.stick.boost);
            self.fuel = (self.fuel - burn * dt).max(0.);
            if self.flight.take_over_g_event() {
                self.camera.shake.shock(0.55);
                self.sounds.play(Cue::Stress, 0.42);
                self.news.caution = Some(("OVER-G  -  AIRFRAME STRESS", 2.8));
                if fighting {
                    tell(&ToServer::OverG);
                }
            }
        }
        if ignited_boost && self.stick.boost {
            self.sounds.play(Cue::Afterburner, 0.85);
            self.camera.shake.shock(0.18);
        }
        let stick = self.stick;
        let load = self.flight.load();
        self.grey = self.grey.max(self.flight.blackout());
        self.red = self.red.max(self.flight.redout() * 0.92);

        self.seek(seconds);
        self.shoot(trigger, seconds);
        if rocket {
            self.launch();
        }
        if flare && fighting && self.flares >= 1. {
            if self.settings.disco && self.threat().is_none() {
                self.tower("Your fireworks permit has expired.");
            }
            self.flares -= 1.;
            tell(&ToServer::Flare);
            self.effects.flares(self.flight.at, self.flight.turn, self.flight.velocity, self.settings.disco);
            self.sounds.play(Cue::Flare, 0.9);
        }
        let team = (self.settings.mode != Mode::Alone).then(|| self.pilot(self.me).map_or(0, |p| p.team));
        let at_base = self.gfx.land.map.layout().repairs(self.flight.at, team);
        let tanker_now = self.sync.server_now(self.now);
        let active_tanker = tanker::active_refueler(tanker_now, self.flight.at);
        let prev_fuel = self.fuel;
        if let Some(t) = active_tanker {
            if self.refueling != Some(t.callsign) && prev_fuel < FUEL - 0.5 {
                self.sounds.play(Cue::Click, 0.75);
            }
            self.fuel = (self.fuel + tanker::TANKER_REFUEL_RATE * seconds).min(FUEL);
            if prev_fuel < FUEL && self.fuel >= FUEL {
                self.sounds.play(Cue::Rearm, 0.8);
                self.news.caution = Some(("FUEL FULL  -  BOOM DISCONNECTED", 2.4));
            }
            self.refueling = Some(t.callsign);
        } else if at_base {
            self.fuel = (self.fuel + tanker::BASE_REFUEL_RATE * seconds).min(FUEL);
            self.refueling = (self.fuel < FUEL).then_some("BASE");
        } else {
            self.refueling = None;
        }
        let faster = if at_base { 4. } else { 1. };
        let prev_missiles = self.missiles.floor() as u8;
        self.missiles = (self.missiles + seconds * faster / missile::RELOAD).min(f32::from(plane.missiles));
        if self.missiles.floor() as u8 > prev_missiles {
            self.sounds.play(Cue::Rearm, 0.65);
        }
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
                | (u8::from(stick.brake) * doing::BRAKE)
                | (u8::from(self.maneuver_status() == Status::Active) * doing::MANEUVER)
                | (u8::from(self.flight.high_g() > 0.25) * doing::HIGH_G);
            tell(&ToServer::Here {
                pose: Pose::new(self.flight.at, self.flight.turn, self.flight.velocity),
                doing: flags,
                throttle: (self.flight.power.min(1.) * 100.) as u8,
            });
        }
        let speed = self.flight.speed();
        let loud = if self.camera.inside { 0.56 } else { 0.78 };
        let sputter = self.flight.sputter();
        let engine_power = self.flight.power * (1. - 0.25 * sputter);
        self.sounds.aircraft(self.prefs.plane);
        self.sounds.engine(engine_power, loud, smooth(115., 420., speed) * 0.52 + smooth(4., 9., load) * 0.25);
        let brake_aero = if stick.brake { smooth(70., 280., speed) } else { 0. };
        let g_ratio = smooth(5.0, plane.max_g + 2.5, load.abs());
        let high_g_aero = (g_ratio * 0.72 + self.flight.high_g() * 0.28).min(1.);
        let stall_aero =
            smooth(plane.stall_speed(self.flight.at.y) * 1.18, plane.stall_speed(self.flight.at.y) * 0.85, speed);
        let mach = speed / dogfight_rules::flight::sound_speed(self.flight.at.y);
        let mach_near = (1. - (mach - 0.98).abs() / 0.08).clamp(0., 1.);
        self.sounds.aero(brake_aero, high_g_aero, stall_aero, mach_near, sputter);
        let alarm = self.threat().map_or(0., |far| 1. - (far / 2600.).min(0.99));
        let rwr = if self.rwr_locked && alarm <= 0. { 1. } else { 0. };
        let lock = (self.lock / missile::LOCK_SECONDS).min(1.);
        self.sounds.warn(alarm, rwr, if self.missiles >= 1. { lock } else { 0. });
        self.sounds.lock_envelope(self.lock_in_envelope);
    }

    /// Position and distance of the nearest missile that follows us.
    pub fn threat_missile(&self) -> Option<(Vec3, f32)> {
        let missiles = self.sync.latest()?.missiles.iter().filter(|m| m.to == Some(self.me));
        missiles.map(|m| (m.at, m.at.distance(self.flight.at))).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Distance of the nearest missile that follows us.
    pub fn threat(&self) -> Option<f32> {
        self.threat_missile().map(|(_, far)| far)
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
        let mut strike_pick: Option<(Slot, Vec3, f32)> = None;
        if self.attacking()
            && let Some(strike) = self.strike
        {
            let layout = self.settings.map.layout();
            let candidates: [(Slot, bool); 3] = [
                (SAM_A, strike.sams[0] > 0),
                (SAM_B, strike.sams[1] > 0),
                (RADAR_SITE, !strike.shield_up() && strike.remaining > 0),
            ];
            for (slot, alive) in candidates {
                if !alive {
                    continue;
                }
                if let Some(pos) = layout.strike_target(slot) {
                    let apart = pos - self.flight.at;
                    let ang = forward.angle_between(apart);
                    if apart.length() < STRIKE_LOCK_RANGE && ang < 0.20 && strike_pick.is_none_or(|p| ang < p.2) {
                        strike_pick = Some((slot, apart, ang));
                    }
                }
            }
        }
        let (slot, seen, target_plane) = if let Some((slot, apart, _)) = strike_pick {
            (Some(slot), Some(apart), None)
        } else {
            (next.map(|p| p.slot), next.map(|p| p.at - self.flight.at), next.copied())
        };
        if slot != self.target {
            self.target = slot;
            self.lock = 0.;
        }
        let mut rate = 0_f32;
        let mut in_env = false;
        if let Some(apart) = seen {
            let far = apart.length();
            let visible = forward.angle_between(apart) < missile::CONE
                && self.gfx.land.visible(self.flight.at, self.flight.at + apart);
            if visible {
                if let Some(foe) = target_plane {
                    let foe_num = self.pilot(foe.slot).map_or(0, |p| p.plane);
                    let foe_stealth = plane(foe_num).stealth;
                    let foe_agl = (foe.at.y - self.gfx.land.surface(foe.at)).max(0.);
                    rate = missile::lock_rate(
                        far,
                        apart,
                        foe.forward(),
                        foe.doing & doing::BOOST != 0,
                        foe_stealth,
                        foe_agl,
                        foe.at.y,
                    );
                    let closing = (self.flight.velocity - foe.velocity).dot(apart.normalize_or_zero());
                    in_env = rate > 0. && missile::in_envelope(far, apart, foe.forward(), closing);
                } else if far < STRIKE_LOCK_RANGE {
                    rate = 1.;
                    in_env = far < STRIKE_LOCK_RANGE * 0.88;
                }
            }
        }
        self.lock_in_envelope = in_env;
        self.lock_slowed = rate > 0. && rate < 0.78;
        self.lock = if rate > 0. {
            (self.lock + seconds * rate).min(missile::LOCK_SECONDS)
        } else {
            (self.lock - seconds * 2.5).max(0.)
        };
        let locking = (self.lock > 0.25 && self.missiles >= 1.)
            .then_some(self.target)
            .flatten()
            .filter(|slot| !Strike::is_site(*slot));
        if locking != self.locked_sent {
            self.locked_sent = locking;
            tell(&ToServer::Lock { at: locking });
        }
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
        let to = self.target.filter(|_| self.locked());
        tell(&ToServer::Missile { at: to });
        let (rack, pylon) = self.plane().rack(self.missiles as u8);
        let Flight { at, turn, velocity, .. } = self.flight;
        self.launches.leave(missile::Missile::leaving(at, turn, velocity, rack), turn, to);
        // The gas that pushes it off.
        for z in [-0.5, 0.5] {
            self.effects.smoke(at + turn * (rack + vec3(0., pylon * 0.4, z)), velocity * 0.96, 0.22, 0.3, 0.8, 0.35);
        }
        let side = rack.x.signum() * f32::from(u8::from(rack.x != 0.));
        self.sounds.play_from(Cue::Thud, 0.9, side * 0.4);
        self.sounds.say(Say::Fox, self.now);
        // The plane is lighter on that side.
        self.camera.shake.kick(vec3(side * 1.1, 0.9, 0.4));
    }

    /// Key `1`: 1st press shoots a portal bolt to the ground; 2nd press warps out of it and leaves
    /// a live air portal behind (1 use per plane per match/round).
    fn trigger_portal(&mut self) {
        match self.portal {
            PortalState::Ready => {
                let forward = self.flight.forward();
                // Bias gently downward so even level flight reliably arcs the portal bolt to the ground.
                let aim = (forward + Vec3::NEG_Y * 0.25).normalize_or(Vec3::NEG_Y);
                let at = self.flight.at + forward * (-self.plane().nose + 2.5);
                let velocity = aim * 920. + self.flight.velocity * 0.65;
                self.portal = PortalState::InFlight { at, velocity, age: 0. };
                self.effects.glow(at, self.flight.velocity, 5.5, 0.14, vec3(0.5, 5.5, 11.));
                self.sounds.play(Cue::Portal, 0.72);
            }
            PortalState::Primed => {
                tell(&ToServer::PortalJump);
                self.portal = PortalState::Used;
                self.sounds.play(Cue::Portal, 0.95);
            }
            PortalState::InFlight { .. } | PortalState::Used => {}
        }
    }

    fn step_portal_shot(&mut self, seconds: f32) {
        let PortalState::InFlight { mut at, mut velocity, mut age } = self.portal else {
            return;
        };
        age += seconds;
        velocity.y -= 190. * seconds;
        at += velocity * seconds;
        self.effects.glow(at, Vec3::ZERO, 2.2, 0.22, vec3(0.3, 4.8, 9.5));
        let surface = self.gfx.land.surface(at);
        if at.y <= surface || age >= 4.5 {
            let ground_at = at.with_y(surface);
            let dir = velocity.with_y(0.).normalize_or(self.flight.forward().with_y(0.).normalize_or(Vec3::NEG_Z));
            tell(&ToServer::PortalGround { at: ground_at, dir });
            self.portal = PortalState::Primed;
            self.effects.portal_warp(ground_at + Vec3::Y * 12., ground_at + Vec3::Y * 12.);
            self.sounds.play_at(Cue::Portal, 0.95, ground_at, &self.camera.view);
        } else {
            self.portal = PortalState::InFlight { at, velocity, age };
        }
    }

    /// Key `2`: release a giant Miku cluster bomb that bursts midair into a carpet of Miku bomblets.
    fn trigger_grape_bomb(&mut self) {
        tell(&ToServer::GrapeBomb);
        self.grape_cooldown = grape::COOLDOWN_MS as f32 / 1000.;
        self.sounds.play(Cue::Thud, 0.95);
        self.camera.shake.kick(vec3(0., 0.9, 0.3));
    }

    fn step_grapes(&mut self, seconds: f32) {
        if self.grapes.is_empty() {
            return;
        }
        let view = self.camera.view;
        let mut events = Vec::new();
        let mut felt = Vec::new();
        for cluster in &mut self.grapes {
            events.clear();
            cluster.step(&self.gfx.land, seconds, &mut events);
            match &cluster.stage {
                GrapeStage::Carrier { at, .. } => {
                    self.effects.glow(*at, Vec3::ZERO, 3.2, 0.14, vec3(0.22, 6.2, 6.8));
                }
                GrapeStage::Cluster(bomblets) => {
                    for b in bomblets.iter().filter(|b| b.alive) {
                        self.effects.glow(b.at, Vec3::ZERO, 1.5, 0.12, vec3(0.25, 5.5, 6.2));
                    }
                }
            }
            for ev in &events {
                match *ev {
                    GrapeEvent::Split(at) => {
                        self.effects.glow(at, Vec3::ZERO, 16., 0.28, vec3(0.25, 9.5, 9.0));
                        self.effects.explosion(at, Vec3::ZERO, 0.65);
                        self.sounds.play_at(Cue::Crack, 1.1, at, &view);
                    }
                    GrapeEvent::Impact(at) => {
                        let water = self.gfx.land.ground(at.x, at.z) < 0.;
                        if water {
                            self.effects.splash(at.with_y(0.), 3.2);
                            self.sounds.play_at(Cue::Splash, 0.95, at.with_y(0.), &view);
                        } else {
                            let ground_at = at.with_y(self.gfx.land.surface(at));
                            self.effects.explosion(ground_at + Vec3::Y * 2., Vec3::ZERO, 1.05);
                            self.still.blast(ground_at, 62., 145., &mut self.effects, &self.gfx.parts);
                            self.effects.scorch(ground_at, 22.);
                            self.effects.earth_plume(ground_at, 26.);
                            self.gfx.crater(ground_at, 22., 3.8);
                            self.sounds.play_at(Cue::Boom, 0.95, ground_at, &view);
                            self.sounds.play_at(Cue::Crack, 1.2, ground_at, &view);
                        }
                        felt.push(at);
                        let near = smooth(420., 25., at.distance(view.eye));
                        if near > 0.01 {
                            let away = self.flight.turn.inverse() * (self.flight.at - at).normalize_or(Vec3::Y);
                            self.camera.shake.kick(away * near * 3.8);
                        }
                    }
                }
            }
        }
        for at in felt {
            self.felt(at, 0.95);
        }
        self.grapes.retain(|c| !c.done());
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
            self.effects.light(from + forward * 1.2, self.flight.velocity, 150., 0.06, vec3(26., 14.5, 5.8));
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
            if dice.roll() < 0.35 {
                self.sounds.play_at(Cue::GunDistant, 0.52, p.at, &self.camera.view);
            }
        }
    }

    fn move_bullets(&mut self) {
        let mut struck = Vec::new();
        let foes: Vec<&Seen> = self.planes.iter().filter(|p| self.foe(p.slot)).collect();
        let size = if self.touch { 9.5 } else { 7.5 };
        let land = &self.gfx.land;
        let parts = &self.gfx.parts;
        let still = &mut self.still;
        let mut hit_sounds = Vec::new();
        let mut bullets = std::mem::take(&mut self.effects.bullets);
        // Rounds move at the end of the frame, so look at the way they are about to go.
        bullets.retain(|b| {
            if b.age > gun::RANGE / gun::SPEED {
                return true;
            }
            if b.mine {
                let hit = foes.iter().find(|p| missile::closest(b.at, b.velocity, p.at, p.velocity, 0.034) < size);
                if let Some(p) = hit {
                    struck.push((p.slot, p.at, p.velocity));
                    return false;
                }
            }
            // Low bullets can strike destructible houses, hangars, wind turbines, fuel trucks & parked jets!
            if b.at.y < land.surface(b.at) + 240. && still.hit_bullet(b.at, b.velocity, 12., &mut self.effects, parts) {
                hit_sounds.push(b.at);
                return false;
            }
            true
        });
        self.effects.bullets = bullets;
        for at in hit_sounds {
            self.sounds.play_at(Cue::Crack, 0.45, at, &self.camera.view);
        }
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
                // Leave room for both sidebars and the keyboard hints below.
                let angle = (self.now / 1000. * 0.16) as f32 + 3.04;
                let jet = plane(self.prefs.plane);
                let far = (-jet.nose * 3.55).max(jet.tip.x * 4.25).max(31.);
                let right = vec3(angle.sin(), 0., -angle.cos());
                let focus = at - (right * 0.065 + Vec3::Y * if self.touch { 0. } else { 0.19 }) * far;
                self.camera.circle(focus, far, angle, 0.52 + 0.13 * (angle * 0.7).sin(), &self.gfx.land, seconds);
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
                self.camera.strength = f32::from(self.prefs.shake.min(2)) / 2.;
                self.camera.follow(&self.flight, long.max(15.), ground, rough, seconds);
            }
            Doing::Dead { by, at, since } => {
                // Allow switching which live plane we are spectating with A/D, Q/E, or Left/Right arrows.
                let step = i32::from(self.controls.hit(&["ArrowRight", "d", "e"], None))
                    - i32::from(self.controls.hit(&["ArrowLeft", "a", "q"], None));
                let mut candidates: Vec<Slot> = self
                    .planes
                    .iter()
                    .filter(|p| p.slot != self.me && (self.strike.is_none() || !self.foe(p.slot)))
                    .map(|p| p.slot)
                    .collect();
                if candidates.is_empty() {
                    candidates = self.planes.iter().filter(|p| p.slot != self.me).map(|p| p.slot).collect();
                }
                candidates.sort_unstable();
                if step != 0 && !candidates.is_empty() {
                    let cur = self.watching.and_then(|w| candidates.iter().position(|&s| s == w)).unwrap_or(0);
                    let next = (cur as i32 + step).rem_euclid(candidates.len() as i32) as usize;
                    self.watching = Some(candidates[next]);
                } else if self.watching.is_some_and(|w| !candidates.contains(&w)) {
                    self.watching = None;
                }
                let picked = self
                    .watching
                    .and_then(|w| self.planes.iter().find(|p| p.slot == w))
                    .or_else(|| {
                        if self.strike.is_some() {
                            self.planes.iter().find(|p| p.slot != self.me && !self.foe(p.slot))
                        } else {
                            by.and_then(|by| self.planes.iter().find(|p| p.slot == by))
                        }
                    })
                    .or_else(|| candidates.first().and_then(|&s| self.planes.iter().find(|p| p.slot == s)))
                    .copied();
                if let Some(p) = picked {
                    self.watching = Some(p.slot);
                }
                match picked {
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
    pub fn own(&self) -> Seen {
        Seen {
            slot: self.me,
            at: self.flight.at,
            turn: self.flight.turn,
            velocity: self.flight.velocity,
            rates: self.flight.rates,
            load: self.flight.load(),
            doing: (u8::from(self.stick.boost) * doing::BOOST)
                | (u8::from(self.firing) * doing::FIRE)
                | (u8::from(self.flight.high_g() > 0.25) * doing::HIGH_G),
            throttle: (self.flight.power.min(1.) * 100.) as u8,
            health: self.health as u8,
            damage: self.flight.damage.bits,
            missiles: self.missiles as u8,
        }
    }

    pub fn plane_thing(
        &self,
        number: u8,
        slot: Slot,
        pose: (Vec3, Quat),
        color: Vec3,
        heat: f32,
        damage: f32,
    ) -> (usize, Thing) {
        let (at, turn) = pose;
        let slot = usize::from(slot);
        let index = usize::from(number).min(PLANES.len() - 1);
        let model = &self.gfx.models[index];
        let mut thing = Thing::new(at, turn, Vec3::splat(model.scale), color);
        thing.paint[3] = model.top;
        // Each aircraft carries its own bespoke real-world operator livery (`index % 16`),
        // plus its two-digit tactical fin number packed above it (`* 16`).
        let seen = 10 + (index * 23 + slot * 37) % 90;
        thing.state = [heat, damage, index as f32 + 16. * seen as f32, plane(number).tip.x];
        (index, thing)
    }

    /// Synchronize sheared 3D structural surfaces directly with the authoritative damage bitmask.
    /// Detached parts dynamically break away with sparks & smoke; base repairs restore them.
    fn update_breakdown(&mut self, seen: &Seen, number: u8, color: Vec3, controls: [f32; 4]) {
        if self.replay.plays() {
            return;
        }
        let (slot, health, at, turn, velocity) = (seen.slot, seen.health, seen.at, seen.turn, seen.velocity);
        let desired = Damage::from_net(seen.damage, f32::from(health)).visual_mask();
        let current = self.broken.get(&slot).copied().unwrap_or(0);
        if desired == current {
            self.prev_health.insert(slot, health);
            return;
        }
        self.prev_health.insert(slot, health);
        let newly_lost = desired & !current;
        if newly_lost != 0 {
            let index = usize::from(number).min(PLANES.len() - 1);
            let (_, base_thing) = self.plane_thing(number, slot, (at, turn), color, 0., 1. - f32::from(health) / 100.);
            let frame = AirframeState {
                plane: index,
                at,
                turn,
                velocity,
                scale: base_thing.stretch.x,
                paint: base_thing.paint,
                state: base_thing.state,
                controls,
            };
            let mut shed_any = false;
            for &part_idx in &BREAKABLE {
                if newly_lost & (1 << part_idx) != 0 {
                    let part = self.gfx.parts[index][part_idx];
                    if part.count > 0 {
                        self.effects.shed_part(frame, part_idx, part);
                        shed_any = true;
                    }
                }
            }
            if shed_any {
                self.sounds.play_at(Cue::Crack, 0.85, at, &self.camera.view);
            }
        }
        if desired == 0 {
            self.broken.remove(&slot);
        } else {
            self.broken.insert(slot, desired);
        }
    }

    /// Push either the whole intact jet (1 draw call) or its remaining attached structural sections.
    fn push_plane(&self, things: &mut Vec<(usize, Thing)>, slot: Slot, (index, thing): (usize, Thing)) {
        let broken = self.broken.get(&slot).copied().unwrap_or(0);
        if broken == 0 || self.replay.plays() {
            things.push((index, thing));
            return;
        }
        for (part_idx, part) in self.gfx.parts[index].iter().enumerate() {
            if (broken & (1 << part_idx)) == 0 && part.count > 0 {
                things.push((part_model(index, part_idx), thing));
            }
        }
    }

    fn draw(&mut self, seconds: f32) {
        let eye = self.camera.view.eye;
        let mut things = self.still.nearby(eye, (self.now / 1000.) as f32);
        let (mut dots, mut beams) = (Vec::new(), Vec::new());
        self.puff_clock += seconds;
        let puff = self.puff_clock > 0.035;
        if puff {
            self.puff_clock = 0.;
        }
        if let Some(strike) = self.strike {
            let layout = self.settings.map.layout();
            let clock_s = (self.now / 1000.) as f32;
            let at = layout.radar();
            scenery::radar(&mut things, at, strike.remaining, clock_s);
            if puff && strike.remaining < dogfight_rules::message::RADAR_HITS {
                let base = at - Vec3::Y * if strike.remaining == 0 { 44. } else { 6. };
                self.effects.smoke(base, vec3(4., 16., 0.), 14., 5., 0.12, 0.8);
                if strike.remaining <= 1 {
                    self.effects.fire(base, Vec3::Y * 15., 12., 1.);
                }
            }
            for (idx, &sam_at) in layout.sam_sites().iter().enumerate() {
                scenery::sam_site(&mut things, sam_at, strike.sams[idx], clock_s);
                if puff && strike.sams[idx] < dogfight_rules::message::SAM_HITS {
                    let base = sam_at - Vec3::Y * if strike.sams[idx] == 0 { 12. } else { 4. };
                    self.effects.smoke(base, vec3(2., 12., 0.), 9., 4., 0.12, 0.75);
                    if strike.sams[idx] == 0 {
                        self.effects.fire(base, Vec3::Y * 10., 7., 1.);
                    }
                }
            }
        }
        if self.aboard() && self.stage.fighting() {
            self.battle.flock.paint(&self.gfx.land, &mut things);
        }
        // Orbiting aerial refueling tankers (built in Blender, assets/air_tanker.bin).
        let tanker_now = self.sync.server_now(self.now);
        let strobe = ((self.now / 450.) as u64).is_multiple_of(3);
        let tanker_model = &self.gfx.models[AIR_TANKER];
        for t in tanker::tankers(tanker_now) {
            let mut thing = Thing::new(t.at, t.turn, Vec3::splat(tanker_model.scale), vec3(0.75, 0.78, 0.82));
            thing.paint[3] = tanker_model.top;
            things.push((AIR_TANKER, thing));
            // Wingtip navigation lights & refueling boom alignment beacon.
            let left_tip = t.at + t.turn * vec3(-19.8, 1.3, 7.6);
            let right_tip = t.at + t.turn * vec3(19.8, 1.3, 7.6);
            dots.push(Dot { at: left_tip, size: 7.5, color: [1.8, 0.15, 0.12, 1.], more: [0., 0., GLOW, 0.] });
            dots.push(Dot { at: right_tip, size: 7.5, color: [0.15, 1.8, 0.35, 1.], more: [0., 0., GLOW, 0.] });
            let boom_glow = if strobe { [1.8, 1.35, 0.2, 1.] } else { [0.9, 0.65, 0.12, 0.85] };
            dots.push(Dot { at: t.boom_tip, size: 9.5, color: boom_glow, more: [0., 0., GLOW, 0.] });
            if puff && t.at.distance_squared(eye) < 9_500_f32.powi(2) {
                for &(ex, ey, ez) in &[(-6.8, -1.7, 0.3), (6.8, -1.7, 0.3), (-12.6, -1.1, 4.4), (12.6, -1.1, 4.4)] {
                    let eng = t.at + t.turn * vec3(ex, ey, ez);
                    self.effects.smoke(eng, t.velocity * 0.08, 3.8, 1.6, 0.09, 0.24);
                }
            }
            if self.aboard() && t.in_refuel_zone(self.flight.at) {
                let probe = self.flight.at + self.flight.turn * vec3(0., 0.55, self.plane().nose * 0.45);
                let col = if self.fuel < FUEL { [0.25, 1.35, 0.95, 0.95] } else { [0.45, 0.95, 1.35, 0.65] };
                beams.push(Beam {
                    a: t.boom_tip.extend(0.75),
                    b: probe.extend(0.55),
                    color_a: [1.4, 1.15, 0.25, 0.95],
                    color_b: col,
                    more: [LINE, 0., 0., 0.],
                });
            }
        }
        let mut focus = eye + self.camera.view.forward * 20.;
        let mut planes = std::mem::take(&mut self.planes);
        planes.retain(|p| p.slot != self.me || self.replay.plays());
        for p in &planes {
            let number = self.pilot(p.slot).map_or(0, |q| q.plane);
            let color = if self.foe(p.slot) { RED } else { BLUE };
            let heat = if p.doing & doing::BOOST != 0 { 1. } else { 0.15 };
            let hyd = if p.damage & bits::HYDRAULICS != 0 { 0.55 } else { 1. };
            let controls =
                self.surfaces.step(p.slot, surfaces::seen(number, plane(number), p), hyd, seconds).to_array();
            self.update_breakdown(p, number, color, controls);
            let mut thing =
                self.plane_thing(number, p.slot, (p.at, p.turn), color, heat, 1. - f32::from(p.health) / 100.);
            thing.1.controls = controls;
            self.push_plane(&mut things, p.slot, thing);
            let load = Load { slot: p.slot, number, left: p.missiles, at: p.at, turn: p.turn };
            self.racks(&mut things, load, seconds);
            self.dress(p, number, &mut beams, &mut dots, puff);
        }
        if self.aboard() {
            let own = self.own();
            let inside = self.inside();
            let number = self.pilot(self.me).map_or(self.prefs.plane, |p| p.plane);
            let mut asked = surfaces::asked(number, &self.stick, self.flight.speed());
            asked.x = (asked.x * (1. + 0.25 * self.flight.high_g())).clamp(-1., 1.);
            let hyd = if self.flight.damage.has(bits::HYDRAULICS) { 0.55 } else { 1. };
            let controls = self.surfaces.step(self.me, asked, hyd, seconds);
            self.update_breakdown(&own, number, BLUE, controls.to_array());
            if !inside {
                let heat = 0.12 + (self.flight.power - 0.9).max(0.) * 0.8;
                let mut thing =
                    self.plane_thing(number, self.me, (own.at, own.turn), BLUE, heat, 1. - self.health / 100.);
                thing.1.controls = controls.to_array();
                self.push_plane(&mut things, self.me, thing);
                let load = Load { slot: self.me, number, left: own.missiles, at: own.at, turn: own.turn };
                self.racks(&mut things, load, seconds);
            } else {
                // First-person 3D fighter cockpit frame + painted nose cone matching the player's jet.
                let long = (-plane(number).nose * 2.).max(15.);
                let seat = own.at + own.turn * vec3(0., 1.25, -long * 0.24);
                let cockpit = &self.gfx.models[gfx::assets::COCKPIT];
                let mut thing = Thing::new(seat, own.turn, Vec3::splat(cockpit.scale), BLUE);
                let camo = usize::from(number).min(PLANES.len() - 1) as f32;
                let caution = f32::from(u8::from(self.threat().is_some() || self.rwr_locked || self.pull_up()));
                let lock_frac = (self.lock / missile::LOCK_SECONDS).clamp(0., 1.);
                let lock_strength = if self.locked() || self.lock_in_envelope { 1. } else { lock_frac };
                thing.state = [caution, 1. - self.health / 100., camo, lock_strength];
                let right = self.flight.right();
                let up = self.flight.up();
                let forward = self.flight.forward();
                thing.controls = [
                    right.y.atan2(up.y),
                    forward.y.clamp(-1., 1.).asin(),
                    self.flight.power.clamp(0., 1.5),
                    (self.flight.load() / 9.).clamp(-0.5, 1.5),
                ];
                #[cfg(feature = "demo")]
                let show_cockpit = !self.bare;
                #[cfg(not(feature = "demo"))]
                let show_cockpit = true;
                if show_cockpit {
                    things.push((gfx::assets::COCKPIT, thing));
                }
            }
            let others = beams.len();
            self.dress(&own, number, &mut beams, &mut dots, puff && !inside);
            if inside {
                beams.truncate(others);
            }
            self.gun_smoke(puff);
            focus = own.at;
        }
        if self.doing == Doing::Menu {
            let (at, turn) = self.show_place();
            let nozzle_heat = 0.12 + 0.88 * (0.5 + 0.5 * ((self.now / 1000.) as f32 * 0.75).sin());
            let mut thing = self.plane_thing(self.prefs.plane, self.me, (at, turn), BLUE, nozzle_heat, 0.);
            thing.1.controls = surfaces::check((self.now / 1000.) as f32).to_array();
            things.push(thing);
            let plane = plane(self.prefs.plane);
            let load = Load { slot: Slot::MAX, number: self.prefs.plane, left: plane.missiles, at, turn };
            self.racks(&mut things, load, seconds);
            let sides: &[f32] = if plane.nozzle.x > 0. { &[1., -1.] } else { &[1.] };
            for side in sides {
                let nozzle = at + turn * (plane.nozzle * vec3(*side, 1., 1.));
                let (beam, dot) = flame(nozzle, turn * Vec3::Z, plane.nozzle_radius, 0.28 + 0.62 * nozzle_heat, *side);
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
        for flown in &missiles {
            let (m, power) = (&flown.now, flown.power());
            let way = m.velocity.normalize_or(Vec3::X);
            let miku = self.settings.miku;
            things.push(launches::missile(m.at, flown.turn, 1., miku, eye));
            // Until the motor lights it only falls.
            if power <= 0. {
                continue;
            }
            let bead = Bead::new(m.at - way * 2., power.sqrt(), Vec3::ZERO, 4.2);
            self.effects.trail((flown.key, 10), bead, 7.);
            // Its fire would blind a camera right behind it.
            let near = flown.known && self.ride.as_ref().is_some_and(|ride| ride.id == m.id);
            let (power, glow) = if near { (0.30 * power, 1.1) } else { (1.3 * power, 7. * power.sqrt()) };
            let tail = if miku { launches::MIKU_TAIL } else { launches::TAIL };
            let exhaust = m.at + flown.turn * Vec3::Z * tail;
            let (beam, mut dot) = flame(exhaust, -way, 0.3, power, (flown.key % 1000) as f32);
            dot.size = glow;
            beams.push(beam);
            dots.push(dot);
        }
        self.effects.paint(&mut things, &mut dots, &mut beams, self.settings.miku.then_some(eye));
        vapour::scraps(eye, &mut dots);
        let clock = (self.now / 1000.) as f32;
        let air = self.gfx.air;
        self.weather.paint(self.gfx.sky(), clock, &mut beams, &mut dots);
        weather::beacons(&self.gfx.land, eye, air.sunlight.w, clock, &mut dots);
        let fogs = self.effects.take_fogs();
        let mut lamps: Vec<Lamp> = Vec::new();
        self.effects.lamps(&mut lamps);
        let mut portal_view: Option<View> = None;
        let mut best_portal_d2 = f32::MAX;
        if let Some(world) = self.sync.latest() {
            Effects::paint_portals(&world.portals, clock, eye, &mut dots, &mut beams, &mut lamps);
            for pair in &world.portals {
                // Place planar render-to-texture portal discs at both portal mouths.
                let g_turn = gfx::towards(-pair.ground_dir);
                things.push((PORTAL_DISC, Thing::new(pair.ground_at, g_turn, Vec3::splat(24.), vec3(0.2, 0.85, 1.4))));
                if let Some(air_at) = pair.air_at {
                    let a_turn = gfx::towards(-pair.air_dir);
                    things.push((PORTAL_DISC, Thing::new(air_at, a_turn, Vec3::splat(24.), vec3(1.5, 0.65, 0.12))));
                    let dg = pair.ground_at.distance_squared(eye);
                    let da = air_at.distance_squared(eye);
                    if da < best_portal_d2 && self.camera.view.sees(air_at, 26.) {
                        best_portal_d2 = da;
                        portal_view = Some(View {
                            eye: pair.ground_at + pair.ground_dir * 4.,
                            forward: pair.ground_dir.normalize_or(Vec3::Y),
                            up: Vec3::Y,
                            fov: 1.18,
                            wide: 1.0,
                        });
                    }
                    if dg < best_portal_d2 && self.camera.view.sees(pair.ground_at, 26.) {
                        best_portal_d2 = dg;
                        portal_view = Some(View {
                            eye: air_at + pair.air_dir * 4.,
                            forward: pair.air_dir.normalize_or(Vec3::NEG_Z),
                            up: Vec3::Y,
                            fov: 1.18,
                            wide: 1.0,
                        });
                    }
                }
            }
        }
        if let PortalState::InFlight { at, velocity, .. } = self.portal {
            Effects::paint_portal_shot(at, velocity, &mut dots, &mut beams, &mut lamps);
        }
        for cluster in &self.grapes {
            match &cluster.stage {
                GrapeStage::Carrier { at, velocity, .. } => {
                    let turn = look(velocity.normalize_or(Vec3::NEG_Y), Vec3::Y);
                    things.push(launches::missile(*at, turn, 1.75, true, eye));
                    lamps.push(Lamp { at: *at, reach: 260., color: vec3(3.5, 16., 17.) });
                }
                GrapeStage::Cluster(bomblets) => {
                    for b in bomblets.iter().filter(|b| b.alive) {
                        things.push(launches::missile(b.at, b.turn(), 0.95, true, eye));
                    }
                }
            }
        }
        for flown in missiles.iter().filter(|m| m.power() > 0.) {
            let m = &flown.now;
            // Miku has it behind her, or it would burn out her colours.
            let behind = if self.settings.miku { m.velocity.normalize_or(Vec3::X) * 14. } else { Vec3::ZERO };
            let flicker = 0.90 + 0.10 * (clock * 47. + f32::from(m.id) * 3.7).sin();
            lamps.push(Lamp { at: m.at - behind, reach: 540., color: vec3(22., 10.5, 3.8) * flown.power() * flicker });
        }
        let film = self.replay.plays();
        let burning = self.planes.iter().filter(|p| p.doing & doing::BOOST != 0 && (film || p.slot != self.me));
        let burning = burning.map(|p| (p.at, p.forward()));
        let own = (self.aboard() && self.stick.boost).then(|| (self.flight.at, self.flight.forward()));
        for (at, forward) in burning.chain(own) {
            lamps.push(Lamp { at: at - forward * 11., reach: 230., color: vec3(9.5, 4.8, 2.8) });
        }

        let stirs = self.stirs();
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
            rush: if flying { smooth(330., 620., speed) + f32::from(u8::from(self.stick.boost)) * 0.35 } else { 0. },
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
        let blast_heat = self.effects.hottest_heat(self.camera.view.eye);
        let heat_slots = match (heat, gun) {
            (Some(a), Some(b)) => [Some(a), Some(b)],
            (Some(a), None) => [Some(a), blast_heat],
            (None, Some(b)) => [blast_heat, Some(b)],
            (None, None) => [blast_heat, None],
        };
        let sun_shows = self.sun_shows();
        self.gfx.draw(&mut Shot {
            view: self.camera.view,
            seconds: (self.now / 1000.) as f32,
            things: &mut things,
            focus,
            dots: &mut dots,
            beams: &beams,
            fogs: &fogs,
            wind: WIND,
            stirs: &stirs,
            mood,
            sun_shows,
            lamps: &mut lamps,
            blasts: &blasts,
            heat: heat_slots,
            scorches: &self.effects.scorches(),
            decals: self.effects.decals(),
            portal_view,
            ink: &page.ink,
        });
        self.page = Some(page);
    }

    /// Who moves the mist: low planes and explosions.
    fn stirs(&self) -> Vec<Stir> {
        let own = self.aboard().then_some((self.flight.at, self.flight.velocity));
        let film = self.replay.plays();
        let others = self.planes.iter().filter(|p| film || p.slot != self.me).map(|p| (p.at, p.velocity));
        let low = |at: Vec3| at.y - self.gfx.land.surface(at) < 220.;
        let planes = others.chain(own).filter(|(at, _)| low(*at));
        let planes = planes.map(|(at, velocity)| {
            let force = smooth(20., 120., velocity.length());
            Stir { at, reach: 17., velocity, force }
        });
        let blasts = self.effects.blasts().into_iter().filter(|b| low(b.at));
        // Those that are half as strong are over already.
        let blasts = blasts.map(|b| Stir { at: b.at, reach: 42., velocity: Vec3::ZERO, force: -b.strength * 26. });
        planes.chain(blasts).filter(|stir| stir.force != 0.).collect()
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
