//! Pipelines, buffers and textures that stay for the whole game.

use std::sync::atomic::{AtomicUsize, Ordering};

use dogfight_rules::land::{Land, Map};
use dogfight_rules::message::Sky;
use glam::Vec3;
use mumina_arcade_sdk::gpu::Canvas;
use mumina_arcade_sdk::wgpu;

use super::air;
use super::assets::{self, Corner, Model, PARTS, Part, Picture};
use super::{
    Beam, Decal, Dot, Fog, MOST_BEAMS, MOST_DECALS, MOST_DOTS, MOST_FOGS, MOST_INK, MOST_THINGS, Scene, Thing, text, ui,
};

pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// How open to the sky a pixel is.
pub const OPEN: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
pub const DUST: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const SAMPLES: u32 = 4;
/// The same number is in `model.wgsl`.
const SHADOW_SIDE: u32 = 1536;
/// The same number is in `common.wgsl`.
pub const WIDE_SHADOW_SIDE: u32 = 2048;
/// Up to 2 dynamic lamps (missiles, explosions, flares, afterburners) cast omnidirectional shadows.
/// 6 cubemap faces per lamp packed into a 4x3 atlas (`1024x768`), matching `common.wgsl`.
pub const LAMP_SHADOWS: usize = 2;
pub const LAMP_SHADOW_FACE: u32 = 256;
pub const LAMP_SHADOW_COLS: u32 = 4;
pub const LAMP_SHADOW_ROWS: u32 = 3;
/// Uniform buffer stride per face matrix (WebGPU `min_uniform_buffer_offset_alignment`).
pub const LAMP_FACE_STRIDE: usize = 256;
const MOST_PIECES: usize = 3072;
pub const MOST_WOODS: usize = 4096;
pub const MOST_GRASS: usize = 768;

/// Mumina caps each `gpu` host call at 4 MiB; flush well below that so framing and commands fit.
const GPU_BATCH_LIMIT: usize = 2 * 1024 * 1024;
static QUEUED_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Send queued GPU commands to Mumina now.
pub(crate) fn flush(device: &wgpu::Device) {
    QUEUED_BYTES.store(0, Ordering::Relaxed);
    let _ = device.poll(wgpu::PollType::Poll);
}

/// Reset the tracked queue size after `Canvas::present()` flushes automatically.
pub(crate) fn reset_queued() {
    QUEUED_BYTES.store(0, Ordering::Relaxed);
}

fn reserve(device: &wgpu::Device, bytes: usize) {
    let prev = QUEUED_BYTES.load(Ordering::Relaxed);
    if prev > 0 && prev.saturating_add(bytes) > GPU_BATCH_LIMIT {
        flush(device);
    }
    QUEUED_BYTES.fetch_add(bytes, Ordering::Relaxed);
}

/// Upload bytes to a buffer, splitting into chunks and flushing so no single `gpu` call exceeds 4 MiB.
pub(crate) fn write_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    offset: u64,
    bytes: &[u8],
) {
    if bytes.is_empty() {
        return;
    }
    const CHUNK: usize = GPU_BATCH_LIMIT & !3;
    let mut pos = 0;
    while pos < bytes.len() {
        let end = (pos + CHUNK).min(bytes.len());
        let chunk = &bytes[pos..end];
        reserve(device, chunk.len());
        queue.write_buffer(buffer, offset + pos as u64, chunk);
        pos = end;
    }
}

/// Upload bytes to a texture, splitting by rows (2D) or slices (3D) and flushing between chunks.
pub(crate) fn write_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    to: wgpu::TexelCopyTextureInfo<'_>,
    bytes: &[u8],
    pixel: u32,
    size: wgpu::Extent3d,
) {
    if bytes.is_empty() || size.width == 0 || size.height == 0 || size.depth_or_array_layers == 0 {
        return;
    }
    let row_bytes = size.width as usize * pixel as usize;
    if size.depth_or_array_layers == 1 {
        let max_rows = (GPU_BATCH_LIMIT / row_bytes.max(1)).max(1) as u32;
        let mut y = 0;
        while y < size.height {
            let rows = (size.height - y).min(max_rows);
            let start = y as usize * row_bytes;
            let end = start + rows as usize * row_bytes;
            let chunk = &bytes[start..end];
            reserve(device, chunk.len());
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    origin: wgpu::Origin3d { x: to.origin.x, y: to.origin.y + y, z: to.origin.z },
                    ..to
                },
                chunk,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes as u32),
                    rows_per_image: Some(rows),
                },
                wgpu::Extent3d { width: size.width, height: rows, depth_or_array_layers: 1 },
            );
            y += rows;
        }
    } else {
        let slice_bytes = row_bytes * size.height as usize;
        let max_slices = (GPU_BATCH_LIMIT / slice_bytes.max(1)).max(1) as u32;
        let mut z = 0;
        while z < size.depth_or_array_layers {
            let slices = (size.depth_or_array_layers - z).min(max_slices);
            let start = z as usize * slice_bytes;
            let end = start + slices as usize * slice_bytes;
            let chunk = &bytes[start..end];
            reserve(device, chunk.len());
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    origin: wgpu::Origin3d { x: to.origin.x, y: to.origin.y, z: to.origin.z + z },
                    ..to
                },
                chunk,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes as u32),
                    rows_per_image: Some(size.height),
                },
                wgpu::Extent3d { width: size.width, height: size.height, depth_or_array_layers: slices },
            );
            z += slices;
        }
    }
}

pub struct Pipes {
    pub scene: wgpu::Buffer,
    pub page: wgpu::Buffer,
    pub corners: wgpu::Buffer,
    pub grid: wgpu::Buffer,
    pub grid_order: wgpu::Buffer,
    pub sea_grid: wgpu::Buffer,
    pub sea_order: wgpu::Buffer,
    pub sea_indices: u32,
    pub pieces: wgpu::Buffer,
    pub woods: wgpu::Buffer,
    pub grass_patches: wgpu::Buffer,
    pub shades: wgpu::Buffer,
    pub things: wgpu::Buffer,
    /// Things that throw a wide shadow.
    pub casters: wgpu::Buffer,
    /// Things that throw dynamic lamp shadows.
    pub lamp_casters: wgpu::Buffer,
    /// Per-face view-projection matrices for active shadow-casting lamps (dynamic offset).
    pub lamp_faces: wgpu::Buffer,
    pub dots: wgpu::Buffer,
    pub beams: wgpu::Buffer,
    pub fogs: wgpu::Buffer,
    pub decals: wgpu::Buffer,
    pub ink: wgpu::Buffer,
    pub shadow_view: wgpu::TextureView,
    pub wide_shadow_view: wgpu::TextureView,
    pub lamp_shadow_view: wgpu::TextureView,
    pub portal_color: wgpu::TextureView,
    pub portal_depth: wgpu::TextureView,
    pub portal_resolved: wgpu::TextureView,
    env_map: wgpu::Texture,
    heights: wgpu::Texture,
    relief: wgpu::Texture,
    relief_data: Picture,
    roads: wgpu::Texture,
    daylight: wgpu::Texture,
    pub scene_group: wgpu::BindGroup,
    pub film_group: wgpu::BindGroup,
    ibl_layout: wgpu::BindGroupLayout,
    pub ibl_group: wgpu::BindGroup,
    summer_group: Option<wgpu::BindGroup>,
    /// Same as `ibl_group`, with a dummy texture in the portal slot while `portal_resolved` is drawn.
    pub portal_ibl_group: wgpu::BindGroup,
    pub shade_group: wgpu::BindGroup,
    pub lamp_shade_group: wgpu::BindGroup,
    /// Like the one of the scene, for drawing into the wide shadow map.
    pub cast_group: wgpu::BindGroup,
    pub page_group: wgpu::BindGroup,
    /// Depths and two pictures: of clouds, or of mist.
    pub cloud_layout: wgpu::BindGroupLayout,
    pub post_layout: wgpu::BindGroupLayout,
    pub shade: wgpu::RenderPipeline,
    pub shade_wide: wgpu::RenderPipeline,
    pub shade_lamp: wgpu::RenderPipeline,
    pub model: wgpu::RenderPipeline,
    pub land: wgpu::RenderPipeline,
    pub trees: wgpu::RenderPipeline,
    pub trees_wide: wgpu::RenderPipeline,
    pub grass: wgpu::RenderPipeline,
    pub sea: wgpu::RenderPipeline,
    pub sky: wgpu::RenderPipeline,
    /// Moves the air that carries the mist.
    pub stir: wgpu::RenderPipeline,
    pub clouds: wgpu::RenderPipeline,
    pub melt: wgpu::RenderPipeline,
    pub lay: wgpu::RenderPipeline,
    pub dot: wgpu::RenderPipeline,
    pub beam: wgpu::RenderPipeline,
    pub fog: wgpu::RenderPipeline,
    pub bright: wgpu::RenderPipeline,
    pub down: wgpu::RenderPipeline,
    pub up: wgpu::RenderPipeline,
    pub streak: wgpu::RenderPipeline,
    pub adapt: wgpu::RenderPipeline,
    pub dirt: wgpu::RenderPipeline,
    pub develop: wgpu::RenderPipeline,
    pub write: wgpu::RenderPipeline,
}

fn buffer(device: &wgpu::Device, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: size as u64,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

struct Flat<'a> {
    size: [u32; 3],
    dimension: wgpu::TextureDimension,
    format: wgpu::TextureFormat,
    /// Bytes of a pixel.
    pixel: u32,
    /// For each layer all levels. Slices of a volume count as one layer.
    layers: Vec<Vec<&'a [u8]>>,
}

fn view_of(texture: &wgpu::Texture, dimension: wgpu::TextureViewDimension) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(dimension), ..Default::default() })
}

fn texture(device: &wgpu::Device, queue: &wgpu::Queue, flat: &Flat<'_>) -> wgpu::Texture {
    let volume = flat.dimension == wgpu::TextureDimension::D3;
    let [width, height, deep] = flat.size;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: deep },
        mip_level_count: flat.layers[0].len() as u32,
        sample_count: 1,
        dimension: flat.dimension,
        format: flat.format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (z, levels) in (0..).zip(&flat.layers) {
        for (level, bytes) in (0..).zip(levels) {
            let (width, height) = ((width >> level).max(1), (height >> level).max(1));
            write_texture(
                device,
                queue,
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d { x: 0, y: 0, z },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                flat.pixel,
                wgpu::Extent3d { width, height, depth_or_array_layers: if volume { deep } else { 1 } },
            );
        }
    }
    texture
}

fn pictures(device: &wgpu::Device, queue: &wgpu::Queue, all: &[Picture], format: wgpu::TextureFormat) -> wgpu::Texture {
    let side = all[0].side;
    let flat = Flat {
        size: [side, side, all.len() as u32],
        dimension: wgpu::TextureDimension::D2,
        format,
        pixel: 4,
        layers: all.iter().map(|p| p.levels.iter().map(Vec::as_slice).collect()).collect(),
    };
    texture(device, queue, &flat)
}

fn texture_type(
    sample_type: wgpu::TextureSampleType,
    view_dimension: wgpu::TextureViewDimension,
    multisampled: bool,
) -> wgpu::BindingType {
    wgpu::BindingType::Texture { sample_type, view_dimension, multisampled }
}

fn layout(device: &wgpu::Device, types: &[wgpu::BindingType]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = (0..)
        .zip(types)
        .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: *ty,
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries })
}

pub fn texture_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    views: &[&wgpu::TextureView],
) -> wgpu::BindGroup {
    let views: Vec<_> = views.iter().map(|view| wgpu::BindingResource::TextureView(view)).collect();
    group(device, layout, views)
}

fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    resources: Vec<wgpu::BindingResource<'_>>,
) -> wgpu::BindGroup {
    let entries: Vec<_> =
        (0..).zip(resources).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

/// A pipeline in few words.
struct Pipe<'a> {
    module: &'a wgpu::ShaderModule,
    vertex: &'a str,
    fragment: Option<&'a str>,
    layouts: &'a [&'a wgpu::BindGroupLayout],
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    strip: bool,
    target: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    samples: u32,
    /// Of a second picture that is drawn at the same time.
    also: Option<wgpu::TextureFormat>,
    /// Compare, and whether to write.
    depth: Option<(wgpu::CompareFunction, bool)>,
}

fn pipeline(device: &wgpu::Device, pipe: &Pipe<'_>) -> wgpu::RenderPipeline {
    let layouts: Vec<_> = pipe.layouts.iter().map(|layout| Some(*layout)).collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    let to = |format, blend| Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL });
    let mut targets = vec![to(pipe.target, pipe.blend)];
    targets.extend(pipe.also.map(|format| to(format, None)));
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: pipe.module,
            entry_point: Some(pipe.vertex),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: pipe.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: if pipe.strip {
                wgpu::PrimitiveTopology::TriangleStrip
            } else {
                wgpu::PrimitiveTopology::TriangleList
            },
            ..Default::default()
        },
        depth_stencil: pipe.depth.map(|(compare, write)| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: pipe.samples, ..Default::default() },
        fragment: pipe.fragment.map(|entry| wgpu::FragmentState {
            module: pipe.module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn stride<T>(
    step_mode: wgpu::VertexStepMode,
    attributes: &[wgpu::VertexAttribute],
) -> Option<wgpu::VertexBufferLayout<'_>> {
    Some(wgpu::VertexBufferLayout { array_stride: size_of::<T>() as u64, step_mode, attributes })
}

struct Grounds {
    film_layout: wgpu::BindGroupLayout,
    film_group: wgpu::BindGroup,
    layout: wgpu::BindGroupLayout,
    group: wgpu::BindGroup,
    cast_group: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    wide_shadow_view: wgpu::TextureView,
    lamp_shadow_view: wgpu::TextureView,
    heights: wgpu::Texture,
    relief: wgpu::Texture,
    relief_data: Picture,
    roads: wgpu::Texture,
    daylight: wgpu::Texture,
}

/// Sun and open sky for each point of the land, with other sunlight or that of a day.
fn light_of(sun: Option<Vec<u8>>) -> Vec<u8> {
    let light = include_bytes!("../../../assets/light.bin");
    let (day, open) = light.split_at(light.len() / 2);
    sun.as_deref().unwrap_or(day).iter().zip(open).flat_map(|(a, b)| [*a, *b]).collect()
}

/// Everything the shaders of the scene look things up in.
fn grounds(device: &wgpu::Device, queue: &wgpu::Queue, scene: &wgpu::Buffer, land: &Land) -> Grounds {
    use wgpu::TextureFormat as Format;
    use wgpu::TextureViewDimension as View;
    let sampler = |address, compare| {
        device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: if address == wgpu::AddressMode::Repeat { 8 } else { 1 },
            compare,
            ..Default::default()
        })
    };
    let tiles = sampler(wgpu::AddressMode::Repeat, None);
    let once = sampler(wgpu::AddressMode::ClampToEdge, None);
    let compares = sampler(wgpu::AddressMode::ClampToEdge, Some(wgpu::CompareFunction::LessEqual));
    let flat = |side, format, pixel, bytes| Flat {
        size: [side, side, 1],
        dimension: wgpu::TextureDimension::D2,
        format,
        pixel,
        layers: vec![vec![bytes]],
    };
    let n = land.points as u32;
    let heights = texture(device, queue, &flat(n, Format::R32Float, 4, bytemuck::cast_slice(&land.heights)));
    let relief_data = assets::relief(land);
    let relief = pictures(device, queue, std::slice::from_ref(&relief_data), Format::Rgba8Unorm);
    let light_data = light_of(None);
    let daylight = texture(device, queue, &flat(n / 2, Format::Rg8Unorm, 2, &light_data));
    let roads =
        texture(device, queue, &flat(super::roads::SIDE, Format::Rgba8Unorm, 4, &super::roads::atlas(land.map)));
    let road_view = view_of(&roads, View::D2);
    let light = view_of(&daylight, View::D2);
    let puffs = view_of(
        &texture(
            device,
            queue,
            &Flat {
                size: [96; 3],
                dimension: wgpu::TextureDimension::D3,
                format: Format::R8Unorm,
                pixel: 1,
                layers: vec![vec![include_bytes!("../../../assets/clouds.bin")]],
            },
        ),
        View::D3,
    );
    let (colors, bumps) = assets::ground();
    let colors = pictures(device, queue, &colors, Format::Rgba8UnormSrgb);
    let bumps = pictures(device, queue, &bumps, Format::Rgba8Unorm);
    let plates = pictures(device, queue, &super::plating::plates(), Format::Rgba8Unorm);
    let miku = pictures(device, queue, &assets::miku(), Format::Rgba8UnormSrgb);
    let shadow_map = |width, height| {
        let shadow = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        shadow.create_view(&wgpu::TextureViewDescriptor::default())
    };
    let (shadow_view, wide_shadow_view) =
        (shadow_map(SHADOW_SIDE, SHADOW_SIDE), shadow_map(WIDE_SHADOW_SIDE, WIDE_SHADOW_SIDE));
    let lamp_shadow_view = shadow_map(LAMP_SHADOW_FACE * LAMP_SHADOW_COLS, LAMP_SHADOW_FACE * LAMP_SHADOW_ROWS);

    let soft = wgpu::TextureSampleType::Float { filterable: true };
    let hard = wgpu::TextureSampleType::Float { filterable: false };
    let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    // Post-processing only needs scene bindings through the noise volume.
    // Including all terrain textures alongside the five post inputs exceeds WebGPU's 16-texture limit.
    const FILM_BINDINGS: usize = 7;
    let bindings = [
        UNIFORM,
        filtering,
        filtering,
        texture_type(hard, View::D2, false),
        texture_type(soft, View::D2, false),
        texture_type(soft, View::D2, false),
        texture_type(soft, View::D3, false),
        texture_type(soft, View::D2Array, false),
        texture_type(soft, View::D2Array, false),
        texture_type(wgpu::TextureSampleType::Depth, View::D2, false),
        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
        texture_type(soft, View::D2Array, false),
        texture_type(wgpu::TextureSampleType::Depth, View::D2, false),
        texture_type(soft, View::D2Array, false),
        texture_type(soft, View::D2, false),
        texture_type(wgpu::TextureSampleType::Depth, View::D2, false),
    ];
    let film_layout = layout(device, &bindings[..FILM_BINDINGS]);
    let layout = layout(device, &bindings);
    let flats = [&heights, &relief].map(|texture| view_of(texture, View::D2));
    let arrays = [&colors, &bumps, &plates, &miku].map(|texture| view_of(texture, View::D2Array));
    // A map can't be read while it is drawn, so that pass gets the other one in its place.
    let resources = |wide| {
        let view = wgpu::BindingResource::TextureView;
        vec![
            scene.as_entire_binding(),
            wgpu::BindingResource::Sampler(&tiles),
            wgpu::BindingResource::Sampler(&once),
            view(&flats[0]),
            view(&flats[1]),
            view(&light),
            view(&puffs),
            view(&arrays[0]),
            view(&arrays[1]),
            view(&shadow_view),
            wgpu::BindingResource::Sampler(&compares),
            view(&arrays[2]),
            view(wide),
            view(&arrays[3]),
            view(&road_view),
            view(&lamp_shadow_view),
        ]
    };
    let film_group =
        group(device, &film_layout, resources(&wide_shadow_view).into_iter().take(FILM_BINDINGS).collect());
    let [group, cast_group] = [&wide_shadow_view, &shadow_view].map(|wide| group(device, &layout, resources(wide)));
    Grounds {
        film_layout,
        film_group,
        layout,
        group,
        cast_group,
        shadow_view,
        wide_shadow_view,
        lamp_shadow_view,
        heights,
        relief,
        relief_data,
        roads,
        daylight,
    }
}

const UNIFORM: wgpu::BindingType = wgpu::BindingType::Buffer {
    ty: wgpu::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};

/// The squares of a piece of land.
fn grid() -> (Vec<[f32; 2]>, Vec<u16>) {
    let points = (0..33 * 33).map(|k| [(k % 33) as f32, (k / 33) as f32]);
    let order = (0..32 * 32_u16).flat_map(|k| {
        let a = k / 32 * 33 + k % 32;
        [a, a + 33, a + 1, a + 1, a + 33, a + 34]
    });
    (points.collect(), order.collect())
}

impl Pipes {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, land: &Land) -> (Self, Vec<Model>, Vec<[Part; PARTS]>) {
        use wgpu::BufferUsages as Usage;
        use wgpu::VertexStepMode::{Instance, Vertex};
        use wgpu::vertex_attr_array as attributes;

        let filled = |bytes: &[u8], usage| {
            let buffer = buffer(device, bytes.len(), usage);
            write_buffer(device, queue, &buffer, 0, bytes);
            buffer
        };
        let scene = buffer(device, size_of::<Scene>(), Usage::UNIFORM);
        let grounds = grounds(device, queue, &scene, land);
        let (corners, models, parts) = assets::models_with_parts();
        let (points, order) = grid();

        // ---- Shaders ----
        let shader = |wgsl: String| {
            reserve(device, wgsl.len());
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
            })
        };
        let with_common = |wgsl: &str| shader([include_str!("wgsl/common.wgsl"), wgsl].concat());
        let land_shader = with_common(concat!(include_str!("wgsl/water.wgsl"), include_str!("wgsl/land.wgsl")));
        let tree_shader = with_common(include_str!("wgsl/trees.wgsl"));
        let grass_shader = with_common(include_str!("wgsl/grass.wgsl"));
        let model_shader = with_common(include_str!("wgsl/model.wgsl"));
        let sky_shader = with_common(include_str!("wgsl/sky.wgsl"));
        let sea_shader = with_common(concat!(include_str!("wgsl/water.wgsl"), include_str!("wgsl/sea.wgsl")));
        let cloud_shader = with_common(concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/clouds.wgsl")));
        let stir_shader = with_common(concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/stir.wgsl")));
        let effect_shader = with_common(concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/effects.wgsl")));
        let fog_shader = with_common(concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/fog.wgsl")));
        let post_shader = with_common(include_str!("wgsl/post.wgsl"));
        let ui_shader = shader(include_str!("wgsl/ui.wgsl").into());
        let lamp_shade_shader = shader(include_str!("wgsl/lamp_shade.wgsl").into());

        // ---- Layouts ----
        let soft = wgpu::TextureSampleType::Float { filterable: true };
        let flat = wgpu::TextureViewDimension::D2;
        let depths = texture_type(wgpu::TextureSampleType::Depth, flat, true);
        let picture = texture_type(soft, flat, false);
        let shade_layout = layout(device, &[UNIFORM]);
        let lamp_shade_layout = layout(
            device,
            &[wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: std::num::NonZeroU64::new(64),
            }],
        );
        let cloud_layout = layout(device, &[depths, picture, picture]);
        let post_layout = layout(device, &[picture; 5]);
        let cube =
            texture_type(wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::Cube, false);
        let storage = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let ibl_layout = layout(device, &[cube, picture, storage]);
        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let page_layout = layout(device, &[UNIFORM, picture, filtering]);

        // ---- Buffers with one entry for each corner or copy ----
        let corner = attributes![0 => Snorm16x4, 1 => Snorm8x4, 9 => Snorm16x4, 10 => Snorm8x4, 11 => Snorm8x4];
        let thing =
            attributes![3 => Float32x3, 4 => Float32x4, 5 => Float32x3, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
        let model_buffers = [stride::<Corner>(Vertex, &corner), stride::<Thing>(Instance, &thing)];
        let point = attributes![0 => Float32x2];
        let piece = attributes![1 => Float32x4];
        let land_buffers = [stride::<[f32; 2]>(Vertex, &point), stride::<[f32; 4]>(Instance, &piece)];
        let dot = attributes![0 => Float32x3, 1 => Float32, 2 => Float32x4, 3 => Float32x4];
        let beam = attributes![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
        let ink = attributes![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Float32x2];

        // ---- Pipelines ----
        let nearer = Some((wgpu::CompareFunction::Greater, true));
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let solid = Pipe {
            module: &model_shader,
            vertex: "place",
            fragment: Some("skin"),
            layouts: &[&grounds.layout, &ibl_layout],
            buffers: &model_buffers,
            strip: false,
            target: HDR,
            blend: None,
            samples: SAMPLES,
            also: None,
            depth: nearer,
        };
        let shade = |vertex| {
            pipeline(
                device,
                &Pipe {
                    vertex,
                    fragment: None,
                    layouts: &[&shade_layout],
                    samples: 1,
                    depth: Some((wgpu::CompareFunction::Less, true)),
                    ..solid
                },
            )
        };
        let (shade, shade_wide) = (shade("shade"), shade("shade_wide"));
        let shade_lamp = pipeline(
            device,
            &Pipe {
                module: &lamp_shade_shader,
                vertex: "shade_lamp",
                fragment: None,
                layouts: &[&lamp_shade_layout],
                samples: 1,
                depth: Some((wgpu::CompareFunction::Less, true)),
                ..solid
            },
        );
        let model = pipeline(device, &solid);
        let land_pipe = pipeline(
            device,
            &Pipe { module: &land_shader, vertex: "shape", fragment: Some("surface"), buffers: &land_buffers, ..solid },
        );
        let block = attributes![0 => Float32x4];
        let tree_buffers = [stride::<[f32; 4]>(Instance, &block)];
        let trees = pipeline(
            device,
            &Pipe {
                module: &tree_shader,
                vertex: "grow",
                fragment: Some("leaves"),
                layouts: &[&grounds.layout],
                buffers: &tree_buffers,
                ..solid
            },
        );
        let trees_wide = pipeline(
            device,
            &Pipe {
                module: &tree_shader,
                vertex: "shade",
                fragment: None,
                layouts: &[&grounds.layout],
                buffers: &tree_buffers,
                samples: 1,
                depth: Some((wgpu::CompareFunction::Less, true)),
                ..solid
            },
        );
        let grass = pipeline(
            device,
            &Pipe {
                module: &grass_shader,
                vertex: "sprout",
                fragment: Some("blade_ink"),
                layouts: &[&grounds.layout, &ibl_layout],
                buffers: &tree_buffers,
                ..solid
            },
        );
        let sea_buffers = [stride::<[f32; 2]>(Vertex, &point)];
        let sea = pipeline(
            device,
            &Pipe { module: &sea_shader, vertex: "plain", fragment: Some("sea"), buffers: &sea_buffers, ..solid },
        );
        let sky = pipeline(
            device,
            &Pipe {
                module: &sky_shader,
                vertex: "everywhere",
                fragment: Some("above"),
                layouts: &[&grounds.layout],
                buffers: &[],
                depth: Some((wgpu::CompareFunction::GreaterEqual, true)),
                ..solid
            },
        );
        let screen = Pipe {
            module: &post_shader,
            vertex: "everywhere",
            layouts: &[&grounds.film_layout, &post_layout],
            buffers: &[],
            samples: 1,
            depth: None,
            ..solid
        };
        let post =
            |fragment, blend, target| pipeline(device, &Pipe { fragment: Some(fragment), blend, target, ..screen });
        let add = Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        });
        let clouds = pipeline(
            device,
            &Pipe {
                module: &cloud_shader,
                fragment: Some("march"),
                also: Some(OPEN),
                layouts: &[&grounds.layout, &cloud_layout],
                ..screen
            },
        );
        let stir = pipeline(
            device,
            &Pipe {
                module: &stir_shader,
                fragment: Some("stir"),
                layouts: &[&grounds.layout, &cloud_layout],
                ..screen
            },
        );
        let melt = pipeline(
            device,
            &Pipe {
                module: &cloud_shader,
                fragment: Some("melt"),
                layouts: &[&grounds.layout, &cloud_layout],
                ..screen
            },
        );
        let read = Some((wgpu::CompareFunction::Always, false));
        let lay = pipeline(
            device,
            &Pipe {
                module: &cloud_shader,
                fragment: Some("lay"),
                layouts: &[&grounds.layout, &cloud_layout],
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::SrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent::REPLACE,
                }),
                samples: SAMPLES,
                depth: read,
                ..screen
            },
        );
        let effect = |module, vertex, fragment, compare, buffers| {
            pipeline(
                device,
                &Pipe {
                    module,
                    vertex,
                    fragment: Some(fragment),
                    layouts: &[&grounds.layout, &cloud_layout],
                    buffers,
                    strip: true,
                    blend: over,
                    depth: Some((compare, false)),
                    ..solid
                },
            )
        };
        let dot_buffers = [stride::<Dot>(Instance, &dot)];
        let beam_buffers = [stride::<Beam>(Instance, &beam)];
        let dot_pipe = effect(&effect_shader, "sprite", "cloudlet", wgpu::CompareFunction::Greater, &dot_buffers);
        let beam_pipe = effect(&effect_shader, "beam", "streak", wgpu::CompareFunction::Greater, &beam_buffers);
        let fog_buffers = [stride::<Fog>(Instance, &beam[..4])];
        let fog_pipe = effect(&fog_shader, "hang", "veil", wgpu::CompareFunction::Always, &fog_buffers);
        let write = pipeline(
            device,
            &Pipe {
                module: &ui_shader,
                vertex: "put",
                fragment: Some("ink"),
                layouts: &[&page_layout],
                buffers: &[stride::<ui::Ink>(Vertex, &ink)],
                target: Canvas::FORMAT,
                blend: over,
                ..screen
            },
        );

        // ---- The page for text ----
        let page = buffer(device, 16, Usage::UNIFORM);
        let font = text::Fonts::read();
        let letters = view_of(
            &texture(
                device,
                queue,
                &Flat {
                    size: [font.width, font.height, 1],
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::R8Unorm,
                    pixel: 1,
                    layers: vec![vec![font.atlas]],
                },
            ),
            flat,
        );
        let once = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let page_group = group(
            device,
            &page_layout,
            vec![
                page.as_entire_binding(),
                wgpu::BindingResource::TextureView(&letters),
                wgpu::BindingResource::Sampler(&once),
            ],
        );
        // ---- Pre-filtered HDR IBL Cubemap, Live Portal RT & 256-slot Deferred Decal Buffer ----
        let env_map = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 32, height: 32, depth_or_array_layers: 6 },
            mip_level_count: 6,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::Cube),
        });
        let env_view = env_map.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let portal_tex = |format, samples| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d { width: 512, height: 512, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let portal_color = portal_tex(HDR, SAMPLES);
        let portal_depth = portal_tex(DEPTH, SAMPLES);
        let portal_resolved = portal_tex(HDR, 1);
        let portal_dummy = device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let decals = buffer(device, MOST_DECALS * size_of::<Decal>(), Usage::STORAGE);
        let ibl_group = group(
            device,
            &ibl_layout,
            vec![
                wgpu::BindingResource::TextureView(&env_view),
                wgpu::BindingResource::TextureView(&portal_resolved),
                decals.as_entire_binding(),
            ],
        );
        let portal_ibl_group = group(
            device,
            &ibl_layout,
            vec![
                wgpu::BindingResource::TextureView(&env_view),
                wgpu::BindingResource::TextureView(&portal_dummy),
                decals.as_entire_binding(),
            ],
        );
        // Concentric radial ocean grid (48 rings x 48 sectors) for 3D Gerstner wave displacement.
        const RINGS: usize = 48;
        const SECTORS: usize = 48;
        let mut sea_pts: Vec<[f32; 2]> = Vec::with_capacity((RINGS + 1) * (SECTORS + 1));
        for r in 0..=RINGS {
            let rf = r as f32 / RINGS as f32;
            for s in 0..=SECTORS {
                let sf = s as f32 / SECTORS as f32;
                sea_pts.push([rf, sf]);
            }
        }
        let mut sea_idx: Vec<u16> = Vec::with_capacity(RINGS * SECTORS * 6);
        let stride_s = (SECTORS + 1) as u16;
        for r in 0..RINGS as u16 {
            for s in 0..SECTORS as u16 {
                let a = r * stride_s + s;
                let b = a + 1;
                let c = a + stride_s;
                let d = c + 1;
                sea_idx.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        let sea_indices = sea_idx.len() as u32;

        let lamp_faces = buffer(device, LAMP_SHADOWS * 6 * LAMP_FACE_STRIDE, Usage::UNIFORM);
        let lamp_shade_group = group(
            device,
            &lamp_shade_layout,
            vec![wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &lamp_faces,
                offset: 0,
                size: std::num::NonZeroU64::new(64),
            })],
        );

        let mut pipes = Self {
            corners: filled(bytemuck::cast_slice(&corners), Usage::VERTEX),
            grid: filled(bytemuck::cast_slice(&points), Usage::VERTEX),
            grid_order: filled(bytemuck::cast_slice(&order), Usage::INDEX),
            sea_grid: filled(bytemuck::cast_slice(&sea_pts), Usage::VERTEX),
            sea_order: filled(bytemuck::cast_slice(&sea_idx), Usage::INDEX),
            sea_indices,
            woods: buffer(device, MOST_WOODS * 16, Usage::VERTEX),
            grass_patches: buffer(device, MOST_GRASS * 16, Usage::VERTEX),
            shades: buffer(device, MOST_WOODS * 16, Usage::VERTEX),
            pieces: buffer(device, MOST_PIECES * 16, Usage::VERTEX),
            things: buffer(device, MOST_THINGS * size_of::<Thing>(), Usage::VERTEX),
            casters: buffer(device, MOST_THINGS * size_of::<Thing>(), Usage::VERTEX),
            lamp_casters: buffer(device, MOST_THINGS * size_of::<Thing>(), Usage::VERTEX),
            lamp_faces,
            dots: buffer(device, MOST_DOTS * size_of::<Dot>(), Usage::VERTEX),
            beams: buffer(device, MOST_BEAMS * size_of::<Beam>(), Usage::VERTEX),
            fogs: buffer(device, MOST_FOGS * size_of::<Fog>(), Usage::VERTEX),
            decals,
            ink: buffer(device, MOST_INK * size_of::<ui::Ink>(), Usage::VERTEX),
            shade_group: group(device, &shade_layout, vec![scene.as_entire_binding()]),
            lamp_shade_group,
            scene,
            page,
            page_group,
            shadow_view: grounds.shadow_view,
            wide_shadow_view: grounds.wide_shadow_view,
            lamp_shadow_view: grounds.lamp_shadow_view,
            portal_color,
            portal_depth,
            portal_resolved,
            env_map,
            heights: grounds.heights,
            relief: grounds.relief,
            relief_data: grounds.relief_data,
            roads: grounds.roads,
            daylight: grounds.daylight,
            scene_group: grounds.group,
            film_group: grounds.film_group,
            ibl_group,
            summer_group: None,
            portal_ibl_group,
            cast_group: grounds.cast_group,
            cloud_layout,
            bright: post("bright", None, HDR),
            down: post("down", None, HDR),
            up: post("up", add, HDR),
            streak: post("streak", None, HDR),
            adapt: post("adapt", Some(wgpu::BlendState::ALPHA_BLENDING), HDR),
            dirt: post("dirt", None, DUST),
            develop: post("develop", None, Canvas::FORMAT),
            post_layout,
            ibl_layout,
            shade,
            shade_wide,
            shade_lamp,
            model,
            land: land_pipe,
            trees,
            trees_wide,
            grass,
            sea,
            sky,
            stir,
            clouds,
            melt,
            lay,
            dot: dot_pipe,
            beam: beam_pipe,
            fog: fog_pipe,
            write,
        };
        pipes.set_summer(device, queue, land.map);
        pipes.update_env_map(
            device,
            queue,
            &air::Air::of(Sky::DAY, land.map.layout().latitude),
            dogfight_rules::message::Season::Summer,
        );
        (pipes, models, parts)
    }
}

impl Pipes {
    /// Upload pre-filtered HDR IBL environment cubemap (6 faces x 6 roughness mip levels).
    pub fn update_env_map(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        air: &air::Air,
        season: dogfight_rules::message::Season,
    ) {
        let faces = air::env_cubemap(air, season);
        for (face, mips) in faces.iter().enumerate() {
            for (mip, bytes) in mips.iter().enumerate() {
                let side = (32 >> mip).max(1) as u32;
                write_texture(
                    device,
                    queue,
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.env_map,
                        mip_level: mip as u32,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: face as u32 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytes,
                    8,
                    wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                );
            }
        }
    }

    /// Land uses the model pipeline's portal slot for the active valley's albedo.
    /// Keep the island free of the extra texture and reuse the dummy binding there.
    pub fn set_summer(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, map: Map) {
        self.summer_group = assets::summer(map).map(|picture| {
            let texture = pictures(device, queue, &[picture], wgpu::TextureFormat::Rgba8UnormSrgb);
            let surface = view_of(&texture, wgpu::TextureViewDimension::D2);
            let sky = view_of(&self.env_map, wgpu::TextureViewDimension::Cube);
            group(
                device,
                &self.ibl_layout,
                vec![
                    wgpu::BindingResource::TextureView(&sky),
                    wgpu::BindingResource::TextureView(&surface),
                    self.decals.as_entire_binding(),
                ],
            )
        });
    }

    pub fn terrain_group(&self) -> &wgpu::BindGroup {
        self.summer_group.as_ref().unwrap_or(&self.portal_ibl_group)
    }

    pub fn replace_land(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, land: &Land) {
        let write = |texture: &wgpu::Texture, mip_level: u32, bytes: &[u8]| {
            let side = texture.width() >> mip_level;
            write_texture(
                device,
                queue,
                wgpu::TexelCopyTextureInfo { mip_level, ..texture.as_image_copy() },
                bytes,
                4,
                wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            );
        };
        write(&self.roads, 0, &super::roads::atlas(land.map));
        write(&self.heights, 0, bytemuck::cast_slice(&land.heights));
        self.relief_data = assets::relief(land);
        for (level, bytes) in (0..).zip(&self.relief_data.levels) {
            write(&self.relief, level, bytes);
        }
    }

    /// Sub-upload a deformed terrain patch: heightfield texels, recomputed 3x3 Sobel normals,
    /// blast-cleared forest cover, and updated mip pyramid for the affected rectangle.
    pub fn update_land_region(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        land: &Land,
        rect: (usize, usize, usize, usize),
        blast_at: Vec3,
        blast_radius: f32,
    ) {
        let (x0, z0, x1, z1) = rect;
        let n = land.points;
        let w = x1 - x0 + 1;
        let h = z1 - z0 + 1;
        let mut h_patch = Vec::with_capacity(w * h);
        for j in z0..=z1 {
            let row = j * n;
            h_patch.extend_from_slice(&land.heights[row + x0..=row + x1]);
        }
        write_texture(
            device,
            queue,
            wgpu::TexelCopyTextureInfo {
                texture: &self.heights,
                mip_level: 0,
                origin: wgpu::Origin3d { x: x0 as u32, y: z0 as u32, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&h_patch),
            4,
            wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        );

        let size = land.map.layout().size;
        let cell = size / n as f32;
        let heights = &land.heights;
        let clear_r = blast_radius * 1.15;
        let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
        {
            let level0 = &mut self.relief_data.levels[0];
            for j in z0..=z1 {
                let (above, below) = (j.saturating_sub(1) * n, (j + 1).min(n - 1) * n);
                let row = j * n;
                let wz = j as f32 * cell - size / 2.;
                for i in x0..=x1 {
                    let (left, right) = (i.saturating_sub(1), (i + 1).min(n - 1));
                    let tl = heights[above + left];
                    let tc = heights[above + i];
                    let tr = heights[above + right];
                    let ml = heights[row + left];
                    let mr = heights[row + right];
                    let bl = heights[below + left];
                    let bc = heights[below + i];
                    let br = heights[below + right];
                    let dx = ((tl + 2. * ml + bl) - (tr + 2. * mr + br)) / (8. * cell);
                    let dz = ((tl + 2. * tc + tr) - (bl + 2. * bc + br)) / (8. * cell);
                    let up = 1. / (dx * dx + dz * dz + 1.).sqrt();
                    let px = (row + i) * 4;
                    level0[px] = byte(dx * up * 0.5 + 0.5);
                    level0[px + 1] = byte(dz * up * 0.5 + 0.5);
                    let wx = i as f32 * cell - size / 2.;
                    let dist = (wx - blast_at.x).hypot(wz - blast_at.z);
                    if dist < clear_r {
                        // Blast clears trees inside the crater and thins the immediate blast rim.
                        let keep = ((dist / clear_r - 0.55) / 0.45).clamp(0., 1.);
                        level0[px + 3] = ((f32::from(level0[px + 3])) * keep) as u8;
                    }
                }
            }
        }

        // Propagate the dirty rectangle up the mip chain and sub-upload each mip patch.
        let (mut rx0, mut rz0, mut rx1, mut rz1) = (x0, z0, x1, z1);
        let levels = self.relief_data.levels.len();
        for mip in 0..levels {
            let side = n >> mip;
            if mip > 0 {
                let prev_side = side * 2;
                (rx0, rz0, rx1, rz1) = (rx0 / 2, rz0 / 2, (rx1 / 2).min(side - 1), (rz1 / 2).min(side - 1));
                let (prev, cur) = self.relief_data.levels.split_at_mut(mip);
                let src = &prev[mip - 1];
                let dst = &mut cur[0];
                for j in rz0..=rz1 {
                    for i in rx0..=rx1 {
                        let out = (j * side + i) * 4;
                        let a = ((j * 2) * prev_side + i * 2) * 4;
                        let b = a + 4;
                        let c = ((j * 2 + 1) * prev_side + i * 2) * 4;
                        let d = c + 4;
                        for ch in 0..4 {
                            let sum = u16::from(src[a + ch])
                                + u16::from(src[b + ch])
                                + u16::from(src[c + ch])
                                + u16::from(src[d + ch]);
                            dst[out + ch] = ((sum + 2) / 4) as u8;
                        }
                    }
                }
            }
            let pw = rx1 - rx0 + 1;
            let ph = rz1 - rz0 + 1;
            let mut patch = Vec::with_capacity(pw * ph * 4);
            let src = &self.relief_data.levels[mip];
            for j in rz0..=rz1 {
                let start = (j * side + rx0) * 4;
                patch.extend_from_slice(&src[start..start + pw * 4]);
            }
            write_texture(
                device,
                queue,
                wgpu::TexelCopyTextureInfo {
                    texture: &self.relief,
                    mip_level: mip as u32,
                    origin: wgpu::Origin3d { x: rx0 as u32, y: rz0 as u32, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &patch,
                4,
                wgpu::Extent3d { width: pw as u32, height: ph as u32, depth_or_array_layers: 1 },
            );
        }
    }

    /// The sun moved, and with it the shadows of the mountains.
    pub fn shine(&self, device: &wgpu::Device, queue: &wgpu::Queue, land: &Land, sky: Sky, sun: Vec3) {
        let side = self.daylight.width();
        let shadows = || air::shadows(land, sun, side as usize);
        let light = match land.map {
            Map::Island => light_of((sky != Sky::DAY).then(shadows)),
            // The low fells leave nearly the whole sky open.
            Map::Aavasaksa | Map::Toholampi => shadows().into_iter().flat_map(|sun| [sun, 248]).collect(),
        };
        write_texture(device, queue, self.daylight.as_image_copy(), &light, 2, self.daylight.size());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_shader_is_sound() {
        let common = include_str!("wgsl/common.wgsl");
        let scene = [
            ("land", concat!(include_str!("wgsl/water.wgsl"), include_str!("wgsl/land.wgsl"))),
            ("trees", include_str!("wgsl/trees.wgsl")),
            ("grass", include_str!("wgsl/grass.wgsl")),
            ("model", include_str!("wgsl/model.wgsl")),
            ("sea", concat!(include_str!("wgsl/water.wgsl"), include_str!("wgsl/sea.wgsl"))),
            ("sky", include_str!("wgsl/sky.wgsl")),
            ("clouds", concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/clouds.wgsl"))),
            ("stir", concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/stir.wgsl"))),
            ("effects", concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/effects.wgsl"))),
            ("fog", concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/fog.wgsl"))),
            ("post", include_str!("wgsl/post.wgsl")),
        ];
        let all = scene.map(|(name, wgsl)| (name, [common, wgsl].concat()));
        for (name, wgsl) in all.into_iter().chain([
            ("ui", include_str!("wgsl/ui.wgsl").into()),
            ("lamp_shade", include_str!("wgsl/lamp_shade.wgsl").into()),
        ]) {
            let module =
                naga::front::wgsl::parse_str(&wgsl).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&wgsl)));
            let flags = naga::valid::ValidationFlags::all();
            naga::valid::Validator::new(flags, naga::valid::Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&wgsl)));
        }
    }
}
