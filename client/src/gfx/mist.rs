//! Where mist lies, and the air that planes stir up in it. `stir.wgsl` moves that air, `mist.wgsl`
//! looks things up in both.

use dogfight_rules::land::{Land, Map};
use dogfight_rules::smooth;
use glam::{IVec2, Vec2, Vec3, Vec3Swizzles, Vec4, vec2};
use mumina_arcade_sdk::wgpu;

use super::pipes::HDR;

/// Squares along each side of the map of mist.
pub const POOLS: usize = 256;
/// Squares of moving air along each side. The same number is in `mist.wgsl`.
pub const CELLS: u32 = 512;
/// Their width in metres.
const CELL: f32 = 5.;
/// Seconds between two steps of the air. Shorter ones would only blur it.
const STEP: f32 = 1. / 30.;
/// No mist lies higher up than this.
const HIGHEST: f32 = 330.;
/// How many planes and explosions stir the air at once.
pub const MOST_STIRS: usize = 8;

/// The cold air of the night flows downhill and gathers in the valleys. Four bytes for each square:
/// two for the height of its top, one for how much there is, and one to spare.
pub struct Pools {
    pub bytes: Vec<u8>,
    /// The top of the highest one.
    pub highest: f32,
}

impl Pools {
    pub fn new(land: &Land) -> Self {
        // Most of the way in long strides, the rest in short ones.
        let rough = settle(&Ground::new(land, POOLS / 2), None, 130);
        let ground = Ground::new(land, POOLS);
        let deep = settle(&ground, Some(&rough), 40);
        let top: Vec<f32> = ground.high.iter().zip(&deep).map(|(high, deep)| high + deep).collect();
        let mut highest = 0_f32;
        let bytes = top.iter().zip(&deep).zip(&ground.high).flat_map(|((top, deep), high)| {
            let much = smooth(3., 24., *deep) * smooth(HIGHEST, HIGHEST - 110., *high);
            if much > 0.01 {
                highest = highest.max(*top);
            }
            let fine = ((top + 200.) * 20.) as u16;
            let [low, high] = fine.to_le_bytes();
            [high, low, (much * 255.) as u8, 255]
        });
        let bytes = bytes.collect();
        Self { bytes, highest }
    }
}

struct Ground {
    side: usize,
    high: Vec<f32>,
    /// How deep the air gets when nothing flows: the sea warms it, rivers feed it.
    calm: Vec<f32>,
    /// How quickly it does.
    pull: Vec<f32>,
}

impl Ground {
    fn new(land: &Land, side: usize) -> Self {
        let step = land.points / side;
        let part = step / 4;
        let mean = |k: usize| {
            let (x, z) = (k % side * step, k / side * step);
            let points = (0..16).map(|i| (z + (i / 4) * part) * land.points + x + (i % 4) * part);
            points.map(|i| land.heights[i]).sum::<f32>() / 16.
        };
        let raw: Vec<f32> = (0..side * side).map(mean).collect();
        let sea = land.map == Map::Island;
        let wet = |high: &f32| *high < 0.;
        Self {
            side,
            calm: raw
                .iter()
                .map(|high| {
                    if !wet(high) {
                        0.
                    } else if sea {
                        13.
                    } else {
                        34.
                    }
                })
                .collect(),
            pull: raw.iter().map(|high| if !wet(high) { 0.0004 } else { 0.03 }).collect(),
            high: raw.into_iter().map(|high| high.max(0.)).collect(),
        }
    }
}

/// Let a layer of cold air flow for a while. Returns how deep it is everywhere.
fn settle(ground: &Ground, before: Option<&[f32]>, rounds: usize) -> Vec<f32> {
    const START: f32 = 24.;
    const DEEPEST: f32 = 78.;
    let side = ground.side;
    let mut deep: Vec<f32> = match before {
        Some(rough) => (0..side * side).map(|k| rough[k / side / 2 * (side / 2) + k % side / 2]).collect(),
        None => vec![START; side * side],
    };
    let mut next = deep.clone();
    for _ in 0..rounds {
        for z in 1..side - 1 {
            for x in 1..side - 1 {
                let k = z * side + x;
                let (here, top) = (deep[k], ground.high[k] + deep[k]);
                // As much as is there can leave, and as much as is next door can come.
                let flow = |n: usize| {
                    let down = (ground.high[n] + deep[n] - top) * 0.2;
                    down.clamp(-here * 0.2, deep[n] * 0.2)
                };
                let sum = flow(k - 1) + flow(k + 1) + flow(k - side) + flow(k + side);
                let now = here + sum;
                next[k] = (now + (ground.calm[k] - now) * ground.pull[k]).clamp(0., DEEPEST);
            }
        }
        std::mem::swap(&mut deep, &mut next);
    }
    deep
}

/// Something that pushes the air around: a plane, or an explosion.
#[derive(Clone, Copy, Debug)]
pub struct Stir {
    pub at: Vec3,
    /// How far to the sides.
    pub reach: f32,
    pub velocity: Vec3,
    /// How strongly, more than 0 for a plane and less for an explosion.
    pub force: f32,
}

/// A square of moving air around the eye. It drifts with the wind, so what nobody stirs stays sharp.
pub struct Stirred {
    /// Speed along x and z, pressure, and how much mist there is.
    pub flow: wgpu::Texture,
    next: wgpu::Texture,
    pub next_view: wgpu::TextureView,
    pub pools: wgpu::Texture,
    corner: IVec2,
    /// When the air moved last.
    moved: f32,
    highest: f32,
}

/// For the shaders, see `Scene`.
#[derive(Clone, Copy, Debug)]
pub struct Drift {
    pub drift: Vec4,
    pub shift: Vec4,
    pub stirs: [Vec4; MOST_STIRS * 2],
}

impl Stirred {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, land: &Land) -> Self {
        let texture = |side, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        let next = texture(CELLS, HDR, drawn);
        let mut all = Self {
            flow: texture(CELLS, HDR, drawn),
            next_view: next.create_view(&wgpu::TextureViewDescriptor::default()),
            next,
            pools: texture(POOLS as u32, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::empty()),
            corner: IVec2::MAX / 2,
            moved: f32::MIN,
            highest: 0.,
        };
        all.settle(queue, land);
        all
    }

    /// Another land has its mist elsewhere.
    pub fn settle(&mut self, queue: &wgpu::Queue, land: &Land) {
        let pools = Pools::new(land);
        self.highest = pools.highest;
        self.corner = IVec2::MAX / 2;
        self.moved = f32::MIN;
        let side = POOLS as u32;
        queue.write_texture(
            self.pools.as_image_copy(),
            &pools.bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 4), rows_per_image: Some(side) },
            self.pools.size(),
        );
    }

    /// Whether the air moves in this picture, and what the shaders need to know about it.
    pub fn step(&mut self, eye: Vec3, wind: Vec3, seconds: f32, lift: f32, stirs: &[Stir]) -> (bool, Drift) {
        let blown = wind.xz() * seconds;
        let since = seconds - self.moved;
        let moves = !(0. ..STEP).contains(&since);
        let mut shift = Vec4::ZERO;
        if moves {
            let corner = ((eye.xz() - blown) / CELL).floor().as_ivec2() - CELLS as i32 / 2;
            // Air that came from elsewhere is calm.
            let most = CELLS as i32 * 2;
            let by = corner.saturating_sub(self.corner).clamp(IVec2::splat(-most), IVec2::splat(most)).as_vec2();
            let by = if since > 1. || since < 0. { Vec2::splat(most as f32) } else { by };
            shift = by.extend(since.clamp(STEP, STEP * 2.)).extend(0.);
            self.corner = corner;
            self.moved = seconds;
        }
        let corner = self.corner.as_vec2() * CELL + blown;
        let mut near: Vec<&Stir> = stirs.iter().collect();
        near.sort_by(|a, b| a.at.distance_squared(eye).total_cmp(&b.at.distance_squared(eye)));
        let mut all = [Vec4::ZERO; MOST_STIRS * 2];
        for (to, stir) in all.as_chunks_mut::<2>().0.iter_mut().zip(near) {
            let along = vec2(stir.velocity.x, stir.velocity.z);
            *to = [stir.at.extend(stir.reach), Vec4::new(along.x, along.y, stir.force, 0.)];
        }
        let drift = corner.extend(CELL).extend(self.highest + lift.max(0.) + 14.);
        (moves, Drift { drift, shift, stirs: all })
    }

    /// What was just drawn is what is there now.
    pub fn keep(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.copy_texture_to_texture(self.next.as_image_copy(), self.flow.as_image_copy(), self.flow.size());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mist_lies_in_the_valleys_and_not_on_the_summits() {
        for map in Map::ALL {
            let land = map.detailed();
            let pools = Pools::new(&land);
            assert_eq!(pools.bytes.len(), POOLS * POOLS * 4);
            assert!((20. ..HIGHEST + 90.).contains(&pools.highest), "{map:?}: {}", pools.highest);
            let size = map.layout().size;
            let much = |x: f32, z: f32| {
                let cell = |v: f32| (((v / size + 0.5) * POOLS as f32) as usize).min(POOLS - 1);
                pools.bytes[(cell(z) * POOLS + cell(x)) * 4 + 2]
            };
            if map == Map::Aavasaksa {
                assert!(much(2752., -4920.) > 200, "on the river");
                assert!(much(4510., -7000.) < 60, "on the fell");
            }
            let some = pools.bytes.chunks(4).filter(|c| c[2] > 128).count() as f32 / (POOLS * POOLS) as f32;
            assert!((0.05..0.97).contains(&some), "{map:?}: {some}");
        }
    }
}
