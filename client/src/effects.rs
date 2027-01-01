//! Smoke, fire, sparks, tracers, vapour and pieces of what used to fly.

pub mod vapour;

use std::collections::{HashMap, VecDeque};

use dogfight_rules::Random;
use dogfight_rules::land::Land;
use dogfight_rules::message::Weapon;
use dogfight_rules::smooth;
use glam::{Quat, Vec3, Vec4, vec3};

use crate::gfx::assets::{
    BOX, CHUTE, MINI_MIKU, PART_CORE, PART_LEFT_FIN, PART_LEFT_STAB, PART_LEFT_TIP, PART_LEFT_WING, PART_NOSE,
    PART_RIGHT_FIN, PART_RIGHT_STAB, PART_RIGHT_TIP, PART_RIGHT_WING, PARTS, PILOT, Part, SHARD, part_model,
};
use crate::gfx::{Beam, Bend, Dot, Fog, Lamp, Thing};
use vapour::Burst;

const SMOKE: f32 = 0.;
const FIRE: f32 = 1.;
const RING: f32 = 2.;
pub const GLOW: f32 = 3.;

pub const LINE: f32 = 0.;
const FLAME: f32 = 1.;
const VAPOUR: f32 = 2.;
/// Air that spins, with water in its core.
const VORTEX: f32 = 4.;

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
    shards: Vec<Shard>,
    pieces: Vec<Piece>,
    pub bullets: Vec<Bullet>,
    /// By whose they are and which one.
    trails: HashMap<(u32, u8), Trail>,
    /// Air that spins above the wings, in this picture only.
    strakes: Vec<Beam>,
    lights: Vec<Light>,
    waves: Vec<Wave>,
    blazes: Vec<Blaze>,
    scorches: Vec<Scorch>,
    casings: Vec<Casing>,
    chutes: Vec<Chute>,
    fuses: Vec<Fuse>,
    fogs: Vec<Fog>,
    bursts: Vec<Burst>,
    puff_clock: f32,
    clock: f32,
    /// What went off by itself since the last look, and how large it was.
    pub bangs: Vec<(Vec3, f32)>,
}

impl Effects {
    pub fn new() -> Self {
        Self {
            dice: Random(0x9E37_79B9_7F4A_7C15),
            particles: Vec::new(),
            shards: Vec::new(),
            pieces: Vec::new(),
            bullets: Vec::new(),
            trails: HashMap::new(),
            strakes: Vec::new(),
            lights: Vec::new(),
            waves: Vec::new(),
            blazes: Vec::new(),
            scorches: Vec::new(),
            casings: Vec::new(),
            chutes: Vec::new(),
            fuses: Vec::new(),
            fogs: Vec::new(),
            bursts: Vec::new(),
            puff_clock: 0.,
            clock: 0.,
            bangs: Vec::new(),
        }
    }

    fn add(&mut self, particle: Particle) {
        if self.particles.len() < 6000 {
            self.particles.push(particle);
        }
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
        p.rise = 5.;
        self.add(p);
    }

    fn sparks(&mut self, at: Vec3, velocity: Vec3, many: u32, speed: f32) {
        for _ in 0..many {
            let way = velocity + self.dice.ball() * speed;
            let life = 0.25 + self.dice.roll() * 0.7;
            let mut p = self.particle(GLOW, at, way, 0.5, life, Vec4::new(7., 3.4, 1.2, 0.));
            p.rise = -14.;
            p.grow = -0.3;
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
        if self.blazes.len() < 18 {
            self.blazes.push(Blaze { at, size, left: seconds });
        }
    }

    /// The ground stays black for the rest of the round.
    pub fn scorch(&mut self, at: Vec3, radius: f32) {
        if self.scorches.iter().any(|mark| mark.at.distance(at) < radius * 0.5) {
            return;
        }
        if self.scorches.len() >= 40 {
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
            Some(blaze) => blaze.left = blaze.left.max(40.),
            None => self.blaze(at, size, 40.),
        }
    }

    /// Another round, and nothing has happened yet.
    pub fn clean(&mut self) {
        self.scorches.clear();
        self.blazes.clear();
    }

    /// Everything that moves is gone. What the battle did to the ground stays.
    pub fn cut(&mut self) {
        let old = std::mem::replace(self, Self::new());
        (self.dice, self.scorches, self.blazes) = (old.dice, old.scorches, old.blazes);
    }

    /// A shell bursts in the air.
    pub fn flak(&mut self, at: Vec3) {
        self.glow(at, Vec3::ZERO, 16., 0.10, vec3(12., 7., 3.));
        self.light(at, Vec3::ZERO, 160., 0.12, vec3(9., 5., 2.));
        self.sparks(at, Vec3::ZERO, 9, 80.);
        for _ in 0..6 {
            let way = self.dice.ball();
            let (size, life) = (3. + self.dice.roll() * 3., 3.5 + self.dice.roll() * 3.);
            self.smoke(at + way * 2., way * 13., size, life, 0.055, 0.8);
        }
    }

    /// `size` 1 is a plane.
    pub fn explosion(&mut self, at: Vec3, velocity: Vec3, size: f32) {
        self.light(at, velocity * 0.2, 800. * size, 0.9, vec3(26., 11.5, 4.4));
        self.waves.push(Wave { at, velocity: Vec3::ZERO, pace: 330., size, age: 0. });
        self.glow(at, velocity * 0.2, 90. * size, 0.22, vec3(14., 8., 4.));
        self.glow(at, velocity * 0.2, 34. * size, 0.7, vec3(5., 2.2, 0.7));
        let mut ring = self.particle(RING, at, Vec3::ZERO, 8. * size, 0.45, Vec4::new(0.9, 0.75, 0.6, 0.));
        ring.grow = 190. * size;
        self.add(ring);
        let many = (26. * size.sqrt()) as u32;
        for i in 0..many {
            let way = self.dice.ball();
            let push = way * (34. * size) + velocity * (0.15 + 0.4 * self.dice.roll());
            let life = 1.1 + self.dice.roll() * 1.5;
            let big = (4. + self.dice.roll() * 7.) * size;
            self.fire(at + way * 3. * size, push, big, life);
            if i % 2 == 0 {
                let life = 4. + self.dice.roll() * 4.;
                self.smoke(at + way * 6. * size, push * 0.45, big * 1.15, life, 0.10, 0.62);
            }
        }
        self.sparks(at, velocity * 0.4, (46. * size) as u32, 95. * size);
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
        if self.pieces.len() < 96 {
            self.pieces.push(Piece {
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
                left: 8.5,
                burns: self.dice.roll() < 0.35,
                heavy: false,
            });
        }
        // Bright sparks, shear flash, smoke puff, and torn hull shrapnel right at the break seam!
        self.sparks(seam_at, frame.velocity * 0.78 + outward * 12., 18, 38.);
        self.glow(seam_at, frame.velocity * 0.8, 4.2, 0.14, vec3(10., 5.5, 2.0));
        self.smoke(seam_at, frame.velocity * 0.45 + outward * 6., 2.2, 2.4, 0.11, 0.65);
        for _ in 0..3 {
            let way = self.dice.ball();
            self.shards.push(Shard {
                at: seam_at + way * 0.8,
                velocity: frame.velocity * 0.75 + outward * 18. + way * 22.,
                turn: Quat::from_scaled_axis(way * 3.),
                spin: self.dice.ball() * 16.,
                size: 0.45 + self.dice.roll() * 0.65,
                left: 5.0,
                burns: false,
                heavy: false,
            });
        }
    }

    /// Catastrophic dynamic breakup on kill or crash: every remaining intact structural section of
    /// this specific aircraft shears apart with weapon-specific blast physics and tumbling debris!
    pub fn shatter_plane(&mut self, frame: AirframeState, parts: &[Part; PARTS], broken_mask: u16, weapon: Weapon) {
        self.explosion(frame.at, frame.velocity, 1.);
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
            let burns = is_core || is_nose || (is_wing && self.dice.roll() < 0.55);
            if is_core {
                core_spawned = true;
            }
            if self.pieces.len() < 128 {
                self.pieces.push(Piece {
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
                    left: if is_core { 12. } else { 9.5 },
                    burns,
                    heavy: is_core,
                });
            }
        }
        // Mix in smaller torn metal shrapnel plates alongside the real airframe sections.
        for i in 0..9 {
            let way = self.dice.ball();
            self.shards.push(Shard {
                at: frame.at + way * 3.5,
                velocity: frame.velocity * (0.45 + 0.45 * self.dice.roll()) + way * 48. + Vec3::Y * up_kick * 0.5,
                turn: Quat::from_scaled_axis(way * 3.),
                spin: self.dice.ball() * 12.,
                size: 0.55 + self.dice.roll() * 1.4,
                left: 7.5,
                burns: i < 3,
                heavy: !core_spawned && i == 0,
            });
        }
        // Secondary fuel & ordnance cook-offs.
        for _ in 0..3 {
            let wait = 0.16 + self.dice.roll() * 1.1;
            let vel = frame.velocity * 0.45;
            let size = 0.24 + self.dice.roll() * 0.30;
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
        if self.pieces.len() < 128 {
            self.pieces.push(Piece {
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
            });
        }
    }

    /// Dynamic structural collapse of a ground building, hangar, fuel truck, or tower when destroyed!
    pub fn collapse_structure(&mut self, at: Vec3, size: Vec3, color: Vec3, volatile: bool) {
        let scale = (size.max_element() / 16.).clamp(0.45, 1.5);
        if volatile {
            self.explosion(at + Vec3::Y * 2., Vec3::Y * 14., 0.9 * scale);
            self.blaze(at, 1.2 * scale, 70.);
            self.scorch(at, 18. * scale);
        } else {
            self.sparks(at + Vec3::Y * (size.y * 0.4), Vec3::Y * 18., 22, 34.);
            self.glow(at + Vec3::Y * 3., Vec3::ZERO, 18. * scale, 0.22, vec3(9., 5., 2.));
            self.scorch(at, 14. * scale);
            self.blaze(at, 0.75 * scale, 45.);
            for _ in 0..14 {
                let way = self.dice.ball();
                let vel = vec3(way.x * 22., 8. + self.dice.roll() * 18., way.z * 22.) * scale;
                let life = 4.5 + self.dice.roll() * 3.;
                self.smoke(at + way * (size * 0.35), vel, 4.5 * scale, life, 0.26, 0.65);
            }
        }
        // Launch 4–6 actual 3D tumbling architectural wall/roof slabs & steel wreckage plates!
        let chunks = if volatile { 6 } else { 5 };
        for i in 0..chunks {
            let way = self.dice.ball();
            let dir = vec3(way.x, 0.55 + self.dice.roll() * 0.85, way.z).normalize_or(Vec3::Y);
            let vel = dir * (16. + self.dice.roll() * if volatile { 36. } else { 22. });
            let slab = vec3(
                (size.x * (0.22 + self.dice.roll() * 0.24)).clamp(1.2, 6.5),
                (size.y * (0.14 + self.dice.roll() * 0.16)).clamp(0.6, 3.5),
                (size.z * (0.22 + self.dice.roll() * 0.24)).clamp(1.2, 6.5),
            );
            let chunk_at =
                at + vec3(way.x * size.x * 0.3, (0.3 + self.dice.roll() * 0.5) * size.y, way.z * size.z * 0.3);
            let tint = color * (0.65 + 0.35 * self.dice.roll());
            let spin = self.dice.ball() * 7.5;
            self.toss_prop(
                BOX,
                chunk_at,
                Quat::from_scaled_axis(way * 2.),
                slab,
                tint,
                vel,
                spin,
                volatile || i < 2,
                false,
            );
        }
        for _ in 0..6 {
            let way = self.dice.ball();
            self.shards.push(Shard {
                at: at + Vec3::Y * (size.y * 0.4) + way * 3.,
                velocity: vec3(way.x * 28., 14. + self.dice.roll() * 24., way.z * 28.),
                turn: Quat::from_scaled_axis(way * 3.),
                spin: self.dice.ball() * 14.,
                size: 0.7 + self.dice.roll() * 1.4,
                left: 6.,
                burns: volatile,
                heavy: false,
            });
        }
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
        self.sparks(at, velocity * 0.93, 26, 34.);
        self.glow(at, velocity, 2.6, 0.08, vec3(8., 5., 2.4));
        for _ in 0..3 {
            let way = self.dice.ball();
            self.smoke(at + way, velocity * 0.7 + way * 9., 0.7, 0.8, 0.12, 0.6);
        }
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
        for _ in 0..(14. * size) as u32 {
            let way = self.dice.ball();
            let up = vec3(way.x * 9., 16. + self.dice.roll() * 26., way.z * 9.) * size;
            let life = 0.9 + self.dice.roll() * 0.9;
            let mut p = self.particle(SMOKE, at, up, 2.2 * size, life, Vec4::new(0.95, 0.97, 1., 0.55));
            p.rise = -26.;
            p.drag = 0.6;
            self.add(p);
        }
    }

    pub fn dust(&mut self, at: Vec3, size: f32) {
        for _ in 0..4 {
            let way = self.dice.ball() * 5. + Vec3::Y * 7.;
            self.smoke(at, way * size, 1.8 * size, 1.4, 0.42, 0.5);
        }
    }

    pub fn hit(&mut self, at: Vec3, velocity: Vec3) {
        self.sparks(at, velocity * 0.9, 7, 45.);
        self.glow(at, velocity, 4.5, 0.09, vec3(7., 5., 3.));
        self.smoke(at, velocity * 0.6, 1.3, 0.7, 0.2, 0.5);
    }

    pub fn flares(&mut self, at: Vec3, turn: Quat, velocity: Vec3, disco: bool) {
        let lamp = if disco { vec3(5., 2., 8.) } else { vec3(8., 5.6, 3.8) };
        self.light(at - Vec3::Y * 12., velocity * 0.72, 420., 2.8, lamp);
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
        self.lights.retain_mut(|light| {
            light.age += seconds;
            light.velocity *= 0.35_f32.powf(seconds);
            light.lamp.at += light.velocity * seconds;
            light.age < light.life
        });
        self.waves.retain_mut(|wave| {
            wave.age += seconds;
            wave.at += wave.velocity * seconds;
            wave.age < 1.1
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
                        self.scorch(at, 26.);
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
            if piece.at.y < land.surface(piece.at) {
                let water = land.ground(piece.at.x, piece.at.z) < 0.;
                if piece.heavy {
                    let at = piece.at.with_y(land.surface(piece.at) + 2.);
                    self.fuses.push(Fuse { wait: 0., at, velocity: Vec3::Y * 14., size: 0.85 });
                    if water {
                        self.splash(at, 2.8);
                    } else {
                        self.blaze(at, 1.15, 85.);
                        self.scorch(at, 28.);
                    }
                } else if water {
                    self.splash(piece.at.with_y(0.), 1.1);
                } else {
                    self.dust(piece.at, 2.4);
                    self.sparks(piece.at, Vec3::Y * 8., 6, 18.);
                }
                return false;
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
            let Blaze { at, size, left } = self.blazes[i];
            let near = self.dice.ball().with_y(0.) * 5. * size;
            let (big, life) = ((3. + self.dice.roll() * 2.5) * size, 0.9 + self.dice.roll() * 0.7);
            // In the end it only smoulders.
            let burns = smooth(12., 34., left);
            if self.dice.roll() < burns {
                self.fire(at + near, Vec3::Y * 5., big * (0.5 + 0.5 * burns), life);
            }
            if self.dice.roll() < 0.42 {
                let up = vec3(0., 13. + self.dice.roll() * 5., 0.) * size.sqrt();
                let life = (12. + self.dice.roll() * 6.) * smooth(0., 14., left).max(0.3);
                let color = Vec4::new(0.05, 0.05, 0.052, 0.60);
                let mut p = self.particle(SMOKE, at + near + Vec3::Y * 6. * size, up, 5. * size, life, color);
                p.drag = 0.88;
                p.grow = 3.6 * size;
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
            let color = vec3(3.4, 1.35, 0.4) * flicker * smooth(8., 34., blaze.left);
            lamps.push(Lamp { at: blaze.at + Vec3::Y * 6., reach: 130. * blaze.size, color });
        }
    }

    pub fn blasts(&self) -> Vec<Bend> {
        let bend = |wave: &Wave| {
            let fade = 1. - wave.age / 1.1;
            Bend { at: wave.at, radius: 6. + wave.pace * wave.age, strength: 0.034 * fade * fade * wave.size.sqrt() }
        };
        self.waves.iter().map(bend).collect()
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
                        _ => (0.55 + old * 3.6, [1.45, 1.38, 1.32, p.strength * (1. - old) * 0.72]),
                    };
                    (p.at.extend(width), color)
                };
                let ((from, color_a), (to, color_b)) = (end(a), end(b));
                let kind = if key.1 < 2 { VORTEX } else { VAPOUR };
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
