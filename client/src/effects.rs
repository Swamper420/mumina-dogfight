//! Smoke, fire, sparks, tracers, vapour and pieces of what used to fly.

pub mod vapour;

use std::collections::{HashMap, VecDeque};

use dogfight_rules::Random;
use dogfight_rules::land::Land;
use dogfight_rules::message::{PortalPair, Weapon};
use dogfight_rules::smooth;
use glam::{Quat, Vec3, Vec4, vec3};

use crate::gfx::assets::{
    CHUTE, MINI_MIKU, PART_CORE, PART_LEFT_FIN, PART_LEFT_STAB, PART_LEFT_TIP, PART_LEFT_WING, PART_NOSE,
    PART_RIGHT_FIN, PART_RIGHT_STAB, PART_RIGHT_TIP, PART_RIGHT_WING, PARTS, PILOT, Part, ROOF_SLAB, RUBBLE_CHUNK,
    SHARD, part_model,
};
use crate::gfx::{Beam, Bend, Decal, Dot, Fog, Lamp, MOST_DECALS, Thing};
use vapour::Burst;

const SMOKE: f32 = 0.;
const FIRE: f32 = 1.;
const RING: f32 = 2.;
pub const GLOW: f32 = 3.;
const FIREBALL: f32 = 5.;

pub const LINE: f32 = 0.;
const FLAME: f32 = 1.;
const VAPOUR: f32 = 2.;
const DEBRIS_SMOKE: f32 = 3.;
/// Air that spins, with water in its core.
const VORTEX: f32 = 4.;
const SPARK: f32 = 6.;

#[derive(Clone, Copy)]
struct Particle {
    at: Vec3,
    velocity: Vec3,
    /// Share of the speed that is left after a second.
    drag: f32,
    /// Metres per second and second upwards.
    rise: f32,
    size: f32,
    grow: f32,
    age: f32,
    life: f32,
    color: Vec4,
    kind: f32,
    seed: f32,
    turn: f32,
    spin: f32,
}

/// An empty case from the gun.
struct Casing {
    at: Vec3,
    velocity: Vec3,
    turn: Quat,
    spin: Vec3,
    left: f32,
}

struct Shard {
    at: Vec3,
    velocity: Vec3,
    turn: Quat,
    spin: Vec3,
    size: f32,
    left: f32,
    burns: bool,
    /// Blows up once more where it falls.
    heavy: bool,
}

struct StreakSpark {
    at: Vec3,
    velocity: Vec3,
    drag: f32,
    gravity: f32,
    width: f32,
    age: f32,
    life: f32,
    color: Vec3,
    smokes: bool,
}

/// An actual sheared-off 3D structural section of a specific aircraft OR destructible map asset.
struct Piece {
    model: usize,
    /// World-space position of the piece's center of mass (`pivot`).
    at: Vec3,
    /// Local center of mass in metres so it spins naturally around its own center.
    pivot: Vec3,
    velocity: Vec3,
    turn: Quat,
    spin: Vec3,
    stretch: Vec3,
    paint: [f32; 4],
    state: [f32; 4],
    controls: [f32; 4],
    /// Aerodynamic lift/flutter strength (flat wings & fins spiral; heavy core drops straight).
    flutter: f32,
    drag: f32,
    left: f32,
    burns: bool,
    heavy: bool,
    /// Bounces once and comes to rest as persistent ground rubble instead of vanishing on impact.
    settles: bool,
    bounces: u8,
    trail_id: Option<u32>,
    cook_off: Option<(f32, u8)>,
    is_aircraft: bool,
}

/// Snapshot of an aircraft at the instant a part shears off or the whole airframe breaks apart.
#[derive(Clone, Copy)]
pub struct AirframeState {
    pub plane: usize,
    pub at: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
    pub scale: f32,
    pub paint: [f32; 4],
    pub state: [f32; 4],
    pub controls: [f32; 4],
}

/// A pilot who got out in time.
struct Chute {
    at: Vec3,
    velocity: Vec3,
    age: f32,
    color: Vec3,
    seed: f32,
    /// Seconds since the feet touched the ground.
    down: f32,
}

/// Seconds until the parachute opens.
const OPENS: f32 = 1.3;

/// A lamp that goes out.
struct Light {
    lamp: Lamp,
    velocity: Vec3,
    age: f32,
    life: f32,
}

/// The front of an explosion.
struct Wave {
    at: Vec3,
    velocity: Vec3,
    /// Metres per second.
    pace: f32,
    size: f32,
    age: f32,
}

/// Burns on the ground, with a column of smoke above.
struct Blaze {
    at: Vec3,
    size: f32,
    left: f32,
    permanent: bool,
}

/// Burnt ground.
struct Scorch {
    at: Vec3,
    radius: f32,
    age: f32,
}

/// Goes off later.
struct Fuse {
    wait: f32,
    at: Vec3,
    velocity: Vec3,
    size: f32,
}

pub struct Bullet {
    pub at: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    /// Can hit somebody. The others' bullets are only for show.
    pub mine: bool,
    bright: bool,
}

/// Points of a trail: place, strength and age.
type Trail = VecDeque<Bead>;

/// A point of a trail.
#[derive(Clone, Copy)]
pub struct Bead {
    pub at: Vec3,
    /// From 0 to 1. Nothing shows at 0.
    pub strength: f32,
    /// How it moves on by itself.
    pub drift: Vec3,
    /// Seconds until it is gone.
    pub life: f32,
    age: f32,
    /// Metres from the start of the trail.
    long: f32,
}

impl Bead {
    pub fn new(at: Vec3, strength: f32, drift: Vec3, life: f32) -> Self {
        Self { at, strength, drift, life, age: 0., long: 0. }
    }
}

pub struct Effects {
    dice: Random,
    particles: Vec<Particle>,
    streaks: Vec<StreakSpark>,
    shards: Vec<Shard>,
    pieces: Vec<Piece>,
    pub bullets: Vec<Bullet>,
    /// By whose they are and which one.
    trails: HashMap<(u32, u8), Trail>,
    next_trail: u32,
    /// Air that spins above the wings, in this picture only.
    strakes: Vec<Beam>,
    lights: Vec<Light>,
    waves: Vec<Wave>,
    blazes: Vec<Blaze>,
    scorches: Vec<Scorch>,
    /// Up to 256 persistent world-space deferred decals (terrain + buildings/bridges/carriers).
    decals: Vec<Decal>,
    /// Persistent fractured rubble & roof slabs resting on the ground around destroyed structures.
    settled: Vec<(usize, Thing)>,
    casings: Vec<Casing>,
    chutes: Vec<Chute>,
    fuses: Vec<Fuse>,
    fogs: Vec<Fog>,
    bursts: Vec<Burst>,
    puff_clock: f32,
    clock: f32,
    /// What went off by itself since the last look, and how large it was.
    pub bangs: Vec<(Vec3, f32)>,
    /// Heavy ground impacts that should deform terrain & blast nearby structures: `(at, radius, depth)`.
    pub craters: Vec<(Vec3, f32, f32)>,
}

impl Effects {
    pub fn new() -> Self {
        Self {
            dice: Random(0x9E37_79B9_7F4A_7C15),
            particles: Vec::new(),
            streaks: Vec::new(),
            shards: Vec::new(),
            pieces: Vec::new(),
            bullets: Vec::new(),
            trails: HashMap::new(),
            next_trail: 100_000,
            strakes: Vec::new(),
            lights: Vec::new(),
            waves: Vec::new(),
            blazes: Vec::new(),
            scorches: Vec::new(),
            decals: Vec::new(),
            settled: Vec::new(),
            casings: Vec::new(),
            chutes: Vec::new(),
            fuses: Vec::new(),
            fogs: Vec::new(),
            bursts: Vec::new(),
            puff_clock: 0.,
            clock: 0.,
            bangs: Vec::new(),
            craters: Vec::new(),
        }
    }

    fn add(&mut self, particle: Particle) {
        if self.particles.len() < 13000 {
            self.particles.push(particle);
        }
    }

    fn add_piece(&mut self, piece: Piece) {
        if self.pieces.len() >= 340 {
            let idx = self.pieces.iter().position(|p| !p.heavy).unwrap_or(0);
            self.pieces.remove(idx);
        }
        self.pieces.push(piece);
    }

    fn alloc_trail(&mut self) -> u32 {
        let id = self.next_trail;
        self.next_trail = if self.next_trail >= u32::MAX - 1 { 100_000 } else { self.next_trail + 1 };
        id
    }

    pub fn queue_fuse(&mut self, wait: f32, at: Vec3, velocity: Vec3, size: f32) {
        self.fuses.push(Fuse { wait, at, velocity, size });
    }

    fn particle(&mut self, kind: f32, at: Vec3, velocity: Vec3, size: f32, life: f32, color: Vec4) -> Particle {
        Particle {
            at,
            velocity,
            drag: 0.3,
            rise: 0.,
            size,
            grow: size * 0.6,
            age: 0.,
            life,
            color,
            kind,
            seed: self.dice.roll() * 10.,
            turn: self.dice.roll() * 6.3,
            spin: self.dice.both() * 0.5,
        }
    }

    pub fn smoke(&mut self, at: Vec3, velocity: Vec3, size: f32, life: f32, shade: f32, solid: f32) {
        let color = Vec3::splat(shade).extend(solid);
        let mut p = self.particle(SMOKE, at, velocity, size, life, color);
        p.grow = size * 1.1;
        self.add(p);
    }

    pub fn glow(&mut self, at: Vec3, velocity: Vec3, size: f32, life: f32, color: Vec3) {
        let mut p = self.particle(GLOW, at, velocity, size, life, color.extend(0.));
        p.grow = 0.;
        p.drag = 1.;
        self.add(p);
    }

    pub fn fire(&mut self, at: Vec3, velocity: Vec3, size: f32, life: f32) {
        let mut p = self.particle(FIRE, at, velocity, size, life, Vec4::ONE);
        // Keep flames oriented skyward with only gentle flicker tilt & sway.
        p.turn = self.dice.both() * 0.24;
        p.spin = self.dice.both() * 0.16;
        p.rise = 7.5 + self.dice.roll() * 4.;
        p.grow = size * 0.35;
        p.drag = 0.42;
        self.add(p);
    }

    pub fn fireball(&mut self, at: Vec3, velocity: Vec3, size: f32, life: f32) {
        let mut p = self.particle(FIREBALL, at, velocity, size, life, Vec4::ONE);
        p.turn = self.dice.roll() * std::f32::consts::TAU;
        p.spin = self.dice.both() * 0.9;
        p.rise = 9.0 + self.dice.roll() * 6.0;
        p.grow = size * 1.05;
        p.drag = 0.30;
        self.add(p);
    }

    pub fn spark_burst(&mut self, at: Vec3, velocity: Vec3, many: u32, speed: f32) {
        for _ in 0..many {
            if self.streaks.len() >= 2600 {
                break;
            }
            let raw = self.dice.ball();
            let way = raw.normalize_or(Vec3::Y) * (0.45 + 0.55 * raw.length().min(1.));
            let vel = velocity + way * speed * (0.45 + 0.85 * self.dice.roll());
            let drag = 0.48 + self.dice.roll() * 0.20;
            let gravity = -18.;
            let width = 0.18 + self.dice.roll() * 0.26;
            let life = 0.65 + self.dice.roll() * 1.20;
            let hot = self.dice.roll();
            let color = vec3(15., 4.8, 0.7).lerp(vec3(22., 13., 4.5), hot);
            let smokes = self.dice.roll() < 0.40;
            self.streaks.push(StreakSpark { at, velocity: vel, drag, gravity, width, age: 0., life, color, smokes });
        }
    }

    /// Buoyant golden ember sparks rising and curling gently in a fire's thermal column.
    fn embers(&mut self, at: Vec3, velocity: Vec3, many: u32, spread: f32) {
        for _ in 0..many {
            let drift = vec3(self.dice.both() * spread, 4. + self.dice.roll() * 3., self.dice.both() * spread);
            let life = 2.4 + self.dice.roll() * 2.8;
            let size = 0.36 + self.dice.roll() * 0.32;
            let hot = self.dice.roll();
            let color = Vec4::new(13. + hot * 3., 4.0 + hot * 1.4, 0.65 + hot * 0.4, 0.);
            let mut p = self.particle(GLOW, at, velocity + drift, size, life, color);
            p.rise = 3.2 + self.dice.roll() * 3.8;
            p.drag = 0.58;
            p.grow = -size * 0.25;
            self.add(p);
        }
    }

    pub fn light(&mut self, at: Vec3, velocity: Vec3, reach: f32, life: f32, color: Vec3) {
        if self.lights.len() < 64 {
            self.lights.push(Light { lamp: Lamp { at, reach, color }, velocity, age: 0., life });
        }
    }

    /// Something on the ground burns for so many seconds.
    pub fn blaze(&mut self, at: Vec3, size: f32, seconds: f32) {
        if self.blazes.len() >= 64 {
            let Some(idx) = self.blazes.iter().position(|b| !b.permanent) else {
                return;
            };
            self.blazes.remove(idx);
        }
        self.blazes.push(Blaze { at, size, left: seconds, permanent: false });
    }

    /// Add a persistent world-space deferred decal (projected onto terrain and structures).
    pub fn decal(&mut self, at: Vec3, normal: Vec3, radius: f32, kind: f32) {
        if self.decals.len() >= MOST_DECALS {
            self.decals.remove(0);
        }
        let seed = self.dice.roll() * 10.;
        self.decals.push(Decal {
            pos_radius: [at.x, at.y, at.z, radius],
            normal_kind: [normal.x, normal.y, normal.z, kind],
            meta: [0., if kind < 0.5 { 1. } else { 0.35 }, seed, 0.],
        });
    }

    pub fn decals(&self) -> &[Decal] {
        &self.decals
    }

    /// The ground stays black for the rest of the round.
    pub fn scorch(&mut self, at: Vec3, radius: f32) {
        self.decal(at, Vec3::Y, radius, 0.);
        if self.scorches.iter().any(|mark| mark.at.distance(at) < radius * 0.45) {
            return;
        }
        if self.scorches.len() >= 64 {
            self.scorches.remove(0);
        }
        self.scorches.push(Scorch { at, radius, age: 0. });
    }

    pub fn scorches(&self) -> Vec<Vec4> {
        let mark = |m: &Scorch| {
            let grown = m.radius * smooth(-0.6, 1.2, m.age);
            Vec4::new(m.at.x, m.at.z, grown, smooth(75., 4., m.age))
        };
        self.scorches.iter().map(mark).collect()
    }

    /// An empty case falls out of the gun.
    pub fn casing(&mut self, at: Vec3, turn: Quat, velocity: Vec3) {
        if self.casings.len() < 160 {
            let push = turn * vec3(4. + self.dice.roll() * 3., -7. - self.dice.roll() * 4., 0.);
            let velocity = velocity * 0.965 + push + self.dice.ball() * 1.5;
            let spin = self.dice.ball() * 26.;
            self.casings.push(Casing { at, velocity, turn, spin, left: 1.6 });
        }
    }

    /// The same, for as long as somebody asks for it.
    pub fn keep_burning(&mut self, at: Vec3, size: f32) {
        match self.blazes.iter_mut().find(|blaze| blaze.at == at) {
            Some(blaze) => {
                blaze.left = blaze.left.max(40.);
                blaze.permanent = true;
            }
            None => {
                if self.blazes.len() >= 64 {
                    let Some(idx) = self.blazes.iter().position(|b| !b.permanent) else {
                        return;
                    };
                    self.blazes.remove(idx);
                }
                self.blazes.push(Blaze { at, size, left: 40., permanent: true });
            }
        }
    }

    /// Another round, and nothing has happened yet.
    pub fn clean(&mut self) {
        self.scorches.clear();
        self.decals.clear();
        self.blazes.clear();
        self.settled.clear();
        self.craters.clear();
    }

    /// Everything that moves is gone. What the battle did to the ground stays.
    pub fn cut(&mut self) {
        let old = std::mem::replace(self, Self::new());
        (self.dice, self.scorches, self.decals, self.blazes, self.settled) =
            (old.dice, old.scorches, old.decals, old.blazes, old.settled);
    }

    /// A shell bursts in the air.
    pub fn flak(&mut self, at: Vec3) {
        self.glow(at, Vec3::ZERO, 26., 0.12, vec3(18., 10., 4.2));
        self.light(at, Vec3::ZERO, 550., 0.22, vec3(42., 22., 8.));
        self.spark_burst(at, Vec3::ZERO, 28, 110.);
        for _ in 0..6 {
            let way = self.dice.ball();
            let big = 5.0 + self.dice.roll() * 4.0;
            let life = 0.25 + self.dice.roll() * 0.17;
            self.fireball(at + way * 1.6, way * 16., big, life);
        }
        for _ in 0..18 {
            let way = self.dice.ball();
            let (size, life) = (6.0 + self.dice.roll() * 6.0, 8.0 + self.dice.roll() * 6.0);
            let shade = 0.03 + self.dice.roll() * 0.03;
            self.smoke(at + way * 2.5, way * 16., size, life, shade, 0.86);
        }
    }

    /// `size` 1 is a plane.
    pub fn explosion(&mut self, at: Vec3, velocity: Vec3, size: f32) {
        // Lights: dramatic warm orange illumination without stacking secondary cook-offs into pure white.
        let light_scale = size.min(1.4);
        self.light(at, velocity * 0.2, 1400. * light_scale, 1.75, vec3(18., 6.8, 1.4));
        self.light(at, velocity * 0.2, 720. * light_scale, 0.12, vec3(14., 8.5, 3.2));
        // Waves & Rings.
        self.waves.push(Wave { at, velocity: Vec3::ZERO, pace: 420., size: size * 1.45, age: 0. });
        let mut outer_ring = self.particle(RING, at, Vec3::ZERO, 14. * size, 0.72, Vec4::new(0.62, 0.52, 0.44, 0.));
        outer_ring.grow = 360. * size;
        self.add(outer_ring);
        let mut inner_ring = self.particle(RING, at, Vec3::ZERO, 7. * size, 0.30, Vec4::new(1.65, 0.58, 0.11, 0.));
        inner_ring.grow = 220. * size;
        self.add(inner_ring);
        // Stage 0: Crisp flash glows (kept tight so ACES preserves rich orange-black fireball contrast).
        self.glow(at, velocity * 0.2, 46. * size, 0.08, vec3(7.5, 3.8, 1.2));
        self.glow(at, velocity * 0.18, 76. * size, 0.28, vec3(2.4, 0.78, 0.12));
        self.glow(at, velocity * 0.15, 34. * size, 0.72, vec3(1.5, 0.42, 0.06));
        // Stage 1: Roiling FIREBALLs + mushroom cap crown + inner FIRE tongues.
        let fireballs = (52. * size.sqrt()).clamp(26., 76.) as u32;
        for _ in 0..fireballs {
            let way = self.dice.ball();
            let big = (9.5 + self.dice.roll() * 16.5) * size;
            let life = 1.8 + self.dice.roll() * 2.0;
            let vel = way * (72. * size)
                + velocity * (0.12 + 0.34 * self.dice.roll())
                + Vec3::Y * (16. + self.dice.roll() * 22.);
            self.fireball(at + way * 9.5 * size, vel, big, life);
        }
        // Mushroom cap & thermal stem: 12 extra upward-surging FIREBALLs in a rising toroidal crown.
        for k in 0..12 {
            let ang = k as f32 * std::f32::consts::TAU / 12. + self.dice.roll() * 0.35;
            let dir = vec3(ang.cos(), 0., ang.sin());
            let vel = dir * (26. * size) + Vec3::Y * ((34. + self.dice.roll() * 24.) * size);
            let big = (11. + self.dice.roll() * 8.) * size;
            let life = 2.2 + self.dice.roll() * 1.4;
            let turn = self.dice.roll() * std::f32::consts::TAU;
            let spin = self.dice.both() * 0.9;
            let rise = 14. + self.dice.roll() * 6.;
            let mut p =
                self.particle(FIREBALL, at + dir * (4. * size) + Vec3::Y * (3. * size), vel, big, life, Vec4::ONE);
            p.turn = turn;
            p.spin = spin;
            p.rise = rise;
            p.grow = big * 1.05;
            p.drag = 0.30;
            self.add(p);
        }
        let tongues = (16. * size.sqrt()).clamp(6., 24.) as u32;
        for _ in 0..tongues {
            let way = self.dice.ball();
            let big = (8. + self.dice.roll() * 8.) * size;
            let life = 1.2 + self.dice.roll() * 1.0;
            let vel = way * (18. * size) + velocity * 0.2 + Vec3::Y * (10. + self.dice.roll() * 10.);
            self.fire(at + way * 2.2 * size, vel, big, life);
        }
        // Stage 2: Towering persistent billowing oily black smoke cloud.
        let smoke_many = (46. * size.sqrt()).clamp(22., 68.) as u32;
        for _ in 0..smoke_many {
            let way = self.dice.ball();
            let smoke_big = (13. + self.dice.roll() * 16.) * size;
            let life = 18. + self.dice.roll() * 14.;
            let shade = 0.014 + self.dice.roll() * 0.022;
            let solid = 0.88 + self.dice.roll() * 0.10;
            let smoke_vel = way * (24. * size) + velocity * 0.16 + Vec3::Y * (6. + self.dice.roll() * 9.);
            let rise = 5.5 + self.dice.roll() * 4.5;
            let mut p = self.particle(
                SMOKE,
                at + way * 4.8 * size,
                smoke_vel,
                smoke_big,
                life,
                Vec4::new(shade, shade * 0.96, shade * 0.92, solid),
            );
            p.rise = rise;
            p.grow = smoke_big * 1.6;
            p.drag = 0.28;
            self.add(p);
        }
        // Stage 3: Blazing spark streaks & buoyant embers.
        self.spark_burst(at, velocity * 0.35, (95. * size).clamp(40., 160.) as u32, 190. * size);
        self.embers(at, velocity * 0.2, (55. * size.sqrt()).clamp(20., 80.) as u32, 36. * size);
    }

    /// A single structural surface (wingtip, fin, stabilizer, or canard) shears off mid-flight when struck!
    pub fn shed_part(&mut self, frame: AirframeState, part_idx: usize, part: Part) {
        if part.count == 0 {
            return;
        }
        let world_at = frame.at + frame.turn * part.pivot;
        let seam_at = frame.at + frame.turn * part.seam;
        let outward = frame.turn * part.pivot.normalize_or(Vec3::Y);
        let kick = outward * (14. + self.dice.roll() * 18.)
            + frame.turn * Vec3::Z * (10. + self.dice.roll() * 14.)
            + self.dice.ball() * 8.;
        let spin_axis =
            (outward.cross(frame.velocity.normalize_or(Vec3::NEG_Z)) + self.dice.ball() * 0.6).normalize_or(Vec3::X);
        let spin = spin_axis * (4.5 + self.dice.roll() * 7.5);
        let mut state = frame.state;
        state[0] = 0.;
        state[1] = state[1].max(0.75);
        let burns = self.dice.roll() < 0.85;
        let trail_id = if burns { Some(self.alloc_trail()) } else { None };
        self.add_piece(Piece {
            model: part_model(frame.plane, part_idx),
            at: world_at,
            pivot: part.pivot,
            velocity: frame.velocity * 0.82 + kick,
            turn: frame.turn,
            spin,
            stretch: Vec3::splat(frame.scale),
            paint: frame.paint,
            state,
            controls: frame.controls,
            flutter: 13.5,
            drag: 0.62,
            left: 22.0,
            burns,
            heavy: false,
            settles: true,
            bounces: 0,
            trail_id,
            cook_off: None,
            is_aircraft: true,
        });
        // Bright sparks, mini fireballs, shear flash, dark smoke puffs, and torn hull shrapnel at the break seam.
        self.spark_burst(seam_at, frame.velocity * 0.78 + outward * 14., 45, 85.);
        for _ in 0..8 {
            let way = self.dice.ball();
            let big = 4.0 + self.dice.roll() * 3.5;
            let life = 0.32 + self.dice.roll() * 0.23;
            self.fireball(seam_at + way * 1.1, frame.velocity * 0.72 + outward * 10. + way * 12., big, life);
        }
        self.glow(seam_at, frame.velocity * 0.8, 7.5, 0.16, vec3(16., 8.5, 3.0));
        for _ in 0..4 {
            let way = self.dice.ball();
            let big = 2.4 + self.dice.roll() * 1.4;
            let life = 3.0 + self.dice.roll() * 1.8;
            let shade = 0.06 + self.dice.roll() * 0.05;
            self.smoke(seam_at + way * 0.9, frame.velocity * 0.45 + outward * 6. + way * 5., big, life, shade, 0.72);
        }
        for i in 0..10 {
            let way = self.dice.ball();
            self.shards.push(Shard {
                at: seam_at + way * 0.8,
                velocity: frame.velocity * 0.75 + outward * 18. + way * 22.,
                turn: Quat::from_scaled_axis(way * 3.),
                spin: self.dice.ball() * 16.,
                size: 0.45 + self.dice.roll() * 0.65,
                left: 5.0,
                burns: i < 4,
                heavy: false,
            });
        }
    }

    /// Catastrophic dynamic breakup on kill or crash: every remaining intact structural section of
    /// this specific aircraft shears apart with weapon-specific blast physics and tumbling debris!
    pub fn shatter_plane(&mut self, frame: AirframeState, parts: &[Part; PARTS], broken_mask: u16, weapon: Weapon) {
        let blast_scale = match weapon {
            Weapon::Missile => 1.75,
            Weapon::Ground => 1.85,
            Weapon::Gun | Weapon::Debris => 1.45,
        };
        self.explosion(frame.at, frame.velocity, blast_scale);
        let (blast_min, blast_max, keep_vel, spin_scale, up_kick) = match weapon {
            Weapon::Missile => (28., 64., 0.62, 1.35, 6.),
            Weapon::Ground => (18., 44., 0.48, 1.20, 28.),
            Weapon::Gun | Weapon::Debris => (14., 38., 0.80, 1.00, 4.),
        };
        let mut core_spawned = false;
        for (part_idx, &part) in parts.iter().enumerate() {
            if part.count == 0 || (broken_mask & (1 << part_idx)) != 0 {
                continue;
            }
            let world_at = frame.at + frame.turn * part.pivot;
            let local_dir = match part_idx {
                PART_CORE => vec3(self.dice.both() * 0.25, -0.35, 0.25),
                PART_NOSE => vec3(self.dice.both() * 0.35, 0.22, -1.0),
                PART_LEFT_WING | PART_LEFT_TIP => vec3(-1.0, 0.25, 0.15),
                PART_RIGHT_WING | PART_RIGHT_TIP => vec3(1.0, 0.25, 0.15),
                PART_LEFT_FIN | PART_RIGHT_FIN => vec3(part.pivot.x.signum() * 0.45, 1.0, 0.25),
                PART_LEFT_STAB | PART_RIGHT_STAB => vec3(part.pivot.x.signum() * 0.9, 0.20, 0.45),
                _ => Vec3::Y,
            }
            .normalize_or(Vec3::Y);
            let outward = frame.turn * local_dir;
            let speed = blast_min + self.dice.roll() * (blast_max - blast_min);
            let is_core = part_idx == PART_CORE;
            let is_nose = part_idx == PART_NOSE;
            let is_wing = matches!(part_idx, PART_LEFT_WING | PART_RIGHT_WING | PART_LEFT_TIP | PART_RIGHT_TIP);
            let piece_vel = frame.velocity * (keep_vel + if is_core { 0.12 } else { self.dice.both() * 0.12 })
                + outward * (if is_core { speed * 0.28 } else { speed })
                + Vec3::Y * (up_kick * (0.5 + self.dice.roll()))
                + self.dice.ball() * 10.;
            let spin = self.dice.ball()
                * spin_scale
                * if is_core {
                    2.6
                } else if is_nose {
                    4.2
                } else {
                    8.5
                };
            let mut state = frame.state;
            state[0] = 0.; // Kill afterburner glow on torn airframe
            state[1] = if is_core || is_nose { 0.98 } else { 0.86 };
            let burns = is_core || is_nose || (is_wing && self.dice.roll() < 0.88) || self.dice.roll() < 0.60;
            let trail_id = burns.then(|| self.alloc_trail());
            let cook_off = if is_core {
                Some((0.20 + self.dice.roll() * 0.25, 5))
            } else if is_nose {
                Some((0.35 + self.dice.roll() * 0.35, 2))
            } else {
                None
            };
            if is_core {
                core_spawned = true;
            }
            self.add_piece(Piece {
                model: part_model(frame.plane, part_idx),
                at: world_at,
                pivot: part.pivot,
                velocity: piece_vel,
                turn: frame.turn,
                spin,
                stretch: Vec3::splat(frame.scale),
                paint: frame.paint,
                state,
                controls: frame.controls,
                flutter: if is_core {
                    0.
                } else if is_nose {
                    2.5
                } else if is_wing {
                    14.
                } else {
                    11.
                },
                drag: if is_core {
                    0.82
                } else if is_nose {
                    0.76
                } else {
                    0.62
                },
                left: if is_core {
                    36.
                } else if is_nose {
                    28.
                } else {
                    24.
                },
                burns,
                heavy: is_core,
                settles: !is_core,
                bounces: 0,
                trail_id,
                cook_off,
                is_aircraft: true,
            });
        }
        // Mix in smaller torn metal shrapnel plates alongside the real airframe sections.
        for i in 0..28 {
            let way = self.dice.ball();
            self.shards.push(Shard {
                at: frame.at + way * 3.5,
                velocity: frame.velocity * (0.45 + 0.45 * self.dice.roll()) + way * 85. + Vec3::Y * up_kick * 0.5,
                turn: Quat::from_scaled_axis(way * 3.),
                spin: self.dice.ball() * 12.,
                size: 0.8 + self.dice.roll() * 1.6,
                left: 14.0,
                burns: i < 14,
                heavy: !core_spawned && i == 0,
            });
        }
        // Tight mid-air fuel-vapor secondary blasts.
        for _ in 0..3 {
            let wait = 0.12 + self.dice.roll() * 0.43;
            let vel = frame.velocity * 0.45;
            let size = 0.70 + self.dice.roll() * 0.40;
            let at = frame.at + vel * wait * 0.8 + self.dice.ball() * 14. - Vec3::Y * 5. * wait * wait;
            self.fuses.push(Fuse { wait, at, velocity: vel, size });
        }
    }

    /// Launch any 3D map prop (sheared wind turbine rotor, radar array panel, roof slab, steel door)
    /// into real 6-DOF tumbling flight with smoke, fire, and ground impact effects!
    #[allow(clippy::too_many_arguments)]
    pub fn toss_prop(
        &mut self,
        model: usize,
        at: Vec3,
        turn: Quat,
        stretch: Vec3,
        color: Vec3,
        velocity: Vec3,
        spin: Vec3,
        burns: bool,
        heavy: bool,
    ) {
        let trail_id = burns.then(|| self.alloc_trail());
        self.add_piece(Piece {
            model,
            at,
            pivot: Vec3::ZERO,
            velocity,
            turn,
            spin,
            stretch,
            paint: color.extend(1.).to_array(),
            state: [0., 0.88, 0., -1.],
            controls: [0.; 4],
            flutter: if heavy { 0. } else { 5.5 },
            drag: 0.72,
            left: 9.0,
            burns,
            heavy,
            settles: false,
            bounces: 0,
            trail_id,
            cook_off: None,
            is_aircraft: false,
        });
    }

    /// Launch a fractured masonry chunk or broken roof slab that bounces and settles on the ground.
    #[allow(clippy::too_many_arguments)]
    pub fn toss_rubble(
        &mut self,
        model: usize,
        at: Vec3,
        turn: Quat,
        stretch: Vec3,
        color: Vec3,
        velocity: Vec3,
        spin: Vec3,
        burns: bool,
        settles: bool,
    ) {
        let seed = self.dice.roll() * 10.;
        self.add_piece(Piece {
            model,
            at,
            pivot: Vec3::ZERO,
            velocity,
            turn,
            spin,
            stretch,
            paint: color.extend(1.).to_array(),
            state: [0., 0.82, 0., seed],
            controls: [0.; 4],
            flutter: if model == ROOF_SLAB { 4.2 } else { 0. },
            drag: if model == ROOF_SLAB { 0.72 } else { 0.86 },
            left: 11.0,
            burns,
            heavy: false,
            settles,
            bounces: 0,
            trail_id: None,
            cook_off: None,
            is_aircraft: false,
        });
    }

    /// Explosive ground-impact dirt/earth fountain + shock dust ring + flying soil clods.
    pub fn earth_plume(&mut self, at: Vec3, radius: f32) {
        let scale = (radius / 16.).clamp(0.55, 2.2);
        // Dark vertical soil & mud geyser.
        let columns = (36. * scale) as u32;
        for _ in 0..columns {
            let spread = self.dice.ball().with_y(0.) * (radius * 0.45);
            let vel = vec3(
                spread.x * 0.9 + self.dice.both() * 10.,
                (42. + self.dice.roll() * 58.) * scale.sqrt(),
                spread.z * 0.9 + self.dice.both() * 10.,
            );
            let life = 2.2 + self.dice.roll() * 1.6;
            let mut p = self.particle(
                SMOKE,
                at + spread * 0.4 + Vec3::Y * 1.5,
                vel,
                5.8 * scale,
                life,
                Vec4::new(0.14, 0.10, 0.07, 0.82),
            );
            p.rise = -22.;
            p.drag = 0.68;
            p.grow = 6.0 * scale;
            self.add(p);
        }
        // Expanding radial ground-hugging pyroclastic shock dust ring.
        for k in 0..28 {
            let ang = k as f32 * std::f32::consts::TAU / 28. + self.dice.roll() * 0.32;
            let dir = vec3(ang.cos(), 0., ang.sin());
            let vel = dir * (20. + self.dice.roll() * 24.) * scale + Vec3::Y * (2.5 + self.dice.roll() * 3.5);
            let life = 6. + self.dice.roll() * 4.;
            let mut p = self.particle(
                SMOKE,
                at + dir * (radius * 0.28) + Vec3::Y * 1.2,
                vel,
                4.8 * scale,
                life,
                Vec4::new(0.30, 0.26, 0.21, 0.66),
            );
            p.rise = 1.4;
            p.drag = 0.42;
            p.grow = 10.5 * scale;
            self.add(p);
        }
        self.spark_burst(at + Vec3::Y * 2., Vec3::Y * 24., 32, 65. * scale);
        // Flying dark earth clods & shattered rock chunks.
        let clods = (14. * scale).min(22.) as usize;
        for _ in 0..clods {
            let way = self.dice.ball();
            let dir = vec3(way.x, 0.75 + self.dice.roll() * 1.1, way.z).normalize_or(Vec3::Y);
            let vel = dir * (18. + self.dice.roll() * 28.) * scale.sqrt();
            let s = (0.7 + self.dice.roll() * 1.3) * scale.sqrt();
            let spin = self.dice.ball() * 11.;
            let settles = self.dice.roll() < 0.35;
            self.toss_rubble(
                RUBBLE_CHUNK,
                at + Vec3::Y * 1.5 + way.with_y(0.) * (radius * 0.25),
                Quat::from_scaled_axis(way * 3.),
                vec3(s * 1.1, s * 0.75, s),
                vec3(0.16, 0.12, 0.08),
                vel,
                spin,
                false,
                settles,
            );
        }
    }

    /// Masonry/plaster chips & dust puff on a non-lethal structural hit.
    pub fn structural_chip(&mut self, at: Vec3, push: Vec3, color: Vec3) {
        let out = push.normalize_or(Vec3::Y);
        self.decal(at, -out, 2.2, 1.);
        let mut p = self.particle(SMOKE, at, out * 7. + Vec3::Y * 4., 2.4, 2.2, Vec4::new(0.38, 0.35, 0.31, 0.58));
        p.drag = 0.45;
        p.grow = 3.2;
        self.add(p);
        let way = self.dice.ball();
        let chunk_scale = 0.7 + self.dice.roll() * 0.8;
        let spin = self.dice.ball() * 12.;
        self.toss_rubble(
            RUBBLE_CHUNK,
            at,
            Quat::from_scaled_axis(way * 3.),
            vec3(0.65, 0.45, 0.60) * chunk_scale,
            color * 0.85,
            out * 14. + way * 10. + Vec3::Y * 6.,
            spin,
            false,
            false,
        );
    }

    /// Ground-hugging collapse dust billow emitted while a building is actively pancaking.
    pub fn collapse_dust(&mut self, at: Vec3, size: Vec3, progress: f32) {
        let footprint = size.x.max(size.z).max(8.);
        let count = if progress < 0.5 { 4 } else { 3 };
        for _ in 0..count {
            let ang = self.dice.roll() * std::f32::consts::TAU;
            let rad = footprint * (0.25 + 0.45 * progress);
            let dir = vec3(ang.cos(), 0., ang.sin());
            let from = at + dir * rad + Vec3::Y * (1.2 + self.dice.roll() * 2.5);
            let vel = dir * (8. + self.dice.roll() * 12.) + Vec3::Y * (2.5 + self.dice.roll() * 5.5);
            let life = 4.2 + self.dice.roll() * 3.4;
            let shade = 0.28 + self.dice.roll() * 0.14;
            let mut p = self.particle(
                SMOKE,
                from,
                vel,
                (3.0 + footprint * 0.18).min(9.5),
                life,
                Vec4::new(shade * 1.06, shade * 1.0, shade * 0.92, 0.68),
            );
            p.drag = 0.48;
            p.rise = 1.6;
            p.grow = (4.0 + footprint * 0.14).min(8.0);
            self.add(p);
        }
    }

    /// High-fidelity structural collapse of a ground building, hangar, fuel truck, or tower:
    /// billowing pyroclastic dust surge, jagged masonry chunks, tumbling roof slabs with rafters,
    /// directional blast ejecta, and persistent ground rubble!
    pub fn collapse_structure(&mut self, at: Vec3, size: Vec3, color: Vec3, push: Vec3, volatile: bool) {
        let scale = (size.max_element() / 16.).clamp(0.48, 1.8);
        let bias = push.clamp_length_max(28.);
        if volatile {
            self.explosion(at + Vec3::Y * 2.5, Vec3::Y * 14. + bias * 0.4, 1.8 * scale);
            self.earth_plume(at, 28. * scale);
            self.blaze(at, 2.2 * scale, 120.);
            self.scorch(at, 36. * scale);
            for _ in 0..3 {
                let wait = 0.22 + self.dice.roll() * 0.83;
                let off = self.dice.ball().with_y(0.) * (size.x.max(size.z) * 0.32);
                let sz = (0.7 + self.dice.roll() * 0.45) * scale;
                self.fuses.push(Fuse {
                    wait,
                    at: at + off + Vec3::Y * (2.5 + self.dice.roll() * 3.),
                    velocity: Vec3::Y * 10.,
                    size: sz,
                });
            }
        } else {
            for _ in 0..12 {
                let off = self.dice.ball().with_y(0.) * (size.x.max(size.z) * 0.25);
                let big = (4.5 + self.dice.roll() * 4.0) * scale;
                let life = 0.65 + self.dice.roll() * 0.50;
                let fy = 2. + self.dice.roll() * size.y * 0.35;
                let vy = 8. + self.dice.roll() * 10.;
                self.fireball(at + off + Vec3::Y * fy, bias * 0.25 + Vec3::Y * vy, big, life);
            }
            self.spark_burst(at + Vec3::Y * (size.y * 0.45), Vec3::Y * 20. + bias * 0.5, 65, 65.);
            self.glow(at + Vec3::Y * 3.5, Vec3::ZERO, 14. * scale, 0.16, vec3(10., 4.2, 1.2));
            self.scorch(at, 20. * scale);
            self.blaze(at, 1.0 * scale, 72.);
            for _ in 0..2 {
                let wait = 0.35 + self.dice.roll() * 0.40;
                let sz = (0.42 + self.dice.roll() * 0.20) * scale;
                self.fuses.push(Fuse { wait, at: at + Vec3::Y * (size.y * 0.35), velocity: Vec3::Y * 8., size: sz });
            }
            // Dense pyroclastic radial concrete/plaster dust surge hugging the ground.
            for k in 0..36 {
                let ang = k as f32 * std::f32::consts::TAU / 36. + self.dice.roll() * 0.24;
                let dir = vec3(ang.cos(), 0., ang.sin());
                let speed = (12. + self.dice.roll() * 20.) * scale;
                let vel = dir * speed + bias * 0.25 + Vec3::Y * (4. + self.dice.roll() * 12.) * scale;
                let life = 10. + self.dice.roll() * 6.;
                let shade = 0.24 + self.dice.roll() * 0.14;
                let solid = 0.68 + self.dice.roll() * 0.14;
                let from = at + dir * (size.x.max(size.z) * 0.28) + Vec3::Y * (1.5 + self.dice.roll() * size.y * 0.3);
                let mut p = self.particle(
                    SMOKE,
                    from,
                    vel,
                    5.2 * scale,
                    life,
                    Vec4::new(shade * 1.05, shade * 0.99, shade * 0.91, solid),
                );
                p.drag = 0.44;
                p.rise = 1.8;
                p.grow = 12. * scale;
                self.add(p);
            }
            // Localized dark smoldering smoke rising from the center of the ruin.
            for _ in 0..18 {
                let off = self.dice.ball().with_y(0.) * (size.x.max(size.z) * 0.24);
                let shade = 0.045 + self.dice.roll() * 0.04;
                let life = 7.5 + self.dice.roll() * 5.5;
                let from = at + off + Vec3::Y * (2. + self.dice.roll() * 3.);
                let vel = bias * 0.12 + Vec3::Y * (5.5 + self.dice.roll() * 6.5);
                let solid = 0.76 + self.dice.roll() * 0.10;
                let mut p = self.particle(
                    SMOKE,
                    from,
                    vel,
                    4.2 * scale,
                    life,
                    Vec4::new(shade, shade * 0.98, shade * 0.95, solid),
                );
                p.drag = 0.62;
                p.rise = 4.2 + self.dice.roll() * 2.8;
                p.grow = 5.2 * scale;
                self.add(p);
            }
        }
        // Launch jagged broken roof slabs with exposed wooden rafters.
        let roofs = 5;
        for i in 0..roofs {
            let way = self.dice.ball();
            let dir = (vec3(way.x, 0.65 + self.dice.roll() * 0.75, way.z) + bias * 0.03).normalize_or(Vec3::Y);
            let vel = dir * (14. + self.dice.roll() * if volatile { 30. } else { 20. });
            let slab_size = vec3(
                (size.x * (0.34 + self.dice.roll() * 0.22)).clamp(2.4, 9.5),
                (size.y * 0.16).clamp(0.7, 2.2),
                (size.z * (0.34 + self.dice.roll() * 0.22)).clamp(2.4, 9.5),
            );
            let chunk_at =
                at + vec3(way.x * size.x * 0.25, (0.55 + self.dice.roll() * 0.35) * size.y, way.z * size.z * 0.25);
            let tint = color * (0.7 + 0.3 * self.dice.roll());
            let spin = self.dice.ball() * 5.5;
            self.toss_rubble(
                ROOF_SLAB,
                chunk_at,
                Quat::from_scaled_axis(way * 2.5),
                slab_size,
                tint,
                vel,
                spin,
                volatile || i == 0,
                true,
            );
        }
        // Launch irregular fractured masonry/concrete chunks (most settle around the ruin!).
        let chunks = 18;
        for i in 0..chunks {
            let way = self.dice.ball();
            let dir = (vec3(way.x, 0.50 + self.dice.roll() * 0.90, way.z) + bias * 0.04).normalize_or(Vec3::Y);
            let vel = dir * (12. + self.dice.roll() * if volatile { 34. } else { 22. });
            let chunk_size = vec3(
                (size.x * (0.14 + self.dice.roll() * 0.16)).clamp(1.0, 4.4),
                (size.y * (0.12 + self.dice.roll() * 0.14)).clamp(0.7, 3.0),
                (size.z * (0.14 + self.dice.roll() * 0.16)).clamp(1.0, 4.4),
            );
            let chunk_at =
                at + vec3(way.x * size.x * 0.36, (0.22 + self.dice.roll() * 0.55) * size.y, way.z * size.z * 0.36);
            let tint = color * (0.62 + 0.38 * self.dice.roll());
            let spin = self.dice.ball() * 9.0;
            self.toss_rubble(
                RUBBLE_CHUNK,
                chunk_at,
                Quat::from_scaled_axis(way * 3.),
                chunk_size,
                tint,
                vel,
                spin,
                volatile && i < 4,
                i < 10,
            );
        }
        for _ in 0..22 {
            let way = self.dice.ball();
            self.shards.push(Shard {
                at: at + Vec3::Y * (size.y * 0.4) + way * 3.,
                velocity: vec3(way.x * 26., 12. + self.dice.roll() * 22., way.z * 26.) + bias * 0.5,
                turn: Quat::from_scaled_axis(way * 3.),
                spin: self.dice.ball() * 14.,
                size: 0.7 + self.dice.roll() * 1.4,
                left: 6.,
                burns: volatile,
                heavy: false,
            });
        }
    }

    /// Burst of cyan/amber portal energy when a plane opens or warps through a portal.
    pub fn portal_warp(&mut self, from: Vec3, to: Vec3) {
        for (at, col) in [(from, vec3(9.5, 4.2, 0.5)), (to, vec3(0.4, 5.2, 9.8))] {
            self.light(at, Vec3::ZERO, 320., 0.55, col);
            self.glow(at, Vec3::ZERO, 38., 0.32, col);
            let mut ring = self.particle(RING, at, Vec3::ZERO, 6., 0.42, col.extend(0.) * 0.14);
            ring.grow = 95.;
            self.add(ring);
            for _ in 0..22 {
                let way = self.dice.ball();
                let life = 0.35 + self.dice.roll() * 0.55;
                let mut p = self.particle(GLOW, at + way * 4., way * 42., 1.4, life, col.extend(0.));
                p.grow = -0.8;
                p.drag = 0.35;
                self.add(p);
            }
        }
    }

    /// Crisp 3D swirling energy rings for all active portal pairs in the world.
    pub fn paint_portals(
        portals: &[PortalPair],
        clock: f32,
        eye: Vec3,
        dots: &mut Vec<Dot>,
        beams: &mut Vec<Beam>,
        lamps: &mut Vec<Lamp>,
    ) {
        const SEGS: usize = 16;
        const RADIUS: f32 = 24.;
        let draw_ring = |at: Vec3,
                         normal: Vec3,
                         rim_col: Vec3,
                         core_col: Vec3,
                         dots: &mut Vec<Dot>,
                         beams: &mut Vec<Beam>,
                         lamps: &mut Vec<Lamp>| {
            if at.distance_squared(eye) > 12_000. * 12_000. {
                return;
            }
            let n = normal.normalize_or(Vec3::Y);
            let u = n.any_orthonormal_vector();
            let v = n.cross(u);
            let spin = clock * 2.6;
            for k in 0..SEGS {
                let a0 = k as f32 * std::f32::consts::TAU / SEGS as f32 + spin;
                let a1 = (k + 1) as f32 * std::f32::consts::TAU / SEGS as f32 + spin;
                let p0 = at + (u * a0.cos() + v * a0.sin()) * RADIUS;
                let p1 = at + (u * a1.cos() + v * a1.sin()) * RADIUS;
                let pulse = 0.78 + 0.22 * (clock * 8. + k as f32 * 0.9).sin();
                let c = (rim_col * pulse).extend(0.).to_array();
                beams.push(Beam {
                    a: p0.extend(1.35),
                    b: p1.extend(1.35),
                    color_a: c,
                    color_b: c,
                    more: [LINE, 0., 0., 0.],
                });
                if k % 2 == 0 {
                    dots.push(Dot {
                        at: p0,
                        size: 5.5 + 1.5 * pulse,
                        color: (rim_col * 0.75 * pulse).extend(0.).to_array(),
                        more: [0., k as f32, GLOW, 0.],
                    });
                }
            }
            // Inner swirling vortex glow + directional exit shimmer.
            dots.push(Dot {
                at,
                size: RADIUS * 1.35,
                color: (core_col * (0.82 + 0.18 * (clock * 5.5).sin())).extend(0.).to_array(),
                more: [clock, 1.3, GLOW, 0.],
            });
            beams.push(Beam {
                a: at.extend(1.1),
                b: (at + n * 28.).extend(0.2),
                color_a: (rim_col * 0.7).extend(0.).to_array(),
                color_b: [0.; 4],
                more: [LINE, 0., 0., 0.],
            });
            lamps.push(Lamp { at, reach: 160., color: rim_col * 0.55 });
        };

        for pair in portals {
            // Ground exit portal: luminous cyan/blue.
            draw_ring(pair.ground_at, pair.ground_dir, vec3(0.4, 5.2, 10.5), vec3(0.15, 1.6, 3.6), dots, beams, lamps);
            // Air entry portal left behind: vibrant amber/orange.
            if let Some(air_at) = pair.air_at {
                draw_ring(air_at, pair.air_dir, vec3(10.5, 4.4, 0.45), vec3(3.4, 1.1, 0.12), dots, beams, lamps);
            }
        }
    }

    /// Render the in-flight portal shot streaking from the jet toward the ground.
    pub fn paint_portal_shot(
        at: Vec3,
        velocity: Vec3,
        dots: &mut Vec<Dot>,
        beams: &mut Vec<Beam>,
        lamps: &mut Vec<Lamp>,
    ) {
        let dir = velocity.normalize_or(Vec3::NEG_Y);
        let tail = at - dir * 32.;
        let head_col = [0.6, 6.5, 12., 0.];
        let tail_col = [0.1, 1.8, 4.2, 0.];
        beams.push(Beam {
            a: tail.extend(0.45),
            b: at.extend(1.4),
            color_a: tail_col,
            color_b: head_col,
            more: [LINE, 0., 0., 0.],
        });
        dots.push(Dot { at, size: 11., color: head_col, more: [0., 0., GLOW, 0.] });
        lamps.push(Lamp { at, reach: 140., color: vec3(0.5, 4.8, 9.5) });
    }

    /// Up and out on a rocket, before the rest blows up.
    pub fn eject(&mut self, at: Vec3, velocity: Vec3, color: Vec3) {
        if self.chutes.len() >= 24 {
            self.chutes.remove(0);
        }
        let push = Vec3::Y * 48. + self.dice.ball().with_y(0.) * 16.;
        let seed = self.dice.roll() * 6.3;
        self.chutes.push(Chute {
            at: at + Vec3::Y * 4.,
            velocity: velocity * 0.6 + push,
            age: 0.,
            color,
            seed,
            down: 0.,
        });
    }

    /// An open parachute, for pictures.
    #[cfg(feature = "demo")]
    pub fn hang(&mut self, at: Vec3, color: Vec3) {
        self.eject(at, Vec3::ZERO, color);
        if let Some(c) = self.chutes.last_mut() {
            (c.at, c.velocity, c.age) = (at, Vec3::ZERO, OPENS + 2.);
        }
    }

    fn step_chutes(&mut self, land: &Land, wind: Vec3, seconds: f32) {
        let mut chutes = std::mem::take(&mut self.chutes);
        chutes.retain_mut(|c| {
            c.age += seconds;
            if c.down > 0. {
                c.down += seconds;
                return c.down < 9.;
            }
            if c.age < 0.5 && self.dice.roll() < seconds * 40. {
                self.smoke(c.at - Vec3::Y, c.velocity * 0.3, 0.7, 1.6, 0.8, 0.5);
            }
            if c.age < OPENS {
                c.velocity *= 0.35_f32.powf(seconds);
                c.velocity.y -= 9.8 * seconds;
            } else {
                // It soon hangs in the wind and sinks.
                let goal = wind - Vec3::Y * 7.;
                c.velocity += (goal - c.velocity) * (1. - (-2.4 * seconds).exp());
            }
            c.at += c.velocity * seconds;
            let ground = land.surface(c.at);
            if c.at.y < ground {
                c.at.y = ground;
                c.down = 1e-3;
                if land.ground(c.at.x, c.at.z) < 0. {
                    self.splash(c.at, 0.5);
                }
            }
            c.age < 240.
        });
        self.chutes = chutes;
    }

    /// A piece of somebody else hits the plane.
    pub fn clang(&mut self, at: Vec3, velocity: Vec3) {
        self.spark_burst(at, velocity * 0.9, 32, 55.);
        for _ in 0..2 {
            let way = self.dice.ball();
            let big = 2.0 + self.dice.roll() * 1.2;
            let life = 0.2 + self.dice.roll() * 0.12;
            self.fireball(at + way * 0.6, velocity * 0.8 + way * 8., big, life);
        }
        self.glow(at, velocity, 4.5, 0.10, vec3(12., 7.5, 3.2));
        for _ in 0..4 {
            let way = self.dice.ball();
            let shade = 0.08 + self.dice.roll() * 0.06;
            let big = 1.2 + self.dice.roll() * 0.8;
            let life = 1.4 + self.dice.roll() * 0.8;
            self.smoke(at + way, velocity * 0.7 + way * 9., big, life, shade, 0.65);
        }
        for _ in 0..2 {
            self.shards.push(Shard {
                at: at + Vec3::Y,
                velocity: velocity * 0.72 + self.dice.ball() * 14. + Vec3::Y * 9.,
                turn: Quat::IDENTITY,
                spin: self.dice.ball() * 15.,
                size: 0.5,
                left: 4.,
                burns: false,
                heavy: false,
            });
        }
    }

    /// Dust or snow behind a plane that flies low over the ground.
    pub fn kick_up(&mut self, at: Vec3, velocity: Vec3, strength: f32, snow: bool) {
        let across = velocity.cross(Vec3::Y).normalize_or(Vec3::X);
        let color = if snow { vec3(0.93, 0.96, 1.) } else { vec3(0.40, 0.35, 0.26) };
        for side in [-1., 1.] {
            let way = velocity * 0.22
                + across * side * (7. + self.dice.roll() * 10.)
                + Vec3::Y * (3. + self.dice.roll() * 6.) * strength;
            let from = at + across * side * (1. + self.dice.roll() * 4.);
            let life = 1.5 + self.dice.roll() * 1.4;
            let solid = if snow { 0.44 } else { 0.30 } * strength;
            let mut p = self.particle(SMOKE, from, way, 1.8 + strength * 1.6, life, color.extend(solid));
            p.rise = -4.;
            p.grow = 6.5;
            self.add(p);
        }
    }

    pub fn splash(&mut self, at: Vec3, size: f32) {
        // Vertical white-water geyser column.
        let geyser = (34. * size).clamp(12., 105.) as u32;
        for _ in 0..geyser {
            let way = self.dice.ball();
            let up = vec3(way.x * 7., 45. + self.dice.roll() * 70., way.z * 7.) * size;
            let life = 1.6 + self.dice.roll() * 1.4;
            let mut p = self.particle(SMOKE, at, up, 4.8 * size, life, Vec4::new(0.84, 0.90, 0.96, 0.50));
            p.rise = -24.;
            p.drag = 0.65;
            p.grow = 4.5 * size;
            self.add(p);
        }
        // Radial spray crown / mist veil.
        let crown = (34. * size).clamp(14., 105.) as u32;
        for _ in 0..crown {
            let ang = self.dice.roll() * std::f32::consts::TAU;
            let dir = vec3(ang.cos(), 0., ang.sin());
            let vel = dir * (18. + self.dice.roll() * 24.) * size + Vec3::Y * (10. + self.dice.roll() * 14.) * size;
            let life = 2.0 + self.dice.roll() * 1.6;
            let mut p =
                self.particle(SMOKE, at + dir * (2. * size), vel, 5.8 * size, life, Vec4::new(0.86, 0.92, 0.97, 0.38));
            p.rise = -14.;
            p.drag = 0.55;
            p.grow = 10. * size;
            self.add(p);
        }
        // Expanding white-foam surface ring.
        let mut ring =
            self.particle(RING, at + Vec3::Y * 0.6, Vec3::ZERO, 6. * size, 0.9, Vec4::new(1.1, 1.18, 1.25, 0.));
        ring.grow = 95. * size;
        self.add(ring);
    }

    pub fn dust(&mut self, at: Vec3, size: f32) {
        for _ in 0..4 {
            let way = self.dice.ball() * 5. + Vec3::Y * 7.;
            self.smoke(at, way * size, 1.8 * size, 1.4, 0.42, 0.5);
        }
    }

    pub fn hit(&mut self, at: Vec3, velocity: Vec3) {
        self.spark_burst(at, velocity * 0.85, 22, 90.);
        for _ in 0..3 {
            let way = self.dice.ball();
            let big = 2.8 + self.dice.roll() * 2.2;
            let life = 0.22 + self.dice.roll() * 0.16;
            self.fireball(at + way * 0.5, velocity * 0.78 + way * 10., big, life);
        }
        self.glow(at, velocity, 7.5, 0.11, vec3(14., 9., 4.5));
        for _ in 0..5 {
            let way = self.dice.ball();
            let big = 2.2 + self.dice.roll() * 1.4;
            let life = 1.5 + self.dice.roll() * 1.0;
            let shade = 0.04 + self.dice.roll() * 0.04;
            self.smoke(at + way * 0.7, velocity * 0.55 + way * 7., big, life, shade, 0.76);
        }
    }

    pub fn flares(&mut self, at: Vec3, turn: Quat, velocity: Vec3, disco: bool) {
        let lamp = if disco { vec3(11., 4.5, 18.) } else { vec3(18., 12.5, 7.8) };
        self.light(at - Vec3::Y * 12., velocity * 0.72, 640., 3.0, lamp);
        for i in 0..8 {
            let side = if i % 2 == 0 { 1. } else { -1. };
            let push = turn * vec3(side * (16. + i as f32 * 5.), -12. - i as f32 * 2., 14.) + self.dice.ball() * 5.;
            let life = 2.6 + self.dice.roll();
            let tint = if disco {
                // Both banks fan out from magenta through turquoise to gold.
                let angle = (i / 2) as f32 * 1.53 + (i % 2) as f32 * 0.45;
                let channel = |x: f32| (0.5 + 0.5 * (angle + x).cos()).powi(3);
                vec3(channel(0.), channel(2.094), channel(-2.094)) * 11.
            } else {
                vec3(10., 6.6, 4.)
            };
            let mut p = self.particle(GLOW, at, velocity * 0.72 + push, 6., life, tint.extend(0.));
            p.rise = -9.;
            p.grow = -1.4;
            p.drag = 0.35;
            // Such a glow leaves smoke behind, see `step`.
            p.spin = if disco { 78. } else { 77. };
            self.add(p);
        }
    }

    pub fn shoot(&mut self, at: Vec3, velocity: Vec3, mine: bool, bright: bool) {
        if self.bullets.len() < 900 {
            self.bullets.push(Bullet { at, velocity, age: 0., mine, bright });
        }
    }

    /// Lengthen the trail of a wing tip or a missile. No strength ends the vapour there.
    pub fn trail(&mut self, key: (u32, u8), mut bead: Bead, gap: f32) {
        let trail = self.trails.entry(key).or_default();
        let last = trail.back().map(|p| p.at);
        if last.is_some_and(|last| last.distance(bead.at) > 500.) {
            trail.clear();
        }
        // The last point stays at the wing until there is enough room for a new one.
        if trail.len() >= 2 && trail[trail.len() - 2].at.distance(bead.at) < gap {
            trail.pop_back();
        }
        bead.long = trail.back().map_or(0., |last| last.long + last.at.distance(bead.at));
        trail.push_back(bead);
    }

    pub fn step(&mut self, land: &Land, wind: Vec3, seconds: f32) {
        let mut smoking = Vec::new();
        self.particles.retain_mut(|p| {
            p.age += seconds;
            p.velocity *= p.drag.powf(seconds);
            p.velocity.y += p.rise * seconds;
            p.at += (p.velocity + if p.kind == SMOKE { wind } else { Vec3::ZERO }) * seconds;
            p.size = (p.size + p.grow * seconds * (1. - 0.5 * p.age / p.life)).max(0.);
            if p.spin >= 77. {
                let tint = if p.spin == 78. { p.color.truncate() / 9. + 0.1 } else { Vec3::splat(0.85) };
                smoking.push((p.at, p.velocity, p.age, tint));
            } else {
                p.turn += p.spin * seconds;
            }
            p.age < p.life
        });
        for (at, velocity, age, tint) in smoking {
            if self.dice.roll() < seconds * 28. {
                let mut smoke = self.particle(SMOKE, at, velocity * 0.1, 1. + age, 2.8, tint.extend(0.42));
                smoke.grow = (1. + age) * 1.1;
                self.add(smoke);
            }
        }
        let mut spark_smoke = Vec::new();
        self.streaks.retain_mut(|s| {
            s.age += seconds;
            s.velocity *= s.drag.powf(seconds);
            s.velocity.y += s.gravity * seconds;
            s.at += s.velocity * seconds;
            if s.smokes && self.dice.roll() < seconds * 14. {
                spark_smoke.push((s.at, s.velocity * 0.12));
            }
            if s.at.y < land.surface(s.at) {
                return false;
            }
            s.age < s.life
        });
        for (at, vel) in spark_smoke {
            self.smoke(at, vel, 0.9, 1.8, 0.06, 0.55);
        }
        self.lights.retain_mut(|light| {
            light.age += seconds;
            light.velocity *= 0.35_f32.powf(seconds);
            light.lamp.at += light.velocity * seconds;
            light.age < light.life
        });
        self.waves.retain_mut(|wave| {
            wave.age += seconds;
            wave.at += wave.velocity * seconds;
            wave.age < 1.6
        });
        self.casings.retain_mut(|case| {
            case.left -= seconds;
            case.velocity *= 0.55_f32.powf(seconds);
            case.velocity.y -= 9.8 * seconds;
            case.at += case.velocity * seconds;
            case.turn = (case.turn * Quat::from_scaled_axis(case.spin * seconds)).normalize();
            case.left > 0.
        });
        self.scorches.iter_mut().for_each(|mark| mark.age += seconds);
        for dec in &mut self.decals {
            dec.meta[0] += seconds;
            dec.meta[1] = smooth(75., 4., dec.meta[0]);
        }
        self.step_chutes(land, wind, seconds);
        self.step_fires(land, seconds);
        self.step_bursts(seconds);
        let mut shards = std::mem::take(&mut self.shards);
        shards.retain_mut(|shard| {
            shard.left -= seconds;
            shard.velocity *= 0.72_f32.powf(seconds);
            shard.velocity.y -= 9.8 * seconds;
            shard.at += shard.velocity * seconds;
            shard.turn = (shard.turn * Quat::from_scaled_axis(shard.spin * seconds)).normalize();
            if shard.burns && self.dice.roll() < seconds * 34. {
                self.fire(shard.at, shard.velocity * 0.3, shard.size * 1.1, 0.7);
                self.smoke(shard.at, shard.velocity * 0.15, shard.size * 1.3, 3.4, 0.09, 0.55);
            }
            if shard.at.y < land.surface(shard.at) {
                let water = land.ground(shard.at.x, shard.at.z) < 0.;
                if shard.heavy {
                    let at = shard.at.with_y(land.surface(shard.at) + 2.);
                    self.fuses.push(Fuse { wait: 0., at, velocity: Vec3::Y * 12., size: 0.7 });
                    if water {
                        self.splash(at, 2.4);
                    } else {
                        self.blaze(at, 1., 80.);
                        self.scorch(at, 24.);
                        self.earth_plume(at, 20.);
                        self.craters.push((at, 20., 3.2));
                    }
                } else if water {
                    self.splash(shard.at.with_y(0.), 0.5);
                } else {
                    self.dust(shard.at, 1.5);
                }
                return false;
            }
            shard.left > 0.
        });
        self.shards = shards;

        let mut pieces = std::mem::take(&mut self.pieces);
        pieces.retain_mut(|piece| {
            piece.left -= seconds;
            piece.velocity *= piece.drag.powf(seconds);
            piece.velocity.y -= 9.8 * seconds;
            // Severed wings & fins flutter and spiral aerodynamically instead of dropping like stones.
            if piece.flutter > 0. {
                let lift_axis = piece.turn * Vec3::Y;
                let wave = (piece.left * 4.3 + piece.pivot.x).sin();
                piece.velocity += lift_axis * (piece.flutter * wave) * seconds;
            }
            piece.at += piece.velocity * seconds;
            piece.turn = (piece.turn * Quat::from_scaled_axis(piece.spin * seconds)).normalize();
            if piece.burns && self.dice.roll() < seconds * 42. {
                let big = if piece.heavy { 3.2 } else { 1.7 };
                self.fire(piece.at, piece.velocity * 0.25, big, 0.75);
                self.smoke(piece.at, piece.velocity * 0.12, big * 1.35, 3.8, 0.08, 0.62);
            } else if !piece.burns && self.dice.roll() < seconds * 16. {
                self.smoke(piece.at, piece.velocity * 0.18, 1.0, 2.2, 0.16, 0.36);
            }
            if piece.burns
                && let Some(tid) = piece.trail_id
            {
                self.trail(
                    (tid, 6),
                    Bead::new(
                        piece.at,
                        if piece.heavy { 1.0 } else { 0.82 },
                        Vec3::Y * 4.,
                        if piece.heavy { 13.5 } else { 10.0 },
                    ),
                    if piece.heavy { 9. } else { 7. },
                );
            }
            if let Some((wait, left)) = &mut piece.cook_off {
                *wait -= seconds;
                if *wait <= 0. {
                    let sz = 0.62 + self.dice.roll() * 0.43;
                    self.explosion(piece.at, piece.velocity * 0.45, sz);
                    self.bangs.push((piece.at, 0.65));
                    *left -= 1;
                    if *left == 0 {
                        piece.cook_off = None;
                    } else {
                        *wait = 0.35 + self.dice.roll() * 0.55;
                    }
                }
            }
            if piece.at.y < land.surface(piece.at) {
                let ground = land.surface(piece.at);
                let water = land.ground(piece.at.x, piece.at.z) < 0.;
                if piece.heavy {
                    let at = piece.at.with_y(ground + 2.);
                    self.fuses.push(Fuse { wait: 0., at, velocity: Vec3::Y * 14., size: 1.65 });
                    if water {
                        self.splash(at, 5.2);
                    } else {
                        self.blaze(at, 2.4, 120.);
                        self.scorch(at, 46.);
                        self.earth_plume(at, 44.);
                        self.craters.push((at, 36., 6.0));
                    }
                    return false;
                } else if water {
                    self.splash(piece.at.with_y(0.), 1.1);
                    return false;
                } else if piece.settles && piece.bounces == 0 && piece.velocity.y < -7. {
                    // Realistic single bounce + skid with dust kick-up before settling!
                    piece.at.y = ground + 0.35;
                    piece.velocity = vec3(piece.velocity.x * 0.48, -piece.velocity.y * 0.28, piece.velocity.z * 0.48);
                    piece.spin *= 0.45;
                    piece.bounces = 1;
                    self.dust(piece.at, 1.8);
                    if piece.is_aircraft {
                        self.spark_burst(piece.at, Vec3::Y * 14., 14, 34.);
                    }
                    return true;
                } else {
                    self.dust(piece.at, 2.2);
                    if !piece.settles {
                        self.spark_burst(piece.at, Vec3::Y * 8., 10, 26.);
                    } else {
                        // Come to rest as persistent fractured rubble on the ground.
                        if self.settled.len() >= 480 {
                            self.settled.remove(0);
                        }
                        if piece.is_aircraft {
                            self.scorch(piece.at, 7.5);
                        }
                        let rest_at = piece.at.with_y(ground + piece.stretch.y * 0.16);
                        let mut state = piece.state;
                        state[1] = if piece.is_aircraft { 0.96 } else { 0.78 };
                        self.settled.push((
                            piece.model,
                            Thing {
                                at: rest_at,
                                turn: piece.turn.to_array(),
                                stretch: piece.stretch,
                                paint: piece.paint,
                                state,
                                controls: [0.; 4],
                            },
                        ));
                    }
                    return false;
                }
            }
            piece.left > 0.
        });
        self.pieces = pieces;

        let mut fallen = Vec::new();
        self.bullets.retain_mut(|b| {
            b.age += seconds;
            b.at += b.velocity * seconds;
            if b.at.y < land.surface(b.at) {
                fallen.push(b.at);
                return false;
            }
            b.age < 1.45
        });
        for at in fallen {
            if self.dice.roll() < 0.6 {
                let ground = land.ground(at.x, at.z);
                if ground < 0. {
                    self.splash(at.with_y(0.), 0.22);
                } else {
                    self.dust(at.with_y(ground), 0.6);
                }
            }
        }
        self.trails.retain(|_, trail| {
            for p in trail.iter_mut() {
                p.age += seconds;
                p.at += (p.drift + wind) * seconds;
            }
            while trail.front().is_some_and(|p| p.age > p.life) {
                trail.pop_front();
            }
            !trail.is_empty()
        });
    }

    fn step_fires(&mut self, land: &Land, seconds: f32) {
        let mut due = Vec::new();
        self.fuses.retain_mut(|fuse| {
            fuse.wait -= seconds;
            if fuse.wait <= 0. {
                due.push((fuse.at, fuse.velocity, fuse.size));
            }
            fuse.wait > 0.
        });
        for (at, velocity, size) in due {
            let at = at.with_y(at.y.max(land.surface(at) + 1.));
            self.explosion(at, velocity, size);
            self.bangs.push((at, size));
        }
        self.blazes.retain_mut(|blaze| {
            blaze.left -= seconds;
            blaze.left > 0.
        });
        self.puff_clock += seconds;
        self.clock = (self.clock + seconds) % 600.;
        if self.puff_clock < 0.22 {
            return;
        }
        self.puff_clock = 0.;
        for i in 0..self.blazes.len() {
            let Blaze { at, size, left, .. } = self.blazes[i];
            // In the end it only smoulders.
            let burns = smooth(12., 34., left);
            if burns > 0.05 {
                let tongues = if self.dice.roll() < 0.5 { 2 } else { 3 };
                for _ in 0..tongues {
                    if self.dice.roll() < burns {
                        let off = self.dice.ball().with_y(0.) * (3.6 * size);
                        let big = (3.0 + self.dice.roll() * 3.2) * size * (0.55 + 0.45 * burns);
                        let life = 0.45 + self.dice.roll() * 0.40;
                        let rise = Vec3::Y * (6.5 + self.dice.roll() * 5.) + self.dice.ball().with_y(0.) * 1.4;
                        self.fire(at + off + Vec3::Y * (0.6 * size), rise, big, life);
                    }
                }
                if self.dice.roll() < 0.55 * burns {
                    let off = self.dice.ball().with_y(0.) * (3.2 * size);
                    self.embers(at + off + Vec3::Y * (2.5 * size), Vec3::Y * 3.5, 1, 2.2);
                }
            }
            if self.dice.roll() < 0.80 {
                let off = self.dice.ball().with_y(0.) * (3.8 * size);
                let up = vec3(0., 20. + self.dice.roll() * 12., 0.) * size.sqrt();
                let life = (22. + self.dice.roll() * 10.) * smooth(0., 14., left).max(0.35);
                let shade = 0.014 + self.dice.roll() * 0.012;
                let color = Vec4::new(shade, shade, shade * 1.04, 0.88);
                let mut p = self.particle(SMOKE, at + off + Vec3::Y * (4.8 * size), up, 8.5 * size, life, color);
                p.drag = 0.86;
                p.rise = 1.6;
                p.grow = 7.5 * size;
                self.add(p);
            }
        }
    }

    /// What shines on everything else.
    pub fn lamps(&self, lamps: &mut Vec<Lamp>) {
        for light in &self.lights {
            let t = light.age / light.life;
            let fade = (1. - t) * (1. - t);
            lamps.push(Lamp { color: light.lamp.color * fade, ..light.lamp });
        }
        for blaze in &self.blazes {
            let flicker = 0.8 + 0.2 * (self.clock * 23.).sin() * (self.clock * 7.3).sin();
            let color = vec3(14., 4.8, 1.1) * flicker * smooth(8., 34., blaze.left);
            lamps.push(Lamp { at: blaze.at + Vec3::Y * 6., reach: 420. * blaze.size, color });
        }
    }

    pub fn blasts(&self) -> Vec<Bend> {
        let bend = |wave: &Wave| {
            let fade = 1. - wave.age / 1.6;
            Bend { at: wave.at, radius: 6. + wave.pace * wave.age, strength: 0.056 * fade * fade * wave.size.sqrt() }
        };
        self.waves.iter().map(bend).collect()
    }

    pub fn hottest_heat(&self, eye: Vec3) -> Option<Bend> {
        let mut best: Option<(f32, Bend)> = None;
        for l in &self.lights {
            if l.age >= 0.9 || l.lamp.reach < 450. {
                continue;
            }
            let dist = eye.distance(l.lamp.at);
            if dist < 480. {
                let t = 1. - l.age / 0.9;
                let near = 1. - dist / 480.;
                let score = t * near * (l.lamp.reach / 1500.).clamp(0.4, 1.5);
                let radius = (12. + 14. * (l.lamp.reach / 2000.).min(1.)).clamp(10., 26.);
                let strength = (0.048 * t * near).clamp(0., 0.048);
                if strength > 0.004 && best.is_none_or(|(s, _)| score > s) {
                    best = Some((score, Bend { at: l.lamp.at, radius, strength }));
                }
            }
        }
        for b in &self.blazes {
            let dist = eye.distance(b.at);
            if dist < 480. {
                let heat = smooth(8., 34., b.left);
                let near = 1. - dist / 480.;
                let score = 0.65 * heat * near * b.size.clamp(0.5, 1.8);
                let radius = (10. + 9. * b.size).clamp(10., 26.);
                let strength = (0.032 * heat * near).clamp(0., 0.042);
                if strength > 0.004 && best.is_none_or(|(s, _)| score > s) {
                    best = Some((score, Bend { at: b.at, radius, strength }));
                }
            }
        }
        best.map(|(_, bend)| bend)
    }

    /// Hand everything to the painter.
    pub fn paint(
        &self,
        things: &mut Vec<(usize, Thing)>,
        dots: &mut Vec<Dot>,
        beams: &mut Vec<Beam>,
        miku_eye: Option<Vec3>,
    ) {
        for p in &self.particles {
            // Every flare carries one, tumbling down.
            if p.kind == GLOW && p.spin >= 77. && miku_eye.is_some_and(|eye| eye.distance_squared(p.at) < 900. * 900.) {
                let axis = vec3(p.seed.sin(), 0.6, p.seed.cos()).normalize();
                let turn = Quat::from_axis_angle(axis, p.age * 5. + p.seed);
                things.push((MINI_MIKU, Thing::new(p.at, turn, Vec3::splat(1.5), Vec3::ONE)));
            }
            let t = p.age / p.life;
            let mut color = p.color;
            match p.kind {
                SMOKE => color.w *= (t * 9.).min(1.) * (1. - t) * (1. - t * 0.4),
                GLOW if p.spin >= 77. => color *= (1. - t * t) * (0.75 + 0.25 * (p.age * 61. + p.seed).sin()),
                GLOW | RING => color *= (1. - t) * (1. - t),
                _ => {}
            }
            dots.push(Dot { at: p.at, size: p.size, color: color.to_array(), more: [p.turn, p.seed, p.kind, t] });
        }
        for shard in &self.shards {
            let mut thing = Thing::new(shard.at, shard.turn, Vec3::splat(shard.size), Vec3::splat(0.12));
            thing.state[1] = 0.7;
            things.push((SHARD, thing));
        }
        for piece in &self.pieces {
            // Offset origin so the part rotates around its own true center of mass (`piece.pivot`).
            let origin = piece.at - piece.turn * piece.pivot;
            let thing = Thing {
                at: origin,
                turn: piece.turn.to_array(),
                stretch: piece.stretch,
                paint: piece.paint,
                state: piece.state,
                controls: piece.controls,
            };
            things.push((piece.model, thing));
        }
        things.extend_from_slice(&self.settled);
        for c in &self.chutes {
            let open = smooth(OPENS, OPENS + 0.8, c.age);
            // It swings below the canopy, which falls over after landing.
            let swing = 0.22 * open * (1. - smooth(OPENS, 40., c.age) * 0.6);
            let clock = c.age * 1.5 + c.seed;
            let fallen = smooth(0.1, 2.2, c.down);
            let sway = Quat::from_rotation_y(c.seed) * Quat::from_rotation_x(clock.sin() * swing * (1. - fallen));
            things.push((PILOT, Thing::new(c.at, sway, Vec3::splat(1.7), Vec3::splat(0.07))));
            if c.age > OPENS {
                let tipped = sway * Quat::from_rotation_z(fallen * 1.45);
                let wide = (0.12 + 0.88 * open) * (1. + 0.03 * (c.age * 7.).sin());
                let size = vec3(wide, 1. - 0.2 * open, wide * (1. - 0.75 * fallen)) * 1.7;
                things.push((CHUTE, Thing::new(c.at, tipped, size, c.color)));
            }
        }
        for case in &self.casings {
            let mut thing = Thing::new(case.at, case.turn, vec3(0.12, 0.12, 0.30), vec3(0.72, 0.46, 0.16));
            thing.state[3] = case.spin.x;
            things.push((SHARD, thing));
        }
        for b in &self.bullets {
            if !b.bright || b.age < 0.012 {
                continue;
            }
            let (length, tint) = if let Some(eye) = miku_eye {
                if eye.distance_squared(b.at) < 450. * 450. {
                    let rotation = crate::gfx::towards(b.velocity.normalize_or(Vec3::NEG_Z));
                    // Larger further away, or nobody would see who it is.
                    let size = 1.1 + b.age.min(0.4) * 6.;
                    things.push((MINI_MIKU, Thing::new(b.at, rotation, Vec3::splat(size), Vec3::ONE)));
                }
                (0.008_f32, Vec4::new(0.4, 6., 5., 0.))
            } else {
                (0.017_f32, Vec4::new(9., 4.6, 1.5, 0.))
            };
            let back = b.velocity * length.min(b.age);
            let color = tint * (1. - b.age * 0.5);
            beams.push(Beam {
                a: (b.at - back).extend(0.05),
                b: b.at.extend(0.16),
                color_a: (color * 0.15).to_array(),
                color_b: color.to_array(),
                more: [LINE, 0., 0., 0.],
            });
        }
        for s in &self.streaks {
            let t = s.age / s.life;
            let fade = (1. - t) * (1. - t * 0.4);
            let raw_tail = s.velocity * 0.048_f32.min(s.age.max(0.014));
            let tail_len = raw_tail.length();
            let tail_vec = if tail_len > 24. {
                raw_tail * (24. / tail_len)
            } else if tail_len < 2.5 && tail_len > 1e-3 {
                raw_tail * (2.5 / tail_len)
            } else {
                raw_tail
            };
            let seed = (s.width * 37. + s.color.x) % 10.;
            beams.push(Beam {
                a: (s.at - tail_vec).extend(s.width * 0.35),
                b: s.at.extend(s.width),
                color_a: (s.color * 0.18 * fade).extend(0.).to_array(),
                color_b: (s.color * fade).extend(0.).to_array(),
                more: [SPARK, seed, 0., 0.],
            });
        }
        for (key, trail) in &self.trails {
            for (a, b) in trail.iter().zip(trail.iter().skip(1)) {
                if a.strength + b.strength <= 0.02 {
                    continue;
                }
                let seed = (key.0 % 97) as f32 * 1.7 + f32::from(key.1) * 3.1;
                let end = |p: &Bead| {
                    let old = p.age / p.life;
                    let (width, color) = match key.1 {
                        0 | 1 => vapour::twist(old, p.strength),
                        // Behind engines it takes a moment until the steam freezes.
                        2 | 3 => {
                            let solid = p.strength * smooth(0., 0.05, old) * (1. - old);
                            (0.7 + old * 6., [1.5, 1.5, 1.52, solid * 0.6])
                        }
                        6 => (2.4 + old * 11.5, [0.045, 0.042, 0.040, p.strength * (1. - old) * 0.94]),
                        _ => (0.55 + old * 3.6, [1.45, 1.38, 1.32, p.strength * (1. - old) * 0.72]),
                    };
                    (p.at.extend(width), color)
                };
                let ((from, color_a), (to, color_b)) = (end(a), end(b));
                let kind = match key.1 {
                    0 | 1 => VORTEX,
                    6 => DEBRIS_SMOKE,
                    _ => VAPOUR,
                };
                beams.push(Beam { a: from, b: to, color_a, color_b, more: [kind, seed, a.long, b.long] });
            }
        }
        beams.extend(self.strakes.iter());
    }
}

/// The flame behind a nozzle.
pub fn flame(at: Vec3, back: Vec3, radius: f32, power: f32, seed: f32) -> (Beam, Dot) {
    let long = radius * (5. + 15. * power);
    let beam = Beam {
        a: at.extend(radius * 0.92),
        b: (at + back * long).extend(radius * 0.92),
        color_a: [power, power, power, 0.],
        color_b: [power, power, power, 0.],
        more: [FLAME, seed, 0., 0.],
    };
    let dot = Dot {
        at: at + back * radius,
        size: radius * 6.5,
        color: [1.5 * power, 0.75 * power, 0.42 * power, 0.],
        more: [0., seed, GLOW, 0.],
    };
    (beam, dot)
}
