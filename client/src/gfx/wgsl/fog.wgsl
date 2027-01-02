// Fog that hangs around a plane, as a volume: the collar near the speed of sound, and sheets over
// the wings in hard turns. Drawn as the back of a box, so that it also works from the inside.
struct Fog {
    @location(0) at: vec4f,      // and the size of one unit
    @location(1) back: vec4f,    // and how thick
    @location(2) right: vec4f,   // and a seed
    @location(3) shape: vec4f,   // kind, how torn, where the wing tips are, above or below
}

struct Veil {
    @builtin(position) at: vec4f,
    @location(0) near: vec3f,
    @location(1) @interpolate(flat) middle: vec4f,
    @location(2) @interpolate(flat) back: vec4f,
    @location(3) @interpolate(flat) right: vec4f,
    @location(4) @interpolate(flat) shape: vec4f,
}

@group(1) @binding(0) var depths: texture_depth_multisampled_2d;

struct Box { low: vec3f, high: vec3f }

fn room(shape: vec4f) -> Box {
    if shape.x < 0.5 { return Box(vec3f(-0.74, -0.74, -0.42), vec3f(0.74, 0.74, 0.80)); }
    let low = select(-0.42, -0.06, shape.w > 0.);
    return Box(vec3f(-1.04, low, shape.z - 1.15), vec3f(1.04, low + 0.48, shape.z + 1.15));
}

@vertex fn hang(@builtin(vertex_index) i: u32, fog: Fog) -> Veil {
    // A box as one strip of triangles.
    let corner = vec3f(f32((0x287au >> i) & 1u), f32((0x02afu >> i) & 1u), f32((0x31e3u >> i) & 1u));
    let box = room(fog.shape);
    let p = mix(box.low, box.high, corner) * fog.at.w;
    let up = cross(fog.back.xyz, fog.right.xyz);
    var out: Veil;
    out.middle = vec4f(fog.at.xyz - s.eye.xyz, fog.at.w);
    out.near = out.middle.xyz + fog.right.xyz * p.x + up * p.y + fog.back.xyz * p.z;
    out.at = s.view * vec4f(out.near, 1.);
    out.back = fog.back;
    out.right = fog.right;
    out.shape = fog.shape;
    return out;
}

// One cone that opens backwards and ends all at once, as deep as the shock that stops it.
fn cone(r: f32, z: f32, from_: f32, to: f32, wide: f32, torn: f32) -> f32 {
    let k = (z - from_) / (to - from_);
    if k <= 0. || k >= 1.08 { return 0.; }
    let rim = wide * pow(max(k, 1e-5), 0.62);
    let part = r / rim;
    // Thin in the middle, more so once torn.
    let shell = smoothstep(1., 0.90, part) * mix(mix(0.035, 0.0, torn), 1., pow(max(smoothstep(0.42 + 0.2 * torn, 0.95, part), 1e-5), 1.6));
    return shell * smoothstep(0.02, 0.30, k) * (1. - smoothstep(0.86, 1.08, k)) * (0.25 + 0.75 * k * k);
}

fn collar(q: vec3f, thick: f32, torn: f32, seed: f32, lumps: f32) -> f32 {
    let r = length(q.xy);
    let whole_ = cone(r, q.z, -0.38, 0.20, 0.64, torn) + 0.6 * cone(r, q.z, 0.26, 0.66, 0.36, torn);
    if whole_ <= 0.004 { return 0.; }
    // Streaks along the way the air goes, and `lumps` in them.
    let around = q.xy / max(r, 0.02);
    let streaks = puff(vec3f(around * 0.62 + seed, q.z * 0.14 - s.eye.w * 0.9));
    let holes = 0.58 - 0.24 * thick * (1. - torn) + 0.04 * torn;
    return whole_ * smoothstep(holes - 0.13, holes + 0.24, streaks * 0.6 + lumps * 0.4) * thick;
}

// Where the pressure over the wings is low enough, without the turbulence in it. Thickest over the
// roots, where vortices keep it going, and at first right behind the front edge.
fn low_air(q: vec3f, thick: f32, tips: f32, side: f32) -> vec2f {
    let out_there = abs(q.x);
    // Behind the front edge of the wings, which are swept.
    let k = q.z - (tips - 0.28 - (1. - out_there) * 0.72);
    if k <= 0. { return vec2f(0.); }
    let y = q.y * side;
    let root = 1. - smoothstep(0.10, 0.46, out_there);
    let high = (0.05 + 0.17 * smoothstep(0., 0.55, k)) * thick + root * thick * 0.13 * smoothstep(0.05, 0.5, k) + 0.012;
    let lies = smoothstep(-0.05, 0.01, y) * (1. - smoothstep(high * 0.45, high, y));
    // The air recovers behind the wing, later in harder turns.
    let lasts = exp(-max(k - 0.16, 0.) * (mix(5.2, 1.9, thick) + out_there * 1.1));
    let tip = 1. - smoothstep(0.86, 1.02, out_there);
    return vec2f(lies * smoothstep(0., 0.05, k) * lasts * tip * (0.74 + root * 0.26), k);
}

fn sheet(q: vec3f, thick: f32, tips: f32, side: f32, seed: f32, lumps: f32) -> f32 {
    let low = low_air(q, thick, tips, side);
    if low.x <= 0.004 { return 0.; }
    // Streaks near the front edge, which break up into eddies on their way back.
    let t = s.eye.w;
    let streaks = puff(vec3f(q.x * 1.5 + seed, q.y * 0.7, q.z * 0.20 - t * 1.6));
    let eddies = puff(vec3f(q.x * 2.3 - seed, q.y * 2.7, q.z * 1.25 - t * 6.3));
    let noise = mix(streaks * 0.75 + lumps * 0.25, eddies * 0.62 + lumps * 0.38, smoothstep(0.05, 0.55, low.y));
    let holes = 0.62 - 0.27 * thick;
    return low.x * smoothstep(holes - 0.12, holes + 0.17, noise) * thick;
}

@fragment fn veil(in: Veil, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    if front { discard; }
    let d = normalize(in.near);
    let size = in.middle.w;
    let right = in.right.xyz;
    let back = in.back.xyz;
    let up = cross(back, right);
    let eye = -vec3f(dot(in.middle.xyz, right), dot(in.middle.xyz, up), dot(in.middle.xyz, back)) / size;
    var way = vec3f(dot(d, right), dot(d, up), dot(d, back)) / size;
    way = select(way, vec3f(1e-6), abs(way) < vec3f(1e-6));
    let box = room(in.shape);
    let a = (box.low - eye) / way;
    let b = (box.high - eye) / way;
    let enter = min(a, b);
    let leave = max(a, b);
    let start = max(max(enter.x, max(enter.y, enter.z)), 0.4);
    var end = min(leave.x, min(leave.y, leave.z));
    let depth = textureLoad(depths, vec2i(in.at.xy), 0);
    if depth > 0. { end = min(end, s.forward.w / depth / max(dot(d, s.forward.xyz), 0.05)); }
    if start >= end { discard; }
    // Once for each pixel, halfway through the box.
    let half_way = eye + way * (start + min(leave.x, min(leave.y, leave.z))) * 0.5;
    let lumps = puff(half_way * 0.8 + in.right.w * 1.7 - vec3f(0., 0., s.eye.w * 2.3));
    // The end of a collar is thinner than the sheets.
    let steps = select(10., 15., in.shape.x < 0.5);
    let long = (end - start) / steps;
    let shift = hash2(floor(in.at.xy) + fract(s.eye.w * 7.13) * 531.).x;
    let sun = vec3f(dot(s.sun.xyz, right), dot(s.sun.xyz, up), dot(s.sun.xyz, back));
    var light = 0.;
    var sky_light = 0.;
    var through = 1.;
    for (var i = 0.; i < steps && through > 0.03; i += 1.) {
        let far = start + (i + shift) * long;
        let q = eye + way * far;
        var dense = 0.;
        var lit = 1.;
        if in.shape.x < 0.5 {
            dense = collar(q, in.back.w, in.shape.y, in.right.w, lumps);
            lit = dot(vec3f(q.xy / max(length(q.xy), 0.02), -0.25), sun) * 0.42 + 0.58;
        } else {
            dense = sheet(q, in.back.w, in.shape.z, in.shape.w, in.right.w, lumps);
            // Its own shade: how much of it is on the way to the sun.
            if dense > 0. {
                let above = low_air(q + sun * 0.07, in.back.w, in.shape.z, in.shape.w).x + low_air(q + sun * 0.19, in.back.w, in.shape.z, in.shape.w).x * 1.6;
                lit = 0.24 + 0.76 * exp(-above * in.back.w * 0.95);
            }
        }
        if dense <= 0. { continue; }
        // Never a wall in front of who flies through it.
        let kept = exp(-dense * long * 1.1 * smoothstep(0.5, 7., far));
        light += through * (1. - kept) * lit;
        sky_light += through * (1. - kept) * (0.55 + 0.45 * lit);
        through *= kept;
    }
    let solid = 1. - through;
    if solid <= 0.003 { discard; }
    let far = max(length(in.middle.xyz), 1e-4);
    let thin = 1. - air(in.middle.xyz / far, far);
    // Drops of water throw light ahead: bright against the sun.
    let turned = max(dot(d, s.sun.xyz), 1e-5);
    let ahead = 0.46 + (0.7 * pow(turned, 4.) + 1.6 * pow(turned, 24.)) * (1. - 0.65 * solid);
    let c = s.sunlight.rgb * light * ahead * cloud_shadow(in.middle.xyz + s.eye.xyz) + (vec3f(0.36, 0.44, 0.56) * s.dim.rgb + BOLT * s.core.w) * sky_light;
    let clear = clear_view(in.middle.xyz);
    return vec4f(mix(sky(vec3f(d.x, max(d.y, 0.03), d.z)) * solid, c, thin) * clear, solid * clear);
}
