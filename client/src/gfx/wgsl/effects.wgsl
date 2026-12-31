@group(1) @binding(0) var depths: texture_depth_multisampled_2d;

// Metres of air between something and what is behind it.
fn room_behind(at: vec4f) -> f32 {
    let depth = textureLoad(depths, vec2i(at.xy), 0);
    return s.forward.w / max(depth, 1e-6) - s.forward.w / max(at.z, 1e-6);
}

struct Dot {
    @location(0) at: vec3f,
    @location(1) size: f32,
    @location(2) color: vec4f,   // premultiplied; no alpha adds light
    @location(3) more: vec4f,    // turn, seed, kind, age
}

struct Sprite {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) color: vec4f,
    @location(2) @interpolate(flat) more: vec4f,
    @location(3) near: vec3f,
    @location(4) @interpolate(flat) light: vec4f,
    @location(5) @interpolate(flat) lamp: vec3f,
    @location(6) @interpolate(flat) size: f32,
}

@vertex fn sprite(@builtin(vertex_index) i: u32, dot_: Dot) -> Sprite {
    let corner = vec2f(f32(i & 1u), f32(i >> 1u)) * 2. - 1.;
    let near = dot_.at - s.eye.xyz;
    let d = normalize(near);
    let right = normalize(cross(d, vec3f(0., 1., 0.001)));
    let up = cross(right, d);
    let c = cos(dot_.more.x);
    let z = sin(dot_.more.x);
    let turned = vec2f(corner.x * c - corner.y * z, corner.x * z + corner.y * c);
    var out: Sprite;
    out.near = near + (right * turned.x + up * turned.y) * dot_.size;
    out.at = s.view * vec4f(out.near, 1.);
    out.uv = corner;
    out.color = dot_.color;
    out.more = dot_.more;
    out.size = dot_.size;
    if dot_.more.z == 4. {
        // Shows only inside of clouds, and becomes nothing elsewhere.
        out.color.a *= smoothstep(0.05, 0.6, cloud(dot_.at, cloud_cover(dot_.at.xz), true));
        if out.color.a < 0.01 { out.at = vec4f(0., 0., -1., 1.); }
    }
    // The sun as this sprite sees it.
    let sun = vec2f(dot(s.sun.xyz, right), dot(s.sun.xyz, up));
    out.light = vec4f(sun.x * c + sun.y * z, sun.y * c - sun.x * z, -dot(s.sun.xyz, d), cloud_shadow(dot_.at));
    out.lamp = lamplight(near, -d);
    return out;
}

@fragment fn cloudlet(in: Sprite) -> @location(0) vec4f {
    let r = length(in.uv);
    if r >= 1. { discard; }
    let kind = i32(in.more.z);
    let far = length(in.near);
    let thin = 1. - air(in.near / far, far);
    // Never cut the view of who flies through it.
    let close = smoothstep(1.5, 9., far);
    if kind == 0 || kind == 4 {
        // Smoke: a ball with holes.
        let hole = puff(vec3f(in.uv * 0.21, in.more.y) + in.more.y * 7.);
        let detail = puff(vec3f(in.uv * 0.63 + in.more.y, in.more.w * 0.12));
        let body = smoothstep(0., 0.55, (1. - r) * 1.1 + (hole + detail * 0.5 - 0.95) * 0.95);
        let n = vec3f(in.uv + (detail - 0.5) * 0.7, sqrt(max(1. - r * r, 0.)));
        let sun = (dot(normalize(n), in.light.xyz) * 0.5 + 0.5) * in.light.w;
        // Melts into the ground instead of being cut off by it.
        let a = in.color.a * body * close * clamp(room_behind(in.at) / (0.25 + in.size * 0.55), 0., 1.);
        let d = in.near / far;
        // Steam and thin smoke shine when the sun is behind them.
        let ahead = pow(max(dot(d, s.sun.xyz), 0.), 6.) * (1. - body * 0.7) * 0.9;
        let c = in.color.rgb * (s.sunlight.rgb * (sun * 0.62 + ahead * in.light.w) + vec3f(0.30, 0.36, 0.46) * s.dim.rgb + BOLT * s.core.w + in.lamp);
        return vec4f(mix(sky(vec3f(d.x, max(d.y, 0.03), d.z)), c, thin) * a, a);
    }
    if kind == 1 {
        // Fire that turns into smoke.
        let age = in.more.w;
        let a = puff(vec3f(in.uv * 0.26, age * 0.16) + in.more.y * 5.);
        let b = puff(vec3f(in.uv * 0.8, age * 0.35) - in.more.y * 3.);
        let body = smoothstep(0.05, 0.6, (1. - r) * 1.25 + (a + b * 0.55 - 0.95) * 1.1);
        let heat = clamp(body * 1.5 - age * 1.75 + (b - 0.4) * 0.8, 0., 1.);
        let fire = mix(vec3f(2.2, 0.32, 0.03), vec3f(15., 7.6, 2.6), heat * heat) * smoothstep(0., 0.25, heat);
        let alpha = body * (1. - smoothstep(0.55, 1., age)) * close * clamp(room_behind(in.at) / (0.25 + in.size * 0.4), 0., 1.);
        let soot = vec3f(0.085, 0.078, 0.072) * (s.sunlight.rgb * 0.45 * in.light.w + 0.5 * s.dim.rgb);
        return vec4f((mix(soot, fire, smoothstep(0., 0.18, heat)) * thin + 0.25 * (1. - thin)) * alpha * in.color.a, alpha * in.color.a);
    }
    if kind == 2 {
        // A ring that spreads.
        let ring = smoothstep(0.62, 0.90, r) * (1. - smoothstep(0.92, 1., r));
        return vec4f(in.color.rgb * ring * thin, 0.);
    }
    // Glow.
    let glow = pow(1. - r, 2.4) + 0.65 * pow(max(1. - r * 3.2, 0.), 1.5);
    return vec4f(in.color.rgb * glow * thin * close, 0.);
}

struct Beam {
    @location(0) a: vec4f,        // and half the width there
    @location(1) b: vec4f,
    @location(2) color_a: vec4f,
    @location(3) color_b: vec4f,
    @location(4) more: vec4f,     // kind, seed
}

struct Streak {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) near: vec3f,
    @location(3) @interpolate(flat) more: vec4f,
}

@vertex fn beam(@builtin(vertex_index) i: u32, beam_: Beam) -> Streak {
    let end = f32(i >> 1u);
    let side = f32(i & 1u) * 2. - 1.;
    let a = beam_.a.xyz - s.eye.xyz;
    let b = beam_.b.xyz - s.eye.xyz;
    let at = mix(a, b, end);
    let along = normalize(b - a + vec3f(0., 0., 1e-5));
    let out_ = normalize(cross(along, normalize(at)) + vec3f(1e-6));
    // Never thinner than a pixel, only fainter.
    let half_width = mix(beam_.a.w, beam_.b.w, end);
    let least = length(at) * s.lens.w * 0.8;
    let width = max(half_width, least);
    var out: Streak;
    out.near = at + out_ * side * width;
    out.at = s.view * vec4f(out.near, 1.);
    out.uv = vec2f(end, side);
    out.color = mix(beam_.color_a, beam_.color_b, end) * min(half_width / least, 1.);
    out.more = beam_.more;
    return out;
}

@fragment fn streak(in: Streak) -> @location(0) vec4f {
    let far = length(in.near);
    let thin = 1. - air(in.near / far, far);
    // Edge samples may lie a little outside.
    let across = min(abs(in.uv.y), 1.);
    let kind = i32(in.more.x);
    if kind == 1 {
        // Afterburner: a bright core with diamonds in a blue veil.
        let along = clamp(in.uv.x, 0., 1.);
        let narrow = across / (1.02 - along * 0.72);
        if narrow >= 1. { discard; }
        let flicker = 0.86 + 0.14 * sin(s.eye.w * 97. + in.more.y);
        let beads = pow(max(cos(along * 25. - 0.6), 0.), 3.) * (1. - along);
        let core = pow(1. - narrow, 1.6);
        let veil = vec3f(0.42, 0.55, 1.9) * pow(1. - narrow, 0.8) * 0.55 * (1. - along);
        let fire = vec3f(9., 4.1, 1.7) * core * pow(1. - along, 1.7);
        let bead = vec3f(10., 7.4, 5.6) * beads * pow(max(1. - narrow * 1.7, 0.), 1.3);
        return vec4f((veil + fire + bead) * flicker * in.color.rgb * thin, 0.);
    }
    if kind == 2 {
        // Vapour: soft, lit by the sun.
        let at = in.near + s.eye.xyz;
        let wisps = puff(at / 31.) * 0.6 + puff(at / 9.) * 0.4;
        let soft = pow(1. - across, 1.3) * smoothstep(0.22, 0.62, wisps + (1. - across) * 0.16);
        let a = in.color.a * soft * smoothstep(3., 16., far);
        return vec4f(weathered(in.color.rgb) * a * thin + sky(in.near / far) * a * (1. - thin), a);
    }
    let soft = pow(1. - across, 1.5);
    return vec4f(in.color.rgb * soft * thin, 0.);
}
