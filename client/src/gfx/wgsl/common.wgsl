// In front of every shader of the scene. Positions are in metres, and relative to the eye wherever
// a name says `near`.
struct Scene {
    // From near the eye to the screen, and back.
    view: mat4x4f,
    back: mat4x4f,
    // From near the eye to the shadow map.
    shade: mat4x4f,
    eye: vec4f,      // w: seconds
    forward: vec4f,  // w: distance of the near plane
    size: vec4f,     // pixels of the scene, then of the screen
    quality: vec4f,  // steps through clouds, detail of the ground, reach of trees, touch
    mood: vec4f,     // grey, red, blur of speed, jolt
    lens: vec4f,     // sun on the screen, how much of it shows, radians in a pixel
    blasts: array<vec4f, 4>, // shock waves: middle on the screen, radius and strength
    lamps: array<vec4f, 8>,  // lights near the eye: place and reach, then colour
    extra: vec4f,    // drops on the lens, number of lamps, sunbeams, flash
    heat: array<vec4f, 2>, // hot air behind nozzles and at the gun: middle on the screen, radius and strength
    // The weather, see air.rs.
    sun: vec4f,      // where it is, 1 for the moon
    sunlight: vec4f, // lamps that are on
    rim: vec4f,      // rain
    warm: vec4f,     // more clouds
    zenith: vec4f,   // stars
    halo: vec4f,     // mist
    core: vec4f,     // lightning
    dim: vec4f,      // exposure
    mist: vec4f,     // how thick, how much higher than usual, how patchy
    // From near the eye to the wide shadow map.
    wide: mat4x4f,
    scorch: array<vec4f, 8>, // burnt ground: near x and z, radius, and how much still glows
    field: vec4f, // runway x, z, angle and width of the map in metres
    bases: array<vec4f, 2>, // x, z, angle
    flags: vec4f,    // valley, carrier bases, winter, corners in the shade
    sight: vec4f,    // how quickly the eye gets used to the light, steps through mist
    drift: vec4f,    // corner of the moving air, width of its squares, top of the highest mist
    shift: vec4f,    // how many squares it moved, and seconds of this step
    stirs: array<vec4f, 16>, // who stirs it: place and reach, then speed and force
}
@group(0) @binding(0) var<uniform> s: Scene;
@group(0) @binding(1) var tiles: sampler;
@group(0) @binding(2) var once: sampler;
@group(0) @binding(3) var heights: texture_2d<f32>;
@group(0) @binding(4) var relief: texture_2d<f32>;    // normal x and z, shore height or land use, trees
@group(0) @binding(5) var daylight: texture_2d<f32>;  // sun and open sky
@group(0) @binding(6) var puffs: texture_3d<f32>;
@group(0) @binding(7) var ground: texture_2d_array<f32>;
@group(0) @binding(8) var bumps: texture_2d_array<f32>;
@group(0) @binding(9) var shadows: texture_depth_2d;
@group(0) @binding(10) var compares: sampler_comparison;
@group(0) @binding(11) var plates: texture_2d_array<f32>;   // slope, how rough, how bright; see plating.rs

@group(0) @binding(12) var wide_shadows: texture_depth_2d;  // of houses, ships and all planes
@group(0) @binding(13) var miku: texture_2d_array<f32>;   // clothes, boots, hair, face

// Light of the sun on a clear day.
const DAYLIGHT = vec3f(4.3, 3.35, 2.35);
// Colour of lightning.
const BOLT = vec3f(0.62, 0.70, 1.05);
fn valley() -> bool { return s.flags.x > 0.5; }
fn carriers() -> bool { return s.flags.y > 0.5; }
fn winter() -> bool { return s.flags.z > 0.5; }
const PI = 3.14159265;

fn sky_base(d: vec3f) -> vec3f {
    let up = max(d.y, 0.);
    let to_sun = max(dot(d, s.sun.xyz), 0.);
    let flat_sun = max(dot(normalize(vec3f(d.x, 0.001, d.z)), normalize(vec3f(s.sun.x, 0., s.sun.z))), 0.);
    let alt = smoothstep(2000., 6000., s.eye.y);
    let high = 1. - exp(-up * mix(3.4, 4.4, alt));
    let rim = mix(s.rim.rgb, s.warm.rgb, pow(flat_sun, 2.5) * 0.85);
    let zenith = s.zenith.rgb * mix(vec3f(1.), vec3f(0.45, 0.54, 0.72), alt);
    var c = mix(rim, zenith, high);
    c += s.halo.rgb * pow(to_sun, 7.);
    return c + BOLT * s.core.w * 0.5;
}

fn sky(d: vec3f) -> vec3f {
    let to_sun = max(dot(d, s.sun.xyz), 0.);
    return sky_base(d) + s.core.rgb * pow(to_sun, 90.);
}

fn sky_ambient(n: vec3f) -> vec3f {
    let up = n.y * 0.5 + 0.5;
    let side = dot(n, s.sun.xyz) * 0.5 + 0.5;
    return (mix(vec3f(0.16, 0.155, 0.14), vec3f(0.36, 0.47, 0.68), up) + vec3f(0.16, 0.10, 0.05) * side) * s.dim.rgb
        + BOLT * s.core.w * (0.4 + up);
}

// Something as bright as on a clear day, in this weather.
fn weathered(c: vec3f) -> vec3f { return c * mix(s.dim.rgb, s.sunlight.rgb / DAYLIGHT, 0.5) + c * BOLT * s.core.w; }

// How much air is between the eye and a point this far away.
fn air(d: vec3f, far: f32) -> f32 {
    let fall = 1. / 1500.;
    let y = select(d.y, 0.0002, abs(d.y) < 0.0002);
    let depth = exp(-max(s.eye.y, 0.) * fall) * (1. - exp(-far * y * fall)) / (y * fall);
    return 1. - exp((-depth / 21000. - far / 90000.) * s.halo.w);
}

fn haze(color: vec3f, d: vec3f, far: f32) -> vec3f {
    // Exclude the razor-sharp solar core so backlit mountain faces stay cleanly silhouetted.
    let away = sky_base(normalize(vec3f(d.x, max(d.y, 0.03), d.z)));
    var mist = air(d, far);
    // Fade the distant valley to the horizon before the surveyed area ends.
    if valley() {
        let p = abs(s.eye.xz + d.xz * far);
        mist = max(mist, smoothstep(13800., s.field.w * 0.5 - 32., max(p.x, p.y)));
    }
    // Air scatters blue light the most: far mountains turn blue before they fade, and what is bright
    // behind them turns warmer.
    let through = exp(log(max(1. - mist, 1e-4)) * vec3f(0.78, 0.98, 1.34));
    return mix(away, color, through);
}

fn puff(p: vec3f) -> f32 {
    return textureSampleLevel(puffs, tiles, p, 0.).r;
}

const CLOUD_LOW = 1650.;
const CLOUD_HIGH = 2950.;

fn cloud_cover(p: vec2f) -> f32 {
    let q = p + vec2f(14., 6.) * s.eye.w;
    let a = puff(vec3f(q / 23000., 0.31));
    let b = puff(vec3f(q.yx / 9100., 0.77));
    return smoothstep(0.50, 0.74, a * 0.62 + b * 0.48 + s.warm.w);
}

fn cloud(p: vec3f, cover: f32, fine: bool) -> f32 {
    let h = (p.y - CLOUD_LOW) / (CLOUD_HIGH - CLOUD_LOW);
    if h <= 0. || h >= 1. || cover <= 0.01 { return 0.; }
    let q = p + vec3f(14., 0., 6.) * s.eye.w;
    let top = 0.22 + 0.78 * cover;
    let shape = smoothstep(0., 0.07, h) * (1. - smoothstep(top * 0.45, top, h));
    let body = puff(q / vec3f(3600., 3000., 3600.));
    var d = body * 0.75 + 0.25 - (1. - cover * shape) * 0.86;
    if d <= 0. { return 0.; }
    if fine {
        d -= (1. - puff(q / 730.)) * 0.20 * (1. - d) + (1. - puff(q / 210.)) * 0.07;
    }
    return clamp(d * 3.2, 0., 1.);
}

// Sun that gets through the clouds to something below them.
fn cloud_shadow(p: vec3f) -> f32 {
    let up = max(CLOUD_LOW + 260. - p.y, 0.) / max(s.sun.y, 0.2);
    let at = p + s.sun.xyz * up;
    let there = 1. - smoothstep(CLOUD_LOW, CLOUD_LOW + 500., p.y);
    let q = vec3f(at.x, CLOUD_LOW + 260., at.z);
    return 1. - 0.78 * there * smoothstep(0.02, 0.4, cloud(q, cloud_cover(at.xz), false));
}

fn on_land(p: vec2f) -> vec2f {
    return p / s.field.w + 0.5 + 0.5 / 2048.;
}

fn land_height(p: vec2f) -> f32 {
    let q = clamp((p / s.field.w + 0.5) * 2048., vec2f(0.), vec2f(2046.99));
    let i = vec2i(q);
    let f = fract(q);
    let a = textureLoad(heights, i, 0).r;
    let b = textureLoad(heights, i + vec2i(1, 0), 0).r;
    let c = textureLoad(heights, i + vec2i(0, 1), 0).r;
    let d = textureLoad(heights, i + vec2i(1, 1), 0).r;
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn hash2(p: vec2f) -> vec2f {
    let q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.xx + r.yz) * r.zy);
}

// Rough and shiny surfaces under the sun, after Trowbridge and Reitz.
fn glint(n: vec3f, to_eye: vec3f, rough: f32) -> f32 {
    let half_way = normalize(to_eye + s.sun.xyz);
    let a = rough * rough;
    let c = max(dot(n, half_way), 0.);
    let k = c * c * (a * a - 1.) + 1.;
    return a * a / (PI * k * k) * 0.25;
}

// What explosions, flares and muzzles throw on a surface.
fn lamplight(near: vec3f, n: vec3f) -> vec3f {
    var sum = vec3f(0.);
    for (var i = 0; i < i32(s.extra.y); i++) {
        let lamp = s.lamps[i * 2];
        let to = lamp.xyz - near;
        let part = dot(to, to) / (lamp.w * lamp.w);
        if part >= 1. { continue; }
        let facing = max(dot(n, normalize(to)) * 0.8 + 0.2, 0.);
        sum += s.lamps[i * 2 + 1].rgb * (1. - part) * (1. - part) * facing / (1. + 60. * part);
    }
    return sum;
}

// Shadows that planes, houses and ships throw on something with this normal, up to a kilometre away.
fn wide_shadow(near: vec3f, n: vec3f) -> f32 {
    let q = s.wide * vec4f(near + n * 1.3, 1.);
    let edge = max(abs(q.x), abs(q.y));
    if edge > 0.97 || q.z >= 1. { return 1.; }
    let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
    let world = near + s.eye.xyz;
    let angle = hash2(floor(world.xz * 2.)).x * 2. * PI;
    let cs = cos(angle);
    let sn = sin(angle);
    let rot = mat2x2f(cs, -sn, sn, cs);
    let taps = select(4, 8, s.quality.x > 30.);
    var sum = 0.;
    for (var i = 0; i < taps; i++) {
        let r = sqrt((f32(i) + 0.5) / f32(taps)) * 1.45 / 2048.;
        let a = f32(i) * 2.39996;
        let shift = rot * vec2f(cos(a), sin(a)) * r;
        sum += textureSampleCompareLevel(wide_shadows, compares, uv + shift, q.z - 0.00025);
    }
    return mix(sum / f32(taps), 1., smoothstep(0.85, 0.97, edge));
}

// The sharp shadow of our own plane, however far below it the ground is. Softer the deeper it falls.
fn deep_shadow(near: vec3f, taps: i32) -> f32 {
    let q = s.shade * vec4f(near, 1.);
    if max(abs(q.x), abs(q.y)) > 0.97 || q.z < 0.4 { return 1.; }
    let deep = (q.z - 0.5) * 68.;
    let soft = min(0.12 + deep * 0.0045, 2.6) / 34.;
    let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
    var sum = 0.;
    for (var i = 0; i < taps; i++) {
        // A spiral of points.
        let r = sqrt((f32(i) + 0.5) / f32(taps)) * soft;
        let turn = f32(i) * 2.39996;
        sum += textureSampleCompareLevel(shadows, compares, uv + vec2f(cos(turn), sin(turn)) * r, min(q.z - 0.004, 0.9999));
    }
    return sum / f32(taps);
}

struct Full {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
}

// One triangle over the whole screen.
fn whole(i: u32, z: f32) -> Full {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Full(vec4f(uv * vec2f(2., -2.) + vec2f(-1., 1.), z, 1.), uv);
}

fn ray(uv: vec2f) -> vec3f {
    let far = s.back * vec4f(uv * vec2f(2., -2.) + vec2f(-1., 1.), 0.5, 1.);
    return normalize(far.xyz / far.w);
}
