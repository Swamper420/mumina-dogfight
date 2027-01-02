//! What the passes draw into. Made anew when the screen changes.

use glam::{Vec2, vec2};
use mumina_arcade_sdk::gpu::Canvas;
use mumina_arcade_sdk::wgpu;

use super::mist::Stirred;
use super::pipes::{DUST, HDR, OPEN, Pipes, SAMPLES, texture_group};

const HALVES: usize = 6;
/// The half that streaks are made from (1/4 res for crisp BF3-style anamorphic streaks).
const WIDE: usize = 1;

pub struct Targets {
    pub size: Vec2,
    pub color: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    pub scene: wgpu::TextureView,
    pub small: wgpu::TextureView,
    /// How much of the sky each pixel sees.
    pub open: wgpu::TextureView,
    pub melted: wgpu::TextureView,
    streaks: wgpu::TextureView,
    /// One pixel: how far the pupils are open.
    pupil: wgpu::TextureView,
    /// When the last picture was.
    looked: Option<f32>,
    dust: wgpu::TextureView,
    /// The dust on the lens is there already.
    dusty: bool,
    halves: Vec<wgpu::TextureView>,
    /// Depths, moving air and pools of mist.
    pub depth_group: wgpu::BindGroup,
    pub march_group: wgpu::BindGroup,
    pub cloud_group: wgpu::BindGroup,
    pub develop_group: wgpu::BindGroup,
    /// The whole scene, then each half.
    sources: Vec<wgpu::BindGroup>,
}

fn target(device: &wgpu::Device, size: Vec2, format: wgpu::TextureFormat, sample_count: u32) -> wgpu::TextureView {
    let size = size.max(Vec2::ONE);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size.x as u32, height: size.y as u32, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

type Color<'a> = (&'a wgpu::TextureView, Option<&'a wgpu::TextureView>, Option<wgpu::Color>);

/// Start a pass. Colours come with where to resolve to and what to clear to, depth with what to
/// clear to. Without that, colours stay and depth is only read.
pub fn pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    colors: &[Color<'_>],
    depth: Option<(&wgpu::TextureView, Option<f32>)>,
) -> wgpu::RenderPass<'a> {
    let load = |clear: Option<wgpu::Color>| clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear);
    let colors: Vec<_> = colors
        .iter()
        .map(|(view, resolve, clear)| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: *resolve,
                ops: wgpu::Operations {
                    load: load(*clear),
                    store: if resolve.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                },
            })
        })
        .collect();
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &colors,
        depth_stencil_attachment: depth.map(|(view, clear)| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: clear
                .map(|far| wgpu::Operations { load: wgpu::LoadOp::Clear(far), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

impl Targets {
    pub fn new(device: &wgpu::Device, pipes: &Pipes, canvas: &Canvas, air: &Stirred, scale: f32) -> Self {
        let (width, height) = canvas.size();
        let size = (vec2(width as f32, height as f32) * scale).round();
        let color = target(device, size, HDR, SAMPLES);
        let depth = target(device, size, wgpu::TextureFormat::Depth32Float, SAMPLES);
        let scene = target(device, size, HDR, 1);
        let small = target(device, (size / 2.).ceil(), HDR, 1);
        let open = target(device, (size / 2.).ceil(), OPEN, 1);
        let pupil = target(device, Vec2::ONE, HDR, 1);
        let melted = target(device, (size / 2.).ceil(), HDR, 1);
        let dust = target(device, (size / 2.).ceil(), DUST, 1);
        let half = |k| target(device, (size / (2 << k) as f32).ceil(), HDR, 1);
        let halves: Vec<_> = (0..HALVES).map(half).collect();
        let streaks = half(WIDE);
        let source = |view| texture_group(device, &pipes.post_layout, &[view; 5]);
        let sources = [&scene].into_iter().chain(&halves).map(source).collect();
        let [flow, pools] = [&air.flow, &air.pools].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        Self {
            depth_group: texture_group(device, &pipes.cloud_layout, &[&depth, &flow, &pools]),
            cloud_group: texture_group(device, &pipes.cloud_layout, &[&depth, &melted, &melted]),
            march_group: texture_group(device, &pipes.cloud_layout, &[&depth, &small, &open]),
            develop_group: texture_group(device, &pipes.post_layout, &[&scene, &halves[0], &streaks, &dust, &pupil]),
            size,
            color,
            depth,
            scene,
            small,
            open,
            melted,
            streaks,
            pupil,
            looked: None,
            dust,
            dusty: false,
            halves,
            sources,
        }
    }

    /// How much of the way the eye goes towards the new light in this picture. All of it at first.
    pub fn blink(&mut self, seconds: f32) -> f32 {
        let before = self.looked.replace(seconds);
        before.map_or(1., |before| 1. - (-(seconds - before).clamp(0., 0.25) * 1.6).exp())
    }

    /// What is bright shines onto its surroundings.
    pub fn bloom(&mut self, encoder: &mut wgpu::CommandEncoder, pipes: &Pipes) {
        let mut draw = |pipeline, from: usize, to: &wgpu::TextureView, clear| {
            let mut pass = pass(encoder, &[(to, None, clear)], None);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &pipes.film_group, &[]);
            pass.set_bind_group(1, &self.sources[from], &[]);
            pass.draw(0..3, 0..1);
        };
        let mut step = |pipeline, from, to: usize, clear| draw(pipeline, from, &self.halves[to], clear);
        let black = Some(wgpu::Color::BLACK);
        step(&pipes.bright, 0, 0, black);
        for k in 1..HALVES {
            step(&pipes.down, k, k, black);
        }
        for k in (1..HALVES).rev() {
            step(&pipes.up, k + 1, k - 1, None);
        }
        draw(&pipes.streak, WIDE + 1, &self.streaks, black);
        draw(&pipes.adapt, 0, &self.pupil, None);
        if !self.dusty {
            draw(&pipes.dirt, 0, &self.dust, black);
            self.dusty = true;
        }
    }
}
