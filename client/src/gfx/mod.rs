//! Draws the battle: shadows, land, sea and sky, then clouds, smoke and fire, and finally what a
//! camera makes of it.

pub mod air;
pub mod assets;
mod fittings;
mod foliage;
mod land;
mod mist;
mod pipes;
mod plating;
mod roads;
mod targets;
pub mod text;
pub mod ui;

use bytemuck::{Pod, Zeroable};
use dogfight_rules::land::{Land, Map};
use dogfight_rules::message::{Season, Sky};
use dogfight_rules::smooth;
use glam::{Mat4, Quat, Vec2, Vec3, Vec4, vec2, vec3};
use mumina_arcade_sdk::gpu::{self, Canvas};
use mumina_arcade_sdk::{ClientStart, Screen, wgpu};

use air::Air;
use assets::{Model, PARTS, Part};
use land::Pieces;
pub use mist::Stir;
use mist::{Drift, MOST_STIRS, Stirred};
use pipes::{
    LAMP_FACE_STRIDE, LAMP_SHADOW_COLS, LAMP_SHADOW_FACE, LAMP_SHADOWS, MOST_GRASS, MOST_WOODS, Pipes, WIDE_SHADOW_SIDE,
};
use targets::Targets;

const NEAR: f32 = 0.6;
/// Near clip plane for omnidirectional point-light shadow maps (matches `common.wgsl`).
const LAMP_NEAR: f32 = 2.0;
const MOST_THINGS: usize = 4600;
const MOST_DOTS: usize = 16384;
const MOST_BEAMS: usize = 12288;
const MOST_FOGS: usize = 48;
pub const MOST_DECALS: usize = 256;
const MOST_INK: usize = 120_000;

/// Where the camera is and looks.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    /// From the bottom to the top, in radians.
    pub fov: f32,
    /// Width by height.
    pub wide: f32,
}

impl View {
    pub fn right(&self) -> Vec3 {
        self.forward.cross(self.up)
    }

    /// From near the eye to the screen.
    fn matrix(&self) -> Mat4 {
        Mat4::perspective_infinite_reverse_rh(self.fov, self.wide, NEAR)
            * Mat4::look_to_rh(Vec3::ZERO, self.forward, self.up)
    }

    /// Where a point is on the screen, from 0 to 1, and how far ahead.
    pub fn project(&self, at: Vec3) -> (Vec2, f32) {
        let near = at - self.eye;
        let deep = near.dot(self.forward);
        let tall = (self.fov / 2.).tan() * deep.abs().max(0.01);
        let on = vec2(near.dot(self.right()) / (tall * self.wide), -near.dot(self.up) / tall);
        (on * 0.5 + 0.5, deep)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Scene {
    view: Mat4,
    back: Mat4,
    shade: Mat4,
    eye: Vec4,
    forward: Vec4,
    size: Vec4,
    quality: Vec4,
    mood: Vec4,
    lens: Vec4,
    blasts: [Vec4; 4],
    lamps: [Vec4; 32],
    extra: Vec4,
    heat: [Vec4; 2],
    air: Air,
    wide: Mat4,
    scorch: [Vec4; 16],
    field: Vec4,
    bases: [Vec4; 2],
    flags: Vec4,
    sight: Vec4,
    drift: Vec4,
    shift: Vec4,
    stirs: [Vec4; MOST_STIRS * 2],
    /// Previous frame view matrix for per-pixel velocity motion blur.
    prev_view: Mat4,
    /// x: active decal count, yzw: camera eye delta since previous frame.
    cam_vel: Vec4,
}

/// One persistent world-space deferred decal (projected onto terrain, buildings, bridges & carriers).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Decal {
    /// World xyz + radius in w.
    pub pos_radius: [f32; 4],
    /// Surface normal xyz + kind in w (0 = crater/scorch, 1 = blast/bullet soot, 2 = oil/fuel burn).
    pub normal_kind: [f32; 4],
    /// Age (s), ember glow (0..1), seed, unused.
    pub meta: [f32; 4],
}

/// One copy of a model.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Thing {
    /// In the world. Made relative to the eye when drawn.
    pub at: Vec3,
    pub turn: [f32; 4],
    pub stretch: Vec3,
    /// Colour, and for planes the height of the fins.
    pub paint: [f32; 4],
    /// Heat, damage, camouflage and 8 times the number on the fins, and half the wing span or a seed.
    pub state: [f32; 4],
    /// Nose up, right wing down, nose right, and airbrake or swept wings.
    pub controls: [f32; 4],
}

impl Thing {
    pub fn new(at: Vec3, turn: Quat, stretch: Vec3, paint: Vec3) -> Self {
        Self {
            at,
            turn: turn.to_array(),
            stretch,
            paint: paint.extend(1.).to_array(),
            state: [0.; 4],
            controls: [0.; 4],
        }
    }
}

/// A puff of smoke, fire or light.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Dot {
    pub at: Vec3,
    pub size: f32,
    pub color: [f32; 4],
    /// Turn, seed, kind and age.
    pub more: [f32; 4],
}

/// A line of light or vapour.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Beam {
    /// With half the width.
    pub a: Vec4,
    pub b: Vec4,
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    /// Kind and seed.
    pub more: [f32; 4],
}

/// Fog as a volume around a plane, see `fog.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Fog {
    /// With the length of one unit.
    pub at: Vec4,
    /// With how thick it is, from 0 to 1.
    pub back: Vec4,
    /// With a seed.
    pub right: Vec4,
    /// Kind, how torn, where the wing tips are, and whether above or below the wings.
    pub shape: Vec4,
}

/// What is not a thing but how it feels.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mood {
    pub grey: f32,
    pub red: f32,
    pub rush: f32,
    pub jolt: f32,
    /// Water on the lens.
    pub wet: f32,
    /// Too bright for the eyes.
    pub flash: f32,
    /// Disturbs what the screens in the cockpit show.
    pub glitch: f32,
    /// How much light the lens keeps out, from 0 to 1.
    pub stop: f32,
}

/// Something bright that lights up its surroundings.
#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub at: Vec3,
    pub reach: f32,
    pub color: Vec3,
}

impl Lamp {
    /// How much it matters for the picture.
    fn weight(&self, eye: Vec3) -> f32 {
        let far = (self.at.distance(eye) - self.reach).max(0.) + 30.;
        self.color.element_sum() * self.reach / far
    }
}

/// Air that bends light: where, how far around and how strongly.
#[derive(Clone, Copy, Debug)]
pub struct Bend {
    pub at: Vec3,
    pub radius: f32,
    pub strength: f32,
}

/// Everything in one picture.
pub struct Shot<'a> {
    pub view: View,
    pub seconds: f32,
    /// Model and copy.
    pub things: &'a mut Vec<(usize, Thing)>,
    /// Shadows fall sharply around here.
    pub focus: Vec3,
    pub dots: &'a mut Vec<Dot>,
    pub beams: &'a [Beam],
    pub fogs: &'a [Fog],
    /// Which way the mist drifts, and who stirs it.
    pub wind: Vec3,
    pub stirs: &'a [Stir],
    pub mood: Mood,
    pub sun_shows: f32,
    pub lamps: &'a mut Vec<Lamp>,
    /// Shock waves.
    pub blasts: &'a [Bend],
    /// Behind the nozzles, and at a hot gun.
    pub heat: [Option<Bend>; 2],
    /// Burnt ground: x and z, radius, and how much of it still glows.
    pub scorches: &'a [Vec4],
    /// Up to 256 world-space deferred decals (terrain + structures).
    pub decals: &'a [Decal],
    /// Optional secondary camera for live render-to-texture portal view.
    pub portal_view: Option<View>,
    pub ink: &'a [ui::Ink],
}

/// How much the graphics card has to do, from 0 to 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality(pub u8);

impl Quality {
    fn pick<T: Copy>(self, all: [T; 4]) -> T {
        all[usize::from(self.0.min(3))]
    }

    /// Pixels of the scene for one of the screen.
    fn scale(self, touch: bool) -> f32 {
        self.pick(if touch { [0.45, 0.6, 0.8, 1.] } else { [0.6, 0.8, 1., 1.] })
    }
}

pub struct Gfx {
    device: wgpu::Device,
    queue: wgpu::Queue,
    canvas: Canvas,
    screen: Screen,
    quality: Quality,
    sky: Sky,
    pub air: Air,
    pipes: Pipes,
    targets: Targets,
    mist: Stirred,
    pieces: Pieces,
    pub land: Land,
    cratered: bool,
    prev_view: Mat4,
    prev_eye: Vec3,
    pub models: Vec<Model>,
    pub parts: Vec<[Part; PARTS]>,
    /// The first town and from where to look at it, for pictures.
    #[cfg(feature = "demo")]
    pub town: (Vec3, Vec3),
}

impl Gfx {
    pub fn new(start: &ClientStart, quality: Quality) -> Self {
        let (device, queue) = gpu::open(start).expect("`gpu = true` in game.toml asks for one");
        let land = Map::default().detailed();
        let canvas = Canvas::new(&device, start.screen);
        let (pipes, models, parts) = Pipes::new(&device, &queue, &land);
        let mist = Stirred::new(&device, &queue, &land);
        let targets = Targets::new(&device, &pipes, &canvas, &mist, quality.scale(start.screen.touch));
        Self {
            pieces: Pieces::new(&land),
            device,
            queue,
            canvas,
            screen: start.screen,
            quality,
            sky: Sky::DAY,
            air: Air::of(Sky::DAY, Map::default().layout().latitude),
            pipes,
            targets,
            mist,
            land,
            cratered: false,
            prev_view: Mat4::IDENTITY,
            prev_eye: Vec3::ZERO,
            models,
            parts,
            #[cfg(feature = "demo")]
            town: (Vec3::ZERO, Vec3::X),
        }
    }

    pub fn size(&self) -> Vec2 {
        let (width, height) = self.canvas.size();
        vec2(width as f32, height as f32)
    }

    pub fn set_quality(&mut self, quality: Quality) {
        if self.quality != quality {
            self.quality = quality;
            self.resize(self.screen);
        }
    }

    /// Only the terrain textures change. Reuse the pipelines, render targets and models.
    pub fn set_map(&mut self, map: Map, sky: Sky) {
        self.land = map.detailed();
        self.cratered = false;
        self.pieces = Pieces::new(&self.land);
        self.sky = sky;
        self.air = Air::of(sky, self.land.map.layout().latitude);
        self.pipes.replace_land(&self.device, &self.queue, &self.land);
        self.pipes.set_summer(&self.device, &self.queue, map);
        self.mist.settle(&self.device, &self.queue, &self.land);
        self.pipes.shine(&self.device, &self.queue, &self.land, sky, self.air.sun.truncate());
        self.pipes.update_env_map(&self.device, &self.queue, &self.air, sky.season());
    }

    /// Carve a blast crater into the live terrain heightfield and sub-upload deformed heights,
    /// recomputed Sobel normals, and blast-cleared forest cover to the GPU.
    pub fn crater(&mut self, at: Vec3, radius: f32, depth: f32) {
        if let Some((x0, z0, x1, z1)) = self.land.crater(at.x, at.z, radius, depth) {
            self.cratered = true;
            self.pieces.update_region(&self.land, x0, z0, x1, z1);
            self.pipes.update_land_region(&self.device, &self.queue, &self.land, (x0, z0, x1, z1), at, radius);
        }
    }

    /// Restore untouched map terrain between rounds if any craters were carved.
    pub fn reset_land(&mut self) {
        if !self.cratered {
            return;
        }
        self.land = self.land.map.detailed();
        self.cratered = false;
        self.pieces = Pieces::new(&self.land);
        self.pipes.replace_land(&self.device, &self.queue, &self.land);
    }

    pub fn sky(&self) -> Sky {
        self.sky
    }

    /// Another time of day, or other weather.
    pub fn set_sky(&mut self, sky: Sky) {
        if self.sky == sky {
            return;
        }
        self.sky = sky;
        self.air = Air::of(sky, self.land.map.layout().latitude);
        self.pipes.shine(&self.device, &self.queue, &self.land, sky, self.air.sun.truncate());
        self.pipes.update_env_map(&self.device, &self.queue, &self.air, sky.season());
    }

    pub fn resize(&mut self, screen: Screen) {
        self.screen = screen;
        self.canvas = Canvas::new(&self.device, screen);
        let scale = self.quality.scale(screen.touch);
        self.targets = Targets::new(&self.device, &self.pipes, &self.canvas, &self.mist, scale);
    }

    /// Corners get less light from the sky than open places. Too much for phones and old cards.
    fn corners(&self) -> bool {
        self.quality.0 >= if self.screen.touch { 3 } else { 2 }
    }

    fn scene(&mut self, shot: &Shot<'_>, drift: Drift) -> Scene {
        let view = shot.view;
        let on_screen = |bend: &Bend| {
            let (at, ahead) = view.project(bend.at);
            let radius = bend.radius / (2. * ahead * (view.fov / 2.).tan());
            // What is all around bends nothing.
            let strength = bend.strength * smooth(1.6, 0.7, radius);
            if ahead > 1. { Vec4::new(at.x, at.y, radius, strength) } else { Vec4::ZERO }
        };
        let mut blasts = [Vec4::ZERO; 4];
        for (to, blast) in blasts.iter_mut().zip(shot.blasts.iter().rev()) {
            *to = on_screen(blast);
        }
        let mut lamps = [Vec4::ZERO; 32];
        for (to, lamp) in lamps.as_chunks_mut::<2>().0.iter_mut().zip(shot.lamps.iter()) {
            *to = [(lamp.at - view.eye).extend(lamp.reach), lamp.color.extend(0.)];
        }
        let mut marks: Vec<Vec4> =
            shot.scorches.iter().map(|m| *m - Vec4::new(view.eye.x, view.eye.z, 0., 0.)).collect();
        marks.sort_by(|a, b| a.truncate().truncate().length().total_cmp(&b.truncate().truncate().length()));
        let mut scorch = [Vec4::ZERO; 16];
        scorch.iter_mut().zip(marks).for_each(|(to, mark)| *to = mark);
        let mut air = self.air;
        air.dim.w *= 1. - shot.mood.stop;
        let matrix = view.matrix();
        // The sun looks at the plane from the side.
        let reach = 17.;
        let sunward = self.air.sun.truncate();
        let middle = shot.focus - view.eye;
        let shade = Mat4::orthographic_rh(-reach, reach, -reach, reach, 0., reach * 4.)
            * Mat4::look_to_rh(middle + sunward * reach * 2., -sunward, Vec3::Y);
        let size = self.size();
        let inner = self.targets.size;
        let (sun, ahead) = view.project(view.eye + sunward * 1e5);
        let dazzles = self.air.dazzles();
        let edge = (sun - 0.5).abs().max_element();
        let shows = if ahead > 0. { dazzles * shot.sun_shows * (1. - (edge - 0.5).max(0.) * 4.).max(0.) } else { 0. };
        // Beams also reach into the picture when the sun is a little outside of it.
        let beams = if ahead > 0. {
            dazzles * shot.sun_shows.max(0.25) * (1. - (edge - 0.5).max(0.) * 2.8).max(0.)
        } else {
            0.
        };
        let touch = self.screen.touch;
        let quality = self.quality;
        let steps = quality.pick([18., 26., 36., 64.]);
        let trees = quality.pick([1100., 2100., 3600., 5200.]) * if touch { 0.65 } else { 1. };
        let layout = self.land.map.layout();
        let flag = |on: bool| f32::from(u8::from(on));
        let lamp_shadow_count = self.lamp_shadow_count(shot.lamps.len());
        Scene {
            field: Vec4::new(layout.field.x, layout.field.z, layout.field_turn, layout.size),
            bases: [0, 1].map(|i| Vec4::new(layout.bases[i].x, layout.bases[i].z, layout.turns[i], 0.)),
            flags: Vec4::new(
                flag(self.land.map != Map::Island),
                flag(layout.carriers),
                match self.sky.season() {
                    Season::Winter => 1.,
                    Season::Autumn => 0.5,
                    _ => 0.,
                },
                flag(self.corners()),
            ),
            sight: Vec4::new(
                self.targets.blink(shot.seconds),
                quality.pick([4., 7., 12., 20.]),
                lamp_shadow_count as f32,
                0.,
            ),
            view: matrix,
            back: matrix.inverse(),
            shade,
            eye: view.eye.extend(shot.seconds),
            forward: view.forward.extend(NEAR),
            size: Vec4::new(inner.x, inner.y, size.x, size.y),
            quality: Vec4::new(steps, quality.pick([0.5, 1., 1., 1.]), trees, f32::from(u8::from(touch))),
            mood: Vec4::new(shot.mood.grey, shot.mood.red, shot.mood.rush, shot.mood.jolt),
            lens: Vec4::new(sun.x, sun.y, shows, view.fov / inner.y),
            blasts,
            lamps,
            extra: Vec4::new(shot.mood.wet, shot.lamps.len().min(16) as f32, beams, shot.mood.flash),
            heat: shot.heat.map(|bend| bend.as_ref().map_or(Vec4::ZERO, on_screen)),
            air,
            wide: self.wide_shade(&view),
            scorch,
            drift: drift.drift,
            shift: drift.shift,
            stirs: drift.stirs,
            prev_view: self.prev_view,
            cam_vel: {
                let delta = view.eye - self.prev_eye;
                let clamped = if delta.length() > 120. { Vec3::ZERO } else { delta };
                Vec4::new(shot.decals.len().min(MOST_DECALS) as f32, clamped.x, clamped.y, clamped.z)
            },
        }
    }

    /// How many top-weighted dynamic lamps cast omnidirectional geometric shadows this frame.
    fn lamp_shadow_count(&self, available: usize) -> usize {
        let budget = if self.screen.touch {
            match self.quality.0 {
                0 | 1 => 0,
                2 => 1,
                _ => LAMP_SHADOWS,
            }
        } else {
            match self.quality.0 {
                0 => 0,
                1 => 1,
                _ => LAMP_SHADOWS,
            }
        };
        available.min(budget)
    }

    /// The sun looks at what is on the ground ahead of the eye. Moves in whole points of the shadow
    /// map, or its edges would crawl.
    fn wide_shade(&self, view: &View) -> Mat4 {
        const REACH: f32 = WIDE_REACH;
        const DEEP: f32 = 2600.;
        let sunward = self.air.sun.truncate();
        let ahead = shot_middle(view);
        let ground = ahead.with_y(self.land.surface(ahead));
        let turn = Mat4::look_to_rh(Vec3::ZERO, -sunward, Vec3::Y);
        let middle = turn.transform_point3(ground);
        let point = 2. * REACH / WIDE_SHADOW_SIDE as f32;
        let middle = vec3((middle.x / point).round() * point, (middle.y / point).round() * point, middle.z + DEEP);
        Mat4::orthographic_rh(-REACH, REACH, -REACH, REACH, 0., DEEP * 2.)
            * Mat4::from_translation(-middle)
            * turn
            * Mat4::from_translation(view.eye)
    }

    pub fn draw(&mut self, shot: &mut Shot<'_>) {
        let eye = shot.view.eye;
        shot.lamps.sort_by(|a, b| b.weight(eye).total_cmp(&a.weight(eye)));
        let (moves, drift) = self.mist.step(eye, shot.wind, shot.seconds, self.air.mist.y, shot.stirs);
        let scene = self.scene(shot, drift);
        self.pieces.reach = self.quality.pick([850., 1300., 1950., 2700.]);
        let pieces = self.pieces.choose(&shot.view);
        let close = self.quality.pick([0., 260., 460., 680.]) * if scene.quality.w > 0.5 { 0.65 } else { 1. };
        let (mut woods, starts) = if eye.y - self.land.surface(eye) < scene.quality.z {
            self.pieces.woods(&shot.view, close, scene.quality.z)
        } else {
            (Vec::new(), [0; 2])
        };
        woods.truncate(MOST_WOODS);
        // Trees throw shadows as far as the map of them reaches.
        let shady = self.quality.0 >= if self.screen.touch { 2 } else { 1 } && !woods.is_empty();
        let shades = if shady { self.pieces.shades(&shot.view, shot_middle(&shot.view)) } else { Vec::new() };
        let [near, far] = starts.map(|start| start.min(woods.len()) as u32);

        // Two-tier camera-centered world-snapped 16x16-cell patches of close-up flora:
        // Tier 0 (Hero Ring, spacing 0.55 m -> 8.8 m patches) and Tier 1 (Mid Carpet, spacing 1.15 m -> 18.4 m patches).
        let mut grass_patches: Vec<[f32; 4]> = Vec::new();
        let grass_agl = eye.y - self.land.surface(eye);
        if self.quality.0 > 0 && grass_agl < 220. {
            const CELLS: f32 = 16.;
            let touch_scale = if scene.quality.w > 0.5 { 0.72 } else { 1. };
            let half_map = self.land.map.layout().size * 0.5;
            let eye_xz = vec2(eye.x, eye.z);
            let mut emit_tier = |spacing: f32, outer_r: f32, inner_skip: f32, encoded_w: f32| {
                let span = CELLS * spacing;
                let half_diag = span * 0.71;
                let around = (outer_r / span).ceil() as i32;
                let center_cell = (eye_xz / span).floor();
                for j in -around..=around {
                    for i in -around..=around {
                        if grass_patches.len() >= MOST_GRASS {
                            return;
                        }
                        let block = center_cell + vec2(i as f32, j as f32);
                        let center_xz = (block + 0.5) * span;
                        if center_xz.x.abs() > half_map || center_xz.y.abs() > half_map {
                            continue;
                        }
                        let dist = center_xz.distance(eye_xz);
                        if dist - half_diag > outer_r {
                            continue;
                        }
                        if inner_skip > 0. && dist + half_diag < inner_skip {
                            continue;
                        }
                        let h = self.land.ground(center_xz.x, center_xz.y);
                        let center = vec3(center_xz.x, h.max(0.), center_xz.y);
                        if !shot.view.sees(center, span * 0.95) {
                            continue;
                        }
                        grass_patches.push([block.x * CELLS, block.y * CELLS, spacing, encoded_w]);
                    }
                }
            };
            if self.quality.0 >= 2 {
                let t0_radius = 48. * touch_scale;
                let t0_inner_fade = t0_radius * (32. / 48.);
                emit_tier(0.55, t0_radius, 0., t0_radius);
                let t1_radius = self.quality.pick([0., 96., 128., 155.]) * touch_scale;
                emit_tier(1.15, t1_radius, t0_inner_fade, -t1_radius);
            } else {
                let t1_radius = 96. * touch_scale;
                emit_tier(1.15, t1_radius, 0., t1_radius);
            }
        }

        let mut casters = shot.things.clone();
        casters.retain(|(model, t)| {
            *model != assets::COCKPIT && {
                let at = scene.wide.project_point3(t.at - eye);
                at.x.abs().max(at.y.abs()) < 1. + t.stretch.length() / 900.
            }
        });
        let (casters, shaded) = in_runs(&mut casters, eye);

        // Build per-lamp omnidirectional shadow casters and 6 cubemap face matrices for the top lamps.
        let lamp_shadow_count = self.lamp_shadow_count(shot.lamps.len());
        let mut lamp_caster_buf: Vec<Thing> = Vec::new();
        let mut lamp_runs: Vec<Vec<Run>> = Vec::with_capacity(lamp_shadow_count);
        let mut lamp_face_bytes = [0u8; LAMP_SHADOWS * 6 * LAMP_FACE_STRIDE];
        for (li, lamp) in shot.lamps.iter().take(lamp_shadow_count).enumerate() {
            let lamp_near = lamp.at - eye;
            let far = lamp.reach.max(LAMP_NEAR + 1.);
            for face in 0..6 {
                let mat = lamp_face_matrix(lamp_near, face, LAMP_NEAR, far);
                let slot = li * 6 + face;
                let start = slot * LAMP_FACE_STRIDE;
                lamp_face_bytes[start..start + 64].copy_from_slice(bytemuck::bytes_of(&mat));
            }
            let base = lamp_caster_buf.len() as u32;
            let remaining = MOST_THINGS.saturating_sub(lamp_caster_buf.len());
            if remaining == 0 {
                lamp_runs.push(Vec::new());
                continue;
            }
            let mut per_lamp: Vec<(usize, Thing)> = shot
                .things
                .iter()
                .filter(|(m, t)| {
                    *m != assets::COCKPIT && *m != assets::PORTAL_DISC && {
                        let d2 = t.at.distance_squared(lamp.at);
                        let r = t.stretch.length() * 1.5;
                        let max_d = far + r;
                        // Skip the lamp's own tiny missile/emitter right at its origin.
                        d2 > 2.25 && d2 < max_d * max_d
                    }
                })
                .copied()
                .collect();
            let (mut things_for_lamp, mut runs_for_lamp) = in_runs(&mut per_lamp, eye);
            if things_for_lamp.len() > remaining {
                things_for_lamp.truncate(remaining);
                runs_for_lamp.retain_mut(|(_, from, to)| {
                    *from = (*from).min(remaining as u32);
                    *to = (*to).min(remaining as u32);
                    *from < *to
                });
            }
            for (_, from, to) in &mut runs_for_lamp {
                *from += base;
                *to += base;
            }
            lamp_caster_buf.extend(things_for_lamp);
            lamp_runs.push(runs_for_lamp);
        }
        let mut p_things_src = if let Some(pview) = shot.portal_view {
            shot.things
                .iter()
                .filter(|(m, t)| {
                    *m != assets::COCKPIT && *m != assets::PORTAL_DISC && pview.sees(t.at, t.stretch.length())
                })
                .copied()
                .collect()
        } else {
            Vec::new()
        };
        shot.things.retain(|(m, t)| {
            let reach = if *m >= assets::PART_BASE { t.stretch.length() * 1.5 } else { t.stretch.length() };
            shot.view.sees(t.at, reach)
        });
        let (things, runs) = in_runs(shot.things, eye);
        // Smoke covers what is behind it.
        shot.dots.sort_by(|a, b| b.at.distance_squared(eye).total_cmp(&a.at.distance_squared(eye)));
        let skip = shot.dots.len().saturating_sub(MOST_DOTS);
        let dots = &shot.dots[skip..];
        let beams = &shot.beams[..shot.beams.len().min(MOST_BEAMS)];
        let fogs = &shot.fogs[..shot.fogs.len().min(MOST_FOGS)];
        let ink = &shot.ink[..shot.ink.len().min(MOST_INK) / 3 * 3];

        let decals = &shot.decals[..shot.decals.len().min(MOST_DECALS)];
        let pipes = &self.pipes;
        let fill = |buffer: &wgpu::Buffer, bytes: &[u8]| {
            pipes::write_buffer(&self.device, &self.queue, buffer, 0, bytes);
        };
        fill(&pipes.decals, bytemuck::cast_slice(decals));

        // Optional live planar render-to-texture pass for active destination portal view.
        if let Some(pview) = shot.portal_view {
            let p_mat = pview.matrix();
            let mut p_scene = scene;
            p_scene.view = p_mat;
            p_scene.back = p_mat.inverse();
            p_scene.eye = pview.eye.extend(shot.seconds);
            p_scene.forward = pview.forward.extend(NEAR);
            p_scene.size = Vec4::new(512., 512., 512., 512.);
            let p_pieces = self.pieces.choose(&pview);
            let (p_things, p_runs) = in_runs(&mut p_things_src, pview.eye);
            fill(&pipes.scene, bytemuck::bytes_of(&p_scene));
            fill(&pipes.pieces, bytemuck::cast_slice(&p_pieces));
            fill(&pipes.things, bytemuck::cast_slice(&p_things));
            let mut p_enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let color = (&pipes.portal_color, Some(&pipes.portal_resolved), Some(wgpu::Color::BLACK));
                let mut pass = targets::pass(&mut p_enc, &[color], Some((&pipes.portal_depth, Some(0.))));
                pass.set_bind_group(0, &pipes.scene_group, &[]);
                pass.set_bind_group(1, &pipes.portal_ibl_group, &[]);
                pass.set_pipeline(&pipes.model);
                pass.set_vertex_buffer(0, pipes.corners.slice(..));
                pass.set_vertex_buffer(1, pipes.things.slice(..));
                for (model, from, to) in &p_runs {
                    let (first, count) = if let Some(m) = self.models.get(*model) {
                        (m.first, m.count)
                    } else {
                        let rel = *model - assets::PART_BASE;
                        let part = self.parts[rel / PARTS][rel % PARTS];
                        (part.first, part.count)
                    };
                    if count > 0 {
                        pass.draw(first..first + count, *from..*to);
                    }
                }
                pass.set_bind_group(1, pipes.terrain_group(), &[]);
                pass.set_pipeline(&pipes.land);
                pass.set_vertex_buffer(0, pipes.grid.slice(..));
                pass.set_vertex_buffer(1, pipes.pieces.slice(..));
                pass.set_index_buffer(pipes.grid_order.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..32 * 32 * 6, 0, 0..p_pieces.len() as u32);
                pass.set_pipeline(&pipes.sea);
                pass.set_vertex_buffer(0, pipes.sea_grid.slice(..));
                pass.set_index_buffer(pipes.sea_order.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..pipes.sea_indices, 0, 0..1);
                pass.set_pipeline(&pipes.sky);
                pass.draw(0..3, 0..1);
            }
            self.queue.submit([p_enc.finish()]);
        }

        fill(&pipes.scene, bytemuck::bytes_of(&scene));
        fill(&pipes.woods, bytemuck::cast_slice(&woods));
        fill(&pipes.grass_patches, bytemuck::cast_slice(&grass_patches));
        fill(&pipes.shades, bytemuck::cast_slice(&shades));
        fill(&pipes.pieces, bytemuck::cast_slice(&pieces));
        fill(&pipes.things, bytemuck::cast_slice(&things));
        fill(&pipes.casters, bytemuck::cast_slice(&casters));
        if lamp_shadow_count > 0 {
            fill(&pipes.lamp_faces, &lamp_face_bytes[..lamp_shadow_count * 6 * LAMP_FACE_STRIDE]);
            fill(&pipes.lamp_casters, bytemuck::cast_slice(&lamp_caster_buf));
        }
        fill(&pipes.dots, bytemuck::cast_slice(dots));
        fill(&pipes.beams, bytemuck::cast_slice(beams));
        fill(&pipes.fogs, bytemuck::cast_slice(fogs));
        fill(&pipes.ink, bytemuck::cast_slice(ink));
        let page = self.size().extend(shot.mood.glitch).extend((shot.seconds * 24.).floor() % 512.);
        fill(&pipes.page, bytemuck::bytes_of(&page));

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let models = |pass: &mut wgpu::RenderPass<'_>, things: &wgpu::Buffer, runs: &[Run], skip_cockpit: bool| {
            pass.set_vertex_buffer(0, pipes.corners.slice(..));
            pass.set_vertex_buffer(1, things.slice(..));
            for (model, from, to) in runs {
                if skip_cockpit && *model == assets::COCKPIT {
                    continue;
                }
                let (first, count) = if let Some(m) = self.models.get(*model) {
                    (m.first, m.count)
                } else {
                    let rel = *model - assets::PART_BASE;
                    let part = self.parts[rel / PARTS][rel % PARTS];
                    (part.first, part.count)
                };
                if count > 0 {
                    pass.draw(first..first + count, *from..*to);
                }
            }
        };
        let targets = &mut self.targets;
        if moves && self.air.mist.x > 0. {
            {
                let mut pass =
                    targets::pass(&mut encoder, &[(&self.mist.next_view, None, Some(wgpu::Color::BLACK))], None);
                pass.set_pipeline(&pipes.stir);
                pass.set_bind_group(0, &pipes.scene_group, &[]);
                pass.set_bind_group(1, &targets.depth_group, &[]);
                pass.draw(0..3, 0..1);
            }
            self.mist.keep(&mut encoder);
        }
        {
            let mut pass = targets::pass(&mut encoder, &[], Some((&pipes.shadow_view, Some(1.))));
            pass.set_pipeline(&pipes.shade);
            pass.set_bind_group(0, &pipes.shade_group, &[]);
            models(&mut pass, &pipes.things, &runs, true);
        }
        {
            let mut pass = targets::pass(&mut encoder, &[], Some((&pipes.wide_shadow_view, Some(1.))));
            pass.set_pipeline(&pipes.shade_wide);
            pass.set_bind_group(0, &pipes.shade_group, &[]);
            models(&mut pass, &pipes.casters, &shaded, true);
            if !shades.is_empty() {
                pass.set_pipeline(&pipes.trees_wide);
                pass.set_bind_group(0, &pipes.cast_group, &[]);
                pass.set_vertex_buffer(0, pipes.shades.slice(..));
                let corners = if self.land.map == Map::Island { 12 } else { 24 };
                pass.draw(0..corners * 16 * 16, 0..shades.len() as u32);
            }
        }
        if lamp_shadow_count > 0 {
            let mut pass = targets::pass(&mut encoder, &[], Some((&pipes.lamp_shadow_view, Some(1.))));
            pass.set_pipeline(&pipes.shade_lamp);
            let face_px = LAMP_SHADOW_FACE;
            let face_f = face_px as f32;
            for (li, runs_for_lamp) in lamp_runs.iter().enumerate() {
                if runs_for_lamp.is_empty() {
                    continue;
                }
                for face in 0..6u32 {
                    let slot = li as u32 * 6 + face;
                    let tx = (slot % LAMP_SHADOW_COLS) * face_px;
                    let ty = (slot / LAMP_SHADOW_COLS) * face_px;
                    pass.set_viewport(tx as f32, ty as f32, face_f, face_f, 0., 1.);
                    pass.set_scissor_rect(tx, ty, face_px, face_px);
                    pass.set_bind_group(0, &pipes.lamp_shade_group, &[slot * LAMP_FACE_STRIDE as u32]);
                    models(&mut pass, &pipes.lamp_casters, runs_for_lamp, true);
                }
            }
        }
        {
            let color = (&targets.color, None, Some(wgpu::Color::BLACK));
            let mut pass = targets::pass(&mut encoder, &[color], Some((&targets.depth, Some(0.))));
            pass.set_bind_group(0, &pipes.scene_group, &[]);
            pass.set_bind_group(1, &pipes.ibl_group, &[]);
            pass.set_pipeline(&pipes.model);
            models(&mut pass, &pipes.things, &runs, false);
            pass.set_bind_group(1, pipes.terrain_group(), &[]);
            pass.set_pipeline(&pipes.land);
            pass.set_vertex_buffer(0, pipes.grid.slice(..));
            pass.set_vertex_buffer(1, pipes.pieces.slice(..));
            pass.set_index_buffer(pipes.grid_order.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..32 * 32 * 6, 0, 0..pieces.len() as u32);
            if !woods.is_empty() {
                const TREES: u32 = 16 * 16;
                pass.set_pipeline(&pipes.trees);
                pass.set_vertex_buffer(0, pipes.woods.slice(..));
                // Corners of one tree, as in `trees.wgsl`.
                const NEAREST: u32 = 40 * 12 + 36;
                pass.draw(0..NEAREST * TREES, 0..near);
                pass.draw(0..(3 * 5 * 3 + 9) * TREES, near..far);
                pass.draw(0..5 * 3 * TREES, far..woods.len() as u32);
            }
            if !grass_patches.is_empty() {
                const GRASS_VERTS: u32 = 18 * 16 * 16;
                pass.set_pipeline(&pipes.grass);
                pass.set_vertex_buffer(0, pipes.grass_patches.slice(..));
                pass.draw(0..GRASS_VERTS, 0..grass_patches.len() as u32);
            }
            pass.set_pipeline(&pipes.sea);
            pass.set_vertex_buffer(0, pipes.sea_grid.slice(..));
            pass.set_index_buffer(pipes.sea_order.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..pipes.sea_indices, 0, 0..1);
            pass.set_pipeline(&pipes.sky);
            pass.draw(0..3, 0..1);
        }
        {
            let color = (&targets.small, None, Some(wgpu::Color { r: 0., g: 0., b: 0., a: 1. }));
            let open = (&targets.open, None, Some(wgpu::Color::WHITE));
            let mut pass = targets::pass(&mut encoder, &[color, open], None);
            pass.set_pipeline(&pipes.clouds);
            pass.set_bind_group(0, &pipes.scene_group, &[]);
            pass.set_bind_group(1, &targets.depth_group, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let color = (&targets.melted, None, Some(wgpu::Color::BLACK));
            let mut pass = targets::pass(&mut encoder, &[color], None);
            pass.set_pipeline(&pipes.melt);
            pass.set_bind_group(0, &pipes.scene_group, &[]);
            pass.set_bind_group(1, &targets.march_group, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let color = (&targets.color, Some(&targets.scene), None);
            let mut pass = targets::pass(&mut encoder, &[color], Some((&targets.depth, None)));
            pass.set_bind_group(0, &pipes.scene_group, &[]);
            pass.set_pipeline(&pipes.lay);
            pass.set_bind_group(1, &targets.cloud_group, &[]);
            pass.draw(0..3, 0..1);
            pass.set_bind_group(1, &targets.depth_group, &[]);
            if !beams.is_empty() {
                pass.set_pipeline(&pipes.beam);
                pass.set_vertex_buffer(0, pipes.beams.slice(..));
                pass.draw(0..4, 0..beams.len() as u32);
            }
            if !dots.is_empty() {
                pass.set_pipeline(&pipes.dot);
                pass.set_vertex_buffer(0, pipes.dots.slice(..));
                pass.draw(0..4, 0..dots.len() as u32);
            }
            if !fogs.is_empty() {
                pass.set_pipeline(&pipes.fog);
                pass.set_vertex_buffer(0, pipes.fogs.slice(..));
                pass.draw(0..14, 0..fogs.len() as u32);
            }
        }
        targets.bloom(&mut encoder, pipes);
        {
            let color = (self.canvas.view(), None, Some(wgpu::Color::BLACK));
            let mut pass = targets::pass(&mut encoder, &[color], None);
            pass.set_pipeline(&pipes.develop);
            pass.set_bind_group(0, &pipes.film_group, &[]);
            pass.set_bind_group(1, &targets.develop_group, &[]);
            pass.draw(0..3, 0..1);
            if !ink.is_empty() {
                pass.set_pipeline(&pipes.write);
                pass.set_bind_group(0, &pipes.page_group, &[]);
                pass.set_vertex_buffer(0, pipes.ink.slice(..));
                pass.draw(0..ink.len() as u32, 0..1);
            }
        }
        self.queue.submit([encoder.finish()]);
        self.canvas.present();
        pipes::reset_queued();
        self.prev_view = scene.view;
        self.prev_eye = eye;
    }
}

/// Metres from the middle of the wide shadow map to its edges.
const WIDE_REACH: f32 = 900.;

/// The middle of the wide shadow map.
fn shot_middle(view: &View) -> Vec3 {
    view.eye + view.forward.with_y(0.).normalize_or(Vec3::X) * WIDE_REACH * 0.6
}

/// Model, and from which copy to which.
type Run = (usize, u32, u32);

/// Copies of the same model behind each other, relative to the eye.
fn in_runs(things: &mut Vec<(usize, Thing)>, eye: Vec3) -> (Vec<Thing>, Vec<Run>) {
    things.sort_by_key(|(model, _)| *model);
    things.truncate(MOST_THINGS);
    let mut runs: Vec<Run> = Vec::new();
    for (i, (model, _)) in (0_u32..).zip(things.iter()) {
        match runs.last_mut() {
            Some(run) if run.0 == *model => run.2 = i + 1,
            _ => runs.push((*model, i, i + 1)),
        }
    }
    (things.iter().map(|(_, thing)| Thing { at: thing.at - eye, ..*thing }).collect(), runs)
}

/// A turn that brings `-z` to `towards`.
pub fn towards(direction: Vec3) -> Quat {
    dogfight_rules::flight::look(direction, if direction.y.abs() > 0.99 { Vec3::X } else { Vec3::Y })
}

/// View-projection matrix for one cubemap face (0..6: +X, -X, +Y, -Y, +Z, -Z) of a point-light
/// shadow map, matching `lamp_shadow()` in `common.wgsl`.
fn lamp_face_matrix(origin: Vec3, face: usize, near: f32, far: f32) -> Mat4 {
    const FACES: [(Vec3, Vec3); 6] = [
        (Vec3::X, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y),
        (Vec3::Y, Vec3::Z),
        (Vec3::NEG_Y, Vec3::NEG_Z),
        (Vec3::Z, Vec3::Y),
        (Vec3::NEG_Z, Vec3::Y),
    ];
    let (dir, up) = FACES[face];
    Mat4::perspective_rh(std::f32::consts::FRAC_PI_2, 1.0, near, far) * Mat4::look_to_rh(origin, dir, up)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamp_cubemap_faces_match_shader_projection() {
        let origin = vec3(12.5, -4.0, 23.0);
        let near = LAMP_NEAR;
        let far = 540.0;
        let samples = [
            (0, vec3(40.0, 7.0, -11.0)),
            (1, vec3(-55.0, -9.0, 14.0)),
            (2, vec3(6.0, 32.0, -8.0)),
            (3, vec3(-12.0, -48.0, 9.0)),
            (4, vec3(15.0, -6.0, 62.0)),
            (5, vec3(-8.0, 11.0, -37.0)),
        ];
        for (face, delta) in samples {
            let p = origin + delta;
            let clip = lamp_face_matrix(origin, face, near, far) * p.extend(1.0);
            let ndc = clip.truncate() / clip.w;
            let (depth, x_ndc, y_ndc) = match face {
                0 => (delta.x, delta.z / delta.x, delta.y / delta.x),
                1 => (-delta.x, -delta.z / -delta.x, delta.y / -delta.x),
                2 => (delta.y, delta.x / delta.y, delta.z / delta.y),
                3 => (-delta.y, delta.x / -delta.y, -delta.z / -delta.y),
                4 => (delta.z, -delta.x / delta.z, delta.y / delta.z),
                _ => (-delta.z, delta.x / -delta.z, delta.y / -delta.z),
            };
            let z_ndc = (far / (far - near)) * (1.0 - near / depth);
            assert!((ndc.x - x_ndc).abs() < 1e-4, "face {face} x: {} vs {x_ndc}", ndc.x);
            assert!((ndc.y - y_ndc).abs() < 1e-4, "face {face} y: {} vs {y_ndc}", ndc.y);
            assert!((ndc.z - z_ndc).abs() < 1e-4, "face {face} z: {} vs {z_ndc}", ndc.z);
        }
    }
}
