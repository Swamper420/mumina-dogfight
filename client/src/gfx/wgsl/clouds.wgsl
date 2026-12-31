@group(1) @binding(0) var depths: texture_depth_multisampled_2d;

@vertex fn everywhere(@builtin(vertex_index) i: u32) -> Full { return whole(i, 0.); }

fn beam_phase(c: f32) -> f32 {
    let ahead = 0.62;
    let back = -0.22;
    let a = (1. - ahead * ahead) / pow(1. + ahead * ahead - 2. * ahead * c, 1.5);
    let b = (1. - back * back) / pow(1. + back * back - 2. * back * c, 1.5);
    return mix(b, a, 0.55) * 0.55 + 0.35;
}

@fragment fn march(in: Full) -> @location(0) vec4f {
    let d = ray(in.uv);
    let pixel = vec2i(in.uv * s.size.xy);
    let depth = textureLoad(depths, pixel, 0);
    var end = 25000.;
    if depth > 0. { end = min(end, s.forward.w / depth / max(dot(d, s.forward.xyz), 0.05)); }
    var start = 0.;
    let y = select(d.y, 0.0005, abs(d.y) < 0.0005);
    let a = (CLOUD_LOW - s.eye.y) / y;
    let b = (CLOUD_HIGH - s.eye.y) / y;
    start = max(min(a, b), 0.);
    end = min(end, max(a, b));
    if start >= end || s.quality.x < 1. { return vec4f(0., 0., 0., 1.); }

    // Every pixel of 4 by 4 starts elsewhere, and `melt` takes the mean of just as many.
    var order = array(0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
    let grain = (order[(u32(in.at.x) & 3u) + (u32(in.at.y) & 3u) * 4u] + 0.5) / 16.;
    // Short strides at first, evenly longer ones later: all pixels stay in step.
    let long = end - start;
    let steps = clamp(long / 130., 10., s.quality.x);
    let phase = beam_phase(dot(d, s.sun.xyz));
    var light = vec3f(0.);
    var through = 1.;
    var mean = 0.;
    var weight = 0.;
    for (var i = 0.; i < steps && through > 0.04; i += 1.) {
        let k = (i + grain) / steps;
        let far = start + long * k * k;
        let step_ = 2. * long * k / steps;
        let p = s.eye.xyz + d * far;
        let cover = cloud_cover(p.xz);
        let dense = cloud(p, cover, far < 9000.);
        if dense > 0.002 {
            // Towards the sun.
            var shade = 0.;
            for (var k = 1; k <= 3; k++) {
                let q = p + s.sun.xyz * f32(k * k) * 52.;
                shade += cloud(q, cover, false) * f32(k) * 1.7;
            }
            let h = (p.y - CLOUD_LOW) / (CLOUD_HIGH - CLOUD_LOW);
            let lit = exp(-shade * 1.15) * 0.85 + exp(-shade * 0.28) * 0.22;
            let powder = 1. - exp(-dense * 5. - 0.35);
            let c = s.sunlight.rgb * lit * phase * powder * 0.78 + mix(vec3f(0.22, 0.26, 0.34), vec3f(0.46, 0.55, 0.70), h) * 0.72 * s.dim.rgb + BOLT * s.core.w * (0.5 + h);
            let kept = exp(-dense * step_ * 0.0125);
            let took = through * (1. - kept);
            light += c * took;
            mean += far * took;
            weight += took;
            through *= kept;
        }
    }
    if weight <= 0. { return vec4f(0., 0., 0., 1.); }
    let away = mean / weight;
    let fade = (1. - through) * (1. - smoothstep(13000., 24000., away));
    let c = haze(light / weight, d, away);
    return vec4f(c * fade, 1. - fade);
}

@group(1) @binding(1) var small: texture_2d<f32>;

fn distance_at(q: vec2i, size: vec2f) -> f32 {
    return 1. / max(textureLoad(depths, vec2i((vec2f(q) + 0.5) / size * s.size.xy), 0), 1e-6);
}

// Melt the grain of the march. Only pixels that saw the same distance count.
@fragment fn melt(in: Full) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(small));
    let base = vec2i(in.at.xy);
    let near = distance_at(base, size);
    var sum = vec4f(0.);
    var total = 0.;
    for (var i = 0; i < 16; i++) {
        let o = vec2i(i & 3, i >> 2u) - 1;
        let q = clamp(base + o, vec2i(0), vec2i(size) - 1);
        let there = distance_at(q, size);
        let w = 1. / (0.02 + abs(there - near) / min(there, near)) + 1e-5;
        sum += textureLoad(small, q, 0) * w;
        total += w;
    }
    return sum / total;
}

// Lay them over the full picture, again only from pixels at the same distance.
@fragment fn lay(in: Full) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(small));
    // Melting moved everything by half a pixel.
    let at = in.uv * size - 1.;
    let base = vec2i(floor(at));
    let f = at - floor(at);
    let near = 1. / max(textureLoad(depths, vec2i(in.at.xy), 0), 1e-6);
    var sum = vec4f(0.);
    var total = 0.;
    for (var i = 0; i < 4; i++) {
        let o = vec2i(i & 1, i >> 1u);
        let q = clamp(base + o, vec2i(0), vec2i(size) - 1);
        let there = distance_at(q, size);
        let apart = abs(vec2f(o) - f);
        let w = (1. - apart.x) * (1. - apart.y) / (0.02 + abs(there - near) / min(there, near)) + 1e-5;
        sum += textureLoad(small, q, 0) * w;
        total += w;
    }
    let c = sum / total;
    if c.a > 0.998 { discard; }
    return c;
}
