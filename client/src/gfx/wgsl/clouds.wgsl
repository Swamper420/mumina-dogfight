@group(1) @binding(0) var depths: texture_depth_multisampled_2d;

@vertex fn everywhere(@builtin(vertex_index) i: u32) -> Full { return whole(i, 0.); }

// Which way a droplet throws light. Each time it is scattered again it forgets more of where it
// came from, so `keeps` gets smaller.
fn beam_phase(c: f32, keeps: f32) -> f32 {
    let ahead = 0.74 * keeps;
    let back = -0.25 * keeps;
    let a = (1. - ahead * ahead) / pow(1. + ahead * ahead - 2. * ahead * c, 1.5);
    let b = (1. - back * back) / pow(1. + back * back - 2. * back * c, 1.5);
    return mix(b, a, 0.6);
}

// Every pixel of 4 by 4 starts elsewhere, and `melt` takes the mean of just as many.
fn order(at: vec2f) -> f32 {
    var order = array(0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
    return (order[(u32(at.x) & 3u) + (u32(at.y) & 3u) * 4u] + 0.5) / 16.;
}

// Half the height of the picture one metre ahead, and half its width.
fn lens() -> vec2f {
    let tall = tan(s.lens.w * s.size.y * 0.5);
    return vec2f(tall * s.size.x / s.size.y, tall);
}

// Where the thing in this pixel is: right, up, and ahead of the eye. Nothing is very far away.
fn place(pixel: vec2i, wide: vec2f) -> vec3f {
    let at = clamp(pixel, vec2i(0), vec2i(s.size.xy) - 1);
    let deep = s.forward.w / max(textureLoad(depths, at, 0), 1e-6);
    let uv = (vec2f(at) + 0.5) / s.size.xy * 2. - 1.;
    return vec3f(uv * vec2f(1., -1.) * wide * deep, deep);
}

// How much of the open sky reaches this pixel past what stands around it: ground truth ambient
// occlusion after Jimenez and others. Looks for the horizon to both sides of two slices.
fn openness(pixel: vec2i, grain: f32) -> f32 {
    let wide = lens();
    let p = place(pixel, wide);
    if p.z > 9000. { return 1.; }
    // The flattest of the neighbours tell which way the surface faces.
    let left = p - place(pixel - vec2i(1, 0), wide);
    let right = place(pixel + vec2i(1, 0), wide) - p;
    let below = p - place(pixel + vec2i(0, 1), wide);
    let above = place(pixel - vec2i(0, 1), wide) - p;
    let across = select(right, left, abs(left.z) < abs(right.z));
    let up = select(above, below, abs(below.z) < abs(above.z));
    let v = -normalize(p);
    var n = normalize(cross(up, across));
    if dot(n, v) < 0. { n = -n; }

    // About as wide on the screen everywhere: rivets close by, whole valleys far away.
    let reach = 0.35 + p.z * 0.045;
    let pixels = reach / p.z / wide.y * s.size.y * 0.5;
    var sum = 0.;
    for (var i = 0; i < 2; i++) {
        let turn = (f32(i) + grain) * PI * 0.5;
        let way = vec2f(cos(turn), sin(turn));
        let along = vec3f(way.x, way.y, 0.);
        let flat_way = along - v * dot(along, v);
        let axis = normalize(cross(along, v));
        let onto = n - axis * dot(n, axis);
        let long = max(length(onto), 1e-4);
        let lean = sign(dot(flat_way, onto)) * acos(clamp(dot(onto, v) / long, -1., 1.));
        var horizon = vec2f(-1.);
        for (var k = 0; k < 3; k++) {
            let step_ = (f32(k) + fract(grain * 7.3 + f32(i) * 0.5)) / 3.;
            let shift = way * vec2f(1., -1.) * (step_ * step_ * pixels + 1.5);
            for (var side = 0; side < 2; side++) {
                let to = place(pixel + vec2i(round(select(shift, -shift, side == 1))), wide) - p;
                let far2 = dot(to, to);
                // What is much closer to the eye is another thing in front.
                let high = mix(dot(to, v) * inverseSqrt(max(far2, 1e-8)), -1., clamp(far2 / (reach * reach), 0., 1.));
                horizon[side] = max(horizon[side], high);
            }
        }
        // From the slice to an angle, and from two angles to the share of light.
        let a = lean + max(-acos(clamp(horizon.y, -1., 1.)) - lean, -PI * 0.5);
        let b = lean + min(acos(clamp(horizon.x, -1., 1.)) - lean, PI * 0.5);
        sum += long * 0.25 * (2. * cos(lean) + 2. * (a + b) * sin(lean) - cos(2. * a - lean) - cos(2. * b - lean));
    }
    let open = clamp(sum * 0.5, 0., 1.);
    return mix(open, 1., smoothstep(4000., 9000., p.z));
}

struct Half {
    @location(0) cloud: vec4f,
    @location(1) open: vec4f,
}

// Clouds, and how open to the sky everything is, both for one of four pixels.
@fragment fn march(in: Full) -> Half {
    let pixel = vec2i(in.uv * s.size.xy);
    let depth = textureLoad(depths, pixel, 0);
    let grain = order(in.at.xy);
    var open = 1.;
    if s.flags.w > 0.5 && depth > 0. { open = openness(pixel, grain); }
    var seen = clouds(in.uv, depth, grain);
    if s.flags.w > 0.5 && seen.a > 0.05 {
        let d = ray(in.uv);
        let end = s.forward.w / max(depth, 1e-6) / max(dot(d, s.forward.xyz), 0.05);
        seen.a *= rays(d, end, grain);
    }
    let low = mist(in.uv, depth, grain);
    if s.eye.y < CLOUD_LOW + 300. {
        seen = vec4f(low.rgb + seen.rgb * low.a, seen.a * low.a);
    } else {
        seen = vec4f(seen.rgb + low.rgb * seen.a, seen.a * low.a);
    }
    return Half(seen, vec4f(open));
}

// Mist in the valleys: walk through it, and at each stop see how much sun gets there past hills,
// trees and the mist above. The colour it adds, and how much of what is behind shows.
fn mist(uv: vec2f, depth: f32, grain: f32) -> vec4f {
    let none = vec4f(0., 0., 0., 1.);
    if s.mist.x <= 0. { return none; }
    let d = ray(uv);
    var stop = 30000.;
    if depth > 0. { stop = min(stop, s.forward.w / depth / max(dot(d, s.forward.xyz), 0.05)); }
    var start = 0.;
    let high = s.drift.w;
    if d.y < 0. {
        // It only lies near the ground, so there is nothing to see long before the ray gets there.
        let roof = min(high, max(s.eye.y + d.y * stop, 0.) + 130.);
        start = max((roof - s.eye.y) / d.y, 0.);
    } else {
        if s.eye.y > high { return none; }
        stop = min(stop, (high - s.eye.y) / max(d.y, 1e-4));
    }
    stop = min(stop, start + 7000.);
    if start >= stop || start > 15000. { return none; }

    let long = stop - start;
    // Close to the eye strides are shorter.
    let close = 1. - smoothstep(0., 800., start);
    let steps = s.sight.y;
    let turned = dot(d, s.sun.xyz);
    let phase = 0.13 + beam_phase(turned, 0.45) * 0.17 + beam_phase(turned, 1.) * 0.035;
    let above = sky_ambient(vec3f(0., 1., 0.)) * 0.95;
    let lean = s.mist.x * 0.32 / max(s.sun.y, 0.1);
    var light = vec3f(0.);
    var through = 1.;
    var mean = 0.;
    for (var i = 0.; i < steps && through > 0.02; i += 1.) {
        let k = (i + grain) / steps;
        let far = start + long * mix(k, k * k, close);
        let stride = long * mix(1., 2. * k, close) / steps;
        let near = d * far;
        let p = s.eye.xyz + near;
        let bit = mist_at(p, far < 5000.);
        if bit.thick < 0.004 { continue; }
        let kept = exp(-bit.thick * s.mist.x * stride);
        let took = through * (1. - kept);
        var sun = textureSampleLevel(daylight, once, on_land(p.xz), 0.).r * exp(-bit.under * lean);
        if far < 1700. && sun > 0.02 { sun *= thin_shadow(near); }
        var c = s.sunlight.rgb * sun * phase + above * (0.55 + 0.45 * exp(-bit.under * 0.02));
        // True volumetric fog scattering from local lamps (missiles, explosions, fires, afterburners, portals)
        // using forward Henyey-Greenstein phase so lights cast glowing volumetric halos in mist/storms.
        for (var l = 0; l < i32(s.extra.y); l++) {
            let lamp = s.lamps[l * 2];
            let to_l = lamp.xyz - near;
            let dist2 = dot(to_l, to_l);
            let reach = lamp.w * 1.8;
            if dist2 >= reach * reach { continue; }
            let ld = to_l / max(sqrt(dist2), 0.1);
            let hg = 0.30 + 0.70 * beam_phase(dot(d, ld), 0.55);
            let att = (1. - dist2 / (reach * reach));
            c += s.lamps[l * 2 + 1].rgb * att * att * hg * 2.4 / (1. + dist2 * 0.00035);
        }
        light += c * took;
        mean += far * took;
        through *= kept;
    }
    let all = 1. - through;
    if all < 0.003 { return none; }
    let away = mean / all;
    let fade = 1. - smoothstep(10000., 15000., away);
    return vec4f(haze(light / all, d, away) * all * fade, 1. - all * fade);
}

// Shade of trees, houses and planes in the air, from one look.
fn thin_shadow(near: vec3f) -> f32 {
    let q = s.wide * vec4f(near, 1.);
    if max(abs(q.x), abs(q.y)) > 0.97 || q.z >= 1. { return 1.; }
    return textureSampleCompareLevel(wide_shadows, compares, q.xy * vec2f(0.5, -0.5) + 0.5, q.z - 0.0006);
}

// Hazy air in the shade of clouds is darker: rays of sun between them. How much light is left.
fn rays(d: vec3f, end: f32, grain: f32) -> f32 {
    let far = min(end, 14000.);
    if far < 600. || s.eye.y > CLOUD_LOW { return 1.; }
    var shade = 0.;
    var all = 0.;
    for (var i = 0; i < 6; i++) {
        let k = (f32(i) + grain) / 6.;
        let t = far * k;
        let p = s.eye.xyz + d * t;
        if p.y > CLOUD_LOW { break; }
        // There is less and less haze higher up.
        let thick = exp(-max(p.y, 0.) / 1500.);
        shade += (1. - cloud_shadow(p)) * thick;
        all += thick;
    }
    // Most of what haze throws at the eye comes from the direction of the sun.
    let ahead = 0.45 + 0.55 * pow(max(dot(d, s.sun.xyz), 0.), 2.);
    return 1. - shade / max(all, 0.01) * min(air(d, far) * 1.7, 0.85) * ahead * (1. - s.sun.w * 0.6);
}

fn clouds(uv: vec2f, depth: f32, grain: f32) -> vec4f {
    let d = ray(uv);
    var end = 25000.;
    if depth > 0. { end = min(end, s.forward.w / depth / max(dot(d, s.forward.xyz), 0.05)); }
    var start = 0.;
    let y = select(d.y, 0.0005, abs(d.y) < 0.0005);
    let a = (CLOUD_LOW - s.eye.y) / y;
    let b = (CLOUD_HIGH - s.eye.y) / y;
    start = max(min(a, b), 0.);
    end = min(end, max(a, b));
    if start >= end || s.quality.x < 1. { return vec4f(0., 0., 0., 1.); }

    // Short strides at first, evenly longer ones later: all pixels stay in step.
    let long = end - start;
    let steps = clamp(long / 130., 10., s.quality.x);
    // Light that was scattered once, a few times and often, after Wrenninge and others.
    let turned = dot(d, s.sun.xyz);
    let phase = vec3f(beam_phase(turned, 1.), beam_phase(turned, 0.55), beam_phase(turned, 0.2)) * vec3f(0.62, 0.42, 0.34);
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
            let lit = dot(exp(-shade * vec3f(1.25, 0.42, 0.13)), phase);
            // Edges are darker away from the sun, where little light has turned around yet.
            let powder = mix(1. - exp(-dense * 6. - 0.3), 1., max(turned, 0.));
            let c = s.sunlight.rgb * lit * powder + mix(vec3f(0.20, 0.25, 0.34), vec3f(0.48, 0.57, 0.72), h) * 0.72 * s.dim.rgb + BOLT * s.core.w * (0.5 + h) + select(vec3f(0.), lamplight_omni(d * far) * 1.4, s.extra.y > 0. && far < 8000.);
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
@group(1) @binding(2) var opens: texture_2d<f32>;

fn distance_at(q: vec2i, size: vec2f) -> f32 {
    return 1. / max(textureLoad(depths, vec2i((vec2f(q) + 0.5) / size * s.size.xy), 0), 1e-6);
}

// Melt the grain of the march. Only pixels that saw the same distance count. What lies behind the
// clouds is shaded where it isn't open to the sky, so both end up in how much gets through.
@fragment fn melt(in: Full) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(small));
    let base = vec2i(in.at.xy);
    // Four soft looks see all of the sixteen. Most of the time there is nothing to melt.
    let t = 1. / size;
    let uv = in.at.xy * t;
    var least = vec2f(1.);
    for (var i = 0; i < 4; i++) {
        let at = uv + (vec2f(f32(i & 1), f32(i >> 1u)) * 2. - 0.5) * t;
        least = min(least, vec2f(textureSampleLevel(small, once, at, 0.).a, textureSampleLevel(opens, once, at, 0.).r));
    }
    if min(least.x, least.y) > 0.996 { return vec4f(0., 0., 0., 1.); }
    let near = distance_at(base, size);
    var sum = vec4f(0.);
    var total = 0.;
    for (var i = 0; i < 16; i++) {
        let o = vec2i(i & 3, i >> 2u) - 1;
        let q = clamp(base + o, vec2i(0), vec2i(size) - 1);
        let there = distance_at(q, size);
        let w = 1. / (0.02 + abs(there - near) / min(there, near)) + 1e-5;
        let open = textureLoad(opens, q, 0).r;
        sum += textureLoad(small, q, 0) * vec4f(1., 1., 1., mix(1., open, 0.65)) * w;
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
    var c = sum / total;
    // Screen-space contact shadows: short 5-step depth raymarch toward the sun for crisp crease shading.
    let raw_d = textureLoad(depths, vec2i(in.at.xy), 0);
    if raw_d > 0.0015 && s.flags.w > 0.5 && s.sun.y > 0.06 {
        let dist_m = s.forward.w / raw_d;
        if dist_m < 320. {
            let d_ray = ray(in.uv);
            let world_p = d_ray * (dist_m / max(dot(d_ray, s.forward.xyz), 0.1));
            var occ = 0.;
            for (var k = 1; k <= 5; k++) {
                let sample_p = world_p + s.sun.xyz * (f32(k) * 0.42 * (0.4 + dist_m * 0.012));
                let proj = s.view * vec4f(sample_p, 1.);
                if proj.w <= 0.1 { break; }
                let ndc = proj.xyz / proj.w;
                let suv = ndc.xy * vec2f(0.5, -0.5) + 0.5;
                if suv.x <= 0. || suv.x >= 1. || suv.y <= 0. || suv.y >= 1. { break; }
                let sd = textureLoad(depths, vec2i(suv * s.size.xy), 0);
                if sd > ndc.z + 0.00015 && (s.forward.w / max(ndc.z, 1e-5) - s.forward.w / max(sd, 1e-5)) < 4.5 {
                    occ = 1.;
                    break;
                }
            }
            c.a *= 1. - occ * 0.34 * smoothstep(320., 40., dist_m);
        }
    }
    if c.a > 0.998 { discard; }
    return c;
}
