//! Pipelines, buffers and textures that stay for the whole game.

use dogfight_rules::land::{Land, Map};
use dogfight_rules::message::Sky;
use glam::Vec3;
use mumina_arcade_sdk::gpu::Canvas;
use mumina_arcade_sdk::wgpu;

use super::air;
use super::assets::{self, Corner, Model, PARTS, Part, Picture};
use super::{Beam, Dot, Fog, MOST_BEAMS, MOST_DOTS, MOST_FOGS, MOST_INK, MOST_THINGS, Scene, Thing, text, ui};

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
const MOST_PIECES: usize = 2048;
pub const MOST_WOODS: usize = 1024;

pub struct Pipes {
    pub scene: wgpu::Buffer,
    pub page: wgpu::Buffer,
    pub corners: wgpu::Buffer,
    pub grid: wgpu::Buffer,
    pub grid_order: wgpu::Buffer,
    pub pieces: wgpu::Buffer,
    pub woods: wgpu::Buffer,
    pub shades: wgpu::Buffer,
    pub things: wgpu::Buffer,
    /// Things that throw a wide shadow.
    pub casters: wgpu::Buffer,
    pub dots: wgpu::Buffer,
    pub beams: wgpu::Buffer,
    pub fogs: wgpu::Buffer,
    pub ink: wgpu::Buffer,
    pub shadow_view: wgpu::TextureView,
    pub wide_shadow_view: wgpu::TextureView,
    heights: wgpu::Texture,
    relief: wgpu::Texture,
    daylight: wgpu::Texture,
    pub scene_group: wgpu::BindGroup,
    pub shade_group: wgpu::BindGroup,
    /// Like the one of the scene, for drawing into the wide shadow map.
    pub cast_group: wgpu::BindGroup,
    pub page_group: wgpu::BindGroup,
    /// Depths and two pictures: of clouds, or of mist.
    pub cloud_layout: wgpu::BindGroupLayout,
    pub post_layout: wgpu::BindGroupLayout,
    pub shade: wgpu::RenderPipeline,
    pub shade_wide: wgpu::RenderPipeline,
    pub model: wgpu::RenderPipeline,
    pub land: wgpu::RenderPipeline,
    pub trees: wgpu::RenderPipeline,
    pub trees_wide: wgpu::RenderPipeline,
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
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d { x: 0, y: 0, z },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * flat.pixel),
                    rows_per_image: Some(height),
                },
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
    layout: wgpu::BindGroupLayout,
    group: wgpu::BindGroup,
    cast_group: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    wide_shadow_view: wgpu::TextureView,
    heights: wgpu::Texture,
    relief: wgpu::Texture,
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
    let relief = pictures(device, queue, &[assets::relief(land)], Format::Rgba8Unorm);
    let daylight = texture(device, queue, &flat(n / 2, Format::Rg8Unorm, 2, &light_of(None)));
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
    let shadow_map = |side| {
        let shadow = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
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
    let (shadow_view, wide_shadow_view) = (shadow_map(SHADOW_SIDE), shadow_map(WIDE_SHADOW_SIDE));

    let soft = wgpu::TextureSampleType::Float { filterable: true };
    let hard = wgpu::TextureSampleType::Float { filterable: false };
    let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    let layout = layout(
        device,
        &[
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
        ],
    );
    let flats = [&heights, &relief].map(|texture| view_of(texture, View::D2));
    let arrays = [&colors, &bumps, &plates, &miku].map(|texture| view_of(texture, View::D2Array));
    // A map can't be read while it is drawn, so that pass gets the other one in its place.
    let [group, cast_group] = [&wide_shadow_view, &shadow_view].map(|wide| {
        let view = wgpu::BindingResource::TextureView;
        let all = vec![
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
        ];
        group(device, &layout, all)
    });
    Grounds { layout, group, cast_group, shadow_view, wide_shadow_view, heights, relief, daylight }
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
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let scene = buffer(device, size_of::<Scene>(), Usage::UNIFORM);
        let grounds = grounds(device, queue, &scene, land);
        let (corners, models, parts) = assets::models_with_parts();
        let (points, order) = grid();

        // ---- Shaders ----
        let shader = |wgsl: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
            })
        };
        let with_common = |wgsl: &str| shader([include_str!("wgsl/common.wgsl"), wgsl].concat());
        let land_shader = with_common(concat!(include_str!("wgsl/water.wgsl"), include_str!("wgsl/land.wgsl")));
        let tree_shader = with_common(include_str!("wgsl/trees.wgsl"));
        let model_shader = with_common(include_str!("wgsl/model.wgsl"));
        let sky_shader = with_common(include_str!("wgsl/sky.wgsl"));
        let sea_shader = with_common(concat!(include_str!("wgsl/water.wgsl"), include_str!("wgsl/sea.wgsl")));
        let cloud_shader = with_common(concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/clouds.wgsl")));
        let stir_shader = with_common(concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/stir.wgsl")));
        let effect_shader = with_common(concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/effects.wgsl")));
        let fog_shader = with_common(concat!(include_str!("wgsl/mist.wgsl"), include_str!("wgsl/fog.wgsl")));
        let post_shader = with_common(include_str!("wgsl/post.wgsl"));
        let ui_shader = shader(include_str!("wgsl/ui.wgsl").into());

        // ---- Layouts ----
        let soft = wgpu::TextureSampleType::Float { filterable: true };
        let flat = wgpu::TextureViewDimension::D2;
        let depths = texture_type(wgpu::TextureSampleType::Depth, flat, true);
        let picture = texture_type(soft, flat, false);
        let shade_layout = layout(device, &[UNIFORM]);
        let cloud_layout = layout(device, &[depths, picture, picture]);
        let post_layout = layout(device, &[picture; 5]);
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
            layouts: &[&grounds.layout],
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
        let model = pipeline(device, &solid);
        let land_pipe = pipeline(
            device,
            &Pipe { module: &land_shader, vertex: "shape", fragment: Some("surface"), buffers: &land_buffers, ..solid },
        );
        let block = attributes![0 => Float32x4];
        let tree_buffers = [stride::<[f32; 4]>(Instance, &block)];
        let trees = pipeline(
            device,
            &Pipe { module: &tree_shader, vertex: "grow", fragment: Some("leaves"), buffers: &tree_buffers, ..solid },
        );
        let trees_wide = pipeline(
            device,
            &Pipe {
                module: &tree_shader,
                vertex: "shade",
                fragment: None,
                buffers: &tree_buffers,
                samples: 1,
                depth: Some((wgpu::CompareFunction::Less, true)),
                ..solid
            },
        );
        let sea = pipeline(
            device,
            &Pipe { module: &sea_shader, vertex: "plain", fragment: Some("sea"), buffers: &[], ..solid },
        );
        let sky = pipeline(
            device,
            &Pipe {
                module: &sky_shader,
                vertex: "everywhere",
                fragment: Some("above"),
                buffers: &[],
                depth: Some((wgpu::CompareFunction::GreaterEqual, true)),
                ..solid
            },
        );
        let screen = Pipe {
            module: &post_shader,
            vertex: "everywhere",
            layouts: &[&grounds.layout, &post_layout],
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
        let pipes = Self {
            corners: filled(bytemuck::cast_slice(&corners), Usage::VERTEX),
            grid: filled(bytemuck::cast_slice(&points), Usage::VERTEX),
            grid_order: filled(bytemuck::cast_slice(&order), Usage::INDEX),
            woods: buffer(device, MOST_WOODS * 16, Usage::VERTEX),
            shades: buffer(device, MOST_WOODS * 16, Usage::VERTEX),
            pieces: buffer(device, MOST_PIECES * 16, Usage::VERTEX),
            things: buffer(device, MOST_THINGS * size_of::<Thing>(), Usage::VERTEX),
            casters: buffer(device, MOST_THINGS * size_of::<Thing>(), Usage::VERTEX),
            dots: buffer(device, MOST_DOTS * size_of::<Dot>(), Usage::VERTEX),
            beams: buffer(device, MOST_BEAMS * size_of::<Beam>(), Usage::VERTEX),
            fogs: buffer(device, MOST_FOGS * size_of::<Fog>(), Usage::VERTEX),
            ink: buffer(device, MOST_INK * size_of::<ui::Ink>(), Usage::VERTEX),
            shade_group: group(device, &shade_layout, vec![scene.as_entire_binding()]),
            scene,
            page,
            page_group,
            shadow_view: grounds.shadow_view,
            wide_shadow_view: grounds.wide_shadow_view,
            heights: grounds.heights,
            relief: grounds.relief,
            daylight: grounds.daylight,
            scene_group: grounds.group,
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
            shade,
            shade_wide,
            model,
            land: land_pipe,
            trees,
            trees_wide,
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
        (pipes, models, parts)
    }
}

impl Pipes {
    pub fn replace_land(&self, queue: &wgpu::Queue, land: &Land) {
        let write = |texture: &wgpu::Texture, mip_level: u32, bytes: &[u8]| {
            let side = texture.width() >> mip_level;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { mip_level, ..texture.as_image_copy() },
                bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 4), rows_per_image: Some(side) },
                wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            );
        };
        write(&self.heights, 0, bytemuck::cast_slice(&land.heights));
        for (level, bytes) in (0..).zip(assets::relief(land).levels) {
            write(&self.relief, level, &bytes);
        }
    }

    /// The sun moved, and with it the shadows of the mountains.
    pub fn shine(&self, queue: &wgpu::Queue, land: &Land, sky: Sky, sun: Vec3) {
        let side = self.daylight.width();
        let shadows = || air::shadows(land, sun, side as usize);
        let light = match land.map {
            Map::Island => light_of((sky != Sky::Day).then(shadows)),
            // The low fells leave nearly the whole sky open.
            Map::Aavasaksa | Map::Toholampi => shadows().into_iter().flat_map(|sun| [sun, 248]).collect(),
        };
        queue.write_texture(
            self.daylight.as_image_copy(),
            &light,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 2), rows_per_image: Some(side) },
            self.daylight.size(),
        );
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
        for (name, wgsl) in all.into_iter().chain([("ui", include_str!("wgsl/ui.wgsl").into())]) {
            let module =
                naga::front::wgsl::parse_str(&wgsl).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&wgsl)));
            let flags = naga::valid::ValidationFlags::all();
            naga::valid::Validator::new(flags, naga::valid::Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&wgsl)));
        }
    }
}
