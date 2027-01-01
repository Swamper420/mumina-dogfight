@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var bloom: texture_2d<f32>;
@group(1) @binding(2) var streaks: texture_2d<f32>;
@group(1) @binding(3) var dust: texture_2d<f32>;
@group(1) @binding(4) var pupil: texture_2d<f32>;

@vertex fn everywhere(@builtin(vertex_index) i: u32) -> Full { return whole(i, 0.); }

// One broken pixel must not spread over the whole picture.
fn tap(uv: vec2f) -> vec3f { return clamp(textureSampleLevel(source, once, uv, 0.).rgb, vec3f(0.), vec3f(200.)); }

// Halve the picture. The first time only what is bright stays.
fn halved(uv: vec2f) -> vec3f {
    let t = 1. / vec2f(textureDimensions(source));
    return (tap(uv + t * vec2f(-1., -1.)) + tap(uv + t * vec2f(1., -1.)) + tap(uv + t * vec2f(-1., 1.)) + tap(uv + t)) * 0.17 + tap(uv) * 0.32;
}

fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }

// Soft-knee Karis-weighted prefilter: suppresses firefly shimmer on snow sparkles and ocean glint.
@fragment fn bright(in: Full) -> @location(0) vec4f {
    let t = 1. / vec2f(textureDimensions(source));
    let offsets = array(vec2f(0., 0.), vec2f(-1., -1.), vec2f(1., -1.), vec2f(-1., 1.), vec2f(1., 1.));
    let base_w = array(0.32, 0.17, 0.17, 0.17, 0.17);
    var sum = vec3f(0.);
    var weight = 0.;
    for (var i = 0; i < 5; i++) {
        let s_col = min(tap(in.uv + t * offsets[i]), vec3f(20.));
        let kw = base_w[i] / (1. + luma(s_col));
        sum += s_col * kw;
        weight += kw;
    }
    let c = sum / max(weight, 1e-4);
    let top = max(c.r, max(c.g, c.b));
    let knee = 0.45;
    let soft = clamp(top - 1.25 + knee, 0., 2. * knee);
    let contrib = max(top - 1.25, soft * soft / (4. * knee + 1e-4)) / max(top, 1e-4);
    return vec4f(c * contrib, 1.);
}

@fragment fn down(in: Full) -> @location(0) vec4f { return vec4f(halved(in.uv), 1.); }

@fragment fn up(in: Full) -> @location(0) vec4f {
    let t = 1. / vec2f(textureDimensions(source));
    var c = tap(in.uv) * 0.25;
    c += (tap(in.uv + t * vec2f(1., 0.)) + tap(in.uv - t * vec2f(1., 0.)) + tap(in.uv + t * vec2f(0., 1.)) + tap(in.uv - t * vec2f(0., 1.))) * 0.125;
    c += (tap(in.uv + t) + tap(in.uv - t) + tap(in.uv + t * vec2f(1., -1.)) + tap(in.uv + t * vec2f(-1., 1.))) * 0.0625;
    return vec4f(c, 1.);
}

// The eye gets used to dark valleys and bright snow, but not all the way. One pixel, which keeps
// some of what it was before.
@fragment fn adapt(in: Full) -> @location(0) vec4f {
    var sum = 0.;
    var weight = 0.;
    for (var i = 0; i < 80; i++) {
        let at = (vec2f(f32(i % 10), f32(i / 10)) + 0.5) / vec2f(10., 8.);
        let c = min(tap(at), vec3f(6.));
        // The middle matters most.
        let w = 1.3 - length(at - 0.5);
        sum += log(dot(c, vec3f(0.2126, 0.7152, 0.0722)) + 0.004) * w;
        weight += w;
    }
    // Night has to stay night.
    let usual = 0.20 * dot(s.dim.rgb, vec3f(0.2126, 0.7152, 0.0722));
    let wide = clamp(pow(usual / exp(sum / weight), 0.34), 0.80, 1.42);
    return vec4f(wide, 0., 0., s.sight.x);
}

fn film(x: vec3f) -> vec3f {
    // Stephen Hill's fit of the ACES curve.
    let into = mat3x3f(0.59719, 0.07600, 0.02840, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777);
    let out_ = mat3x3f(1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602);
    let v = into * x;
    let c = (v * (v + 0.0245786) - 0.000090537) / (v * (0.983729 * v + 0.4329510) + 0.238081);
    return clamp(out_ * c, vec3f(0.), vec3f(1.));
}

fn flare(uv: vec2f) -> vec3f {
    if s.lens.z <= 0. { return vec3f(0.); }
    let shape = s.size.z / s.size.w;
    let sun = s.lens.xy;
    var c = vec3f(0.);
    let axis = vec2f(0.5) - sun;
    let spots = array(vec4f(0.45, 0.030, 0.9, 0.5), vec4f(0.8, 0.055, 0.35, 0.8), vec4f(1.25, 0.022, 0.6, 0.3), vec4f(1.6, 0.095, 0.25, 0.55), vec4f(1.95, 0.04, 0.8, 0.9));
    for (var i = 0; i < 5; i++) {
        let spot = spots[i];
        let d = length((uv - sun - axis * spot.x) * vec2f(shape, 1.)) / spot.y;
        let disc = (1. - smoothstep(0.86, 1., d)) * (0.35 + 0.65 * d * d);
        c += mix(vec3f(0.16, 0.42, 1.25), vec3f(0.45, 0.55, 1.), spot.w) * disc * spot.z * 0.075;
    }
    let to = (uv - sun) * vec2f(shape, 1.);
    let r = length(to);
    c += vec3f(1., 0.78, 0.55) * exp(-r * 6.) * 0.20;
    // Blue lines through the sun, a thin one and a soft one, and a ring around it.
    c += vec3f(0.20, 0.48, 1.45) * exp(-abs(to.y) * 210.) * exp(-abs(to.x) * 1.0) * 0.85;
    c += vec3f(0.10, 0.27, 1.0) * exp(-abs(to.y) * 26.) * exp(-abs(to.x) * 1.5) * 0.20;
    c += vec3f(0.08, 0.24, 0.9) * exp(-pow((r - 0.42) * 15., 2.)) * 0.085;
    c += vec3f(0.06, 0.17, 0.62) * exp(-r * 1.9) * 0.16;
    return c * s.lens.z;
}

fn glow(uv: vec2f) -> vec3f { return textureSampleLevel(bloom, once, uv, 0.).rgb; }

fn hash3(p: vec2f) -> vec3f {
    let q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yxz + 33.33);
    return fract((r.xxy + r.yzz) * r.zyx);
}

// Soft lumps, equally strong between the points and on them.
fn lumps(p: vec2f) -> vec3f {
    let i = floor(p);
    let f = p - i;
    let w = vec4f((1. - f.x) * (1. - f.y), f.x * (1. - f.y), (1. - f.x) * f.y, f.x * f.y);
    let sum = hash3(i) * w.x + hash3(i + vec2f(1., 0.)) * w.y + hash3(i + vec2f(0., 1.)) * w.z + hash3(i + 1.) * w.w;
    return (sum - 0.5) / length(w);
}

// Grain of film, from -1 to 1. Mostly grey, with a hint of colour.
fn silver(p: vec2f) -> vec3f {
    // Turned, so that no rows show.
    let fine = lumps(vec2f(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8) * 0.95 + 900.);
    let coarse = lumps(vec2f(p.x * 0.6 + p.y * 0.8, p.y * 0.6 - p.x * 0.8) * 0.36 + 2100.);
    let grains = fine * 0.95 + coarse * 0.5;
    return mix(vec3f(grains.y), grains, 0.28);
}

// Dust, smudges and drops on the glass, seen only against the light. Drawn once. Next to it the
// grain of the film, one speck for each pixel.
@fragment fn dirt(in: Full) -> @location(0) vec4f {
    let uv = in.uv;
    let p = uv * vec2f(s.size.z / s.size.w, 1.);
    var sum = 0.;
    for (var k = 0; k < 3; k++) {
        let q = p * (4.5 + f32(k) * 5.5) + f32(k) * 17.;
        let cell = floor(q);
        for (var i = 0; i < 4; i++) {
            let c = cell + vec2f(f32(i & 1), f32(i >> 1u)) - step(fract(q), vec2f(0.5));
            let r = hash2(c + 3.7);
            let z = hash2(c + 51.9);
            let size = 0.10 + 0.34 * z.x * z.x;
            let d = length(q - c - r) / size;
            sum += (1. - smoothstep(0.80, 1., d)) * (0.25 + 0.75 * smoothstep(0.2, 0.95, d)) * z.y * z.y * 0.55;
        }
    }
    let smear = puff(vec3f(p * vec2f(0.35, 0.8) + p.yx * 0.2, 0.7));
    return vec4f((sum + smoothstep(0.45, 0.85, smear) * 0.38) * 0.4, silver(in.at.xy) * 0.4 + 0.5);
}

// Light from around the sun that gets past planes and mountains.
fn sunbeams(in: Full) -> vec3f {
    if s.extra.z <= 0.01 { return vec3f(0.); }
    let way = (s.lens.xy - in.uv) * 0.85 / 24.;
    var at = in.uv + way * fract(52.9829189 * fract(dot(floor(in.at.xy), vec2f(0.06711056, 0.00583715))));
    var sum = vec3f(0.);
    var weight = 0.075;
    for (var i = 0; i < 24; i++) {
        sum += min(tap(at), vec3f(2.6)) * weight;
        weight *= 0.96;
        at += way;
    }
    return sum * vec3f(1., 0.80, 0.56) * s.extra.z * 0.62;
}

// An anamorphic lens draws every bright light out to the sides, in blue.
@fragment fn streak(in: Full) -> @location(0) vec4f {
    let t = 1. / f32(textureDimensions(source).x);
    var c = vec3f(0.);
    for (var i = -32; i <= 32; i++) {
        // Thinner and thinner, and nothing at all at the ends.
        let end = 1. - abs(f32(i)) / 33.;
        c += max(tap(in.uv + vec2f(f32(i) * t * 2.6, 0.)) - 0.25, vec3f(0.)) * exp(-abs(f32(i)) * 0.085) * end * end;
    }
    return vec4f(dot(min(c, vec3f(60.)), vec3f(0.4)) * vec3f(0.08, 0.30, 1.15) * 0.030 + sunbeams(in), 1.);
}

// The look of a war film: teal shadows, warm lights, hard contrast — tuned for winter snow & night clarity.
fn grade(color: vec3f) -> vec3f {
    let grey = dot(color, vec3f(0.2126, 0.7152, 0.0722));
    var c = mix(vec3f(grey), color, select(0.92, 0.96, winter()));
    let dark = 1. - smoothstep(0., 0.48, grey);
    let light = smoothstep(0.32, 0.95, grey);
    let night = s.zenith.w;
    c *= mix(vec3f(1.), vec3f(0.78, 0.99, 1.14), dark * mix(0.72, 0.42, night));
    let warm_tint = select(vec3f(1.08, 1.005, 0.89), vec3f(1.02, 1.01, 0.99), winter());
    c *= mix(vec3f(1.), warm_tint, light * 0.78);
    c += vec3f(0.0004, 0.0030, 0.0048) * dark;
    let curve = c * c * (3. - 2. * c);
    return mix(c, curve, mix(0.32, 0.18, night));
}

// Which way drops of water on the lens bend the picture, how much light they take, and rim glint.
fn drops(uv: vec2f) -> vec4f {
    let shape = s.size.z / s.size.w;
    var bend = vec2f(0.);
    var dark = 0.;
    var rim = 0.;
    for (var k = 0; k < 2; k++) {
        let q = uv * vec2f(shape, 1.) * (7. + f32(k) * 9.) + f32(k) * 5.3;
        let cell = floor(q);
        let own = hash2(cell + f32(k) * 31.);
        let clock = s.eye.w * (0.35 + 0.5 * own.x) + own.y * 7.;
        let now = hash2(cell + floor(clock) * 3.17 + 0.5);
        if now.x > s.extra.x * 0.34 { continue; }
        // The wind pulls them outwards until they are gone.
        let age = fract(clock);
        let size = (0.12 + 0.26 * now.y * now.y) * (1. - age * age);
        let out_there = normalize(uv - 0.5 + 0.0001) * age * 0.22;
        let to = (fract(q) - 0.5 - (now.yx - 0.5) * 0.3 - out_there) / size;
        let r2 = dot(to, to);
        if r2 >= 1. { continue; }
        let soft = 1. - smoothstep(0.7, 1., r2);
        bend -= to * (0.35 + r2) * size * 0.14 * soft;
        // Lit from above, through the lower rim.
        dark += (r2 * r2 * -to.y * 0.55 + 0.05) * soft;
        rim += smoothstep(0.45, 0.92, r2) * max(to.y, 0.) * soft;
    }
    return vec4f(bend, dark, rim);
}

// Another piece of the film 24 times a second like in the cinema: when each frame has its own, the
// eye sees only their mean, which is nothing. The grains are as large on every screen.
fn grain(at: vec2f) -> vec3f {
    let film = vec2f(textureDimensions(dust));
    let size = max(s.size.w / 1000., 0.8);
    let shift = hash2(vec2f(floor(s.eye.w * 24.) % 1024., 7.));
    return (textureSampleLevel(dust, once, fract(at / size / film + shift), 0.).gba - 0.5) * 2.5;
}

@fragment fn develop(in: Full) -> @location(0) vec4f {
    let flat_out = vec2f(s.size.z / s.size.w, 1.);
    var uv = in.uv;
    var shade = 1.;
    var drop_rim = 0.;
    if s.extra.x > 0.01 {
        let wet = drops(uv);
        uv += wet.xy;
        shade -= wet.z;
        drop_rim = wet.w;
    }
    for (var i = 0; i < 2; i++) {
        let hot = s.heat[i];
        if hot.w <= 0. { continue; }
        let to = (in.uv - hot.xy) * flat_out / hot.z;
        let near = 1. - smoothstep(0.15, 1., length(to));
        if near > 0. {
            let a = puff(vec3f(to * 0.42 + 0.3, s.eye.w * 1.9));
            let b = puff(vec3f(to.yx * 0.47 + 0.8, s.eye.w * 2.3));
            uv += (vec2f(a, b) - 0.5) * near * hot.w;
        }
    }
    for (var i = 0; i < 4; i++) {
        // Air pressed together bends light.
        let blast = s.blasts[i];
        if blast.w <= 0. { continue; }
        let to = (in.uv - blast.xy) * flat_out;
        let r = length(to);
        let x = (r - blast.z) / (0.012 + blast.z * 0.14);
        let ring = exp(-x * x) * blast.w;
        uv -= to / max(r, 0.001) / flat_out * ring;
        shade += ring * 5.;
    }
    let from_middle = in.uv - 0.5;
    let out_there = dot(from_middle, from_middle);
    // Clean, razor-sharp optics in calm cruise; dramatic chromatic split & radial smear under boost, high speed, or shockwaves.
    let stress = 0.28 + 1.15 * s.mood.z + 1.0 * s.mood.y + 2.8 * s.mood.w;
    let split = from_middle * (0.0012 + 0.030 * out_there) * stress;
    let smear = from_middle * 0.085 * s.mood.z * smoothstep(0.1, 0.7, sqrt(out_there));
    let apart = length((split * 2. + smear) * s.size.zw);
    var c = vec3f(0.);
    if apart < 1.25 {
        c = tap(uv) * shade;
    } else if s.mood.z < 0.02 && apart < 4.5 {
        // Fast 3-tap R/G/B lens dispersion when calm at screen edges.
        c = vec3f(tap(uv - split * 0.62).r, tap(uv).g, tap(uv + split * 0.62).b) * shade;
    } else {
        var sum = vec3f(0.);
        let dither = fract(52.9829189 * fract(dot(floor(in.at.xy), vec2f(0.06711056, 0.00583715))));
        let looks = select(clamp(i32(apart * 0.6), 7, 18), 7, s.quality.w > 0.5);
        for (var i = 0; i < looks; i++) {
            let k = (f32(i) + dither) / f32(looks) * 2. - 1.;
            let color = max(1. - 2.6 * abs(k - vec3f(0.62, 0., -0.62)), vec3f(0.));
            c += tap(uv - split * k - smear * (k + 1.) * 0.5) * color;
            sum += color;
        }
        c *= shade / sum;
    }
    if drop_rim > 0.001 {
        c += (s.dim.rgb * 0.6 + BOLT * s.core.w * 1.4 + s.sunlight.rgb * 0.15) * drop_rim * 0.45;
    }
    let soft = glow(uv);
    c += soft * 0.17;
    c += textureSampleLevel(streaks, once, in.uv, 0.).rgb;
    let shine = flare(in.uv);
    let sun_near = exp(-length((in.uv - s.lens.xy) * vec2f(s.size.z / s.size.w, 1.)) * 2.1) * s.lens.z;
    c += textureSampleLevel(dust, once, in.uv, 0.).r * 2.5 * (min(soft, vec3f(5.)) * 0.20 + vec3f(0.72, 0.82, 1.05) * sun_near * 0.42);
    c += shine;
    c *= 1. + s.extra.w;

    c = grade(film(c * 0.88 * s.dim.w * textureLoad(pupil, vec2i(0), 0).r));
    let grey = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let edge = length(from_middle * vec2f(1.05, 1.));
    c *= 1. - smoothstep(0.36, 0.95, edge) * 0.58;
    // Positive-G grey-out -> closing peripheral tunnel -> pitch-black G-LOC blackout.
    let g_fade = clamp(s.mood.x, 0., 1.);
    let tunnel = smoothstep(0.76 - g_fade * 0.78, 1.02 - g_fade * 0.56, edge * 1.28);
    let black = smoothstep(0.68, 0.98, g_fade);
    let desat = mix(c, vec3f(grey) * 0.42, clamp(g_fade * 1.15, 0., 1.));
    c = mix(desat, vec3f(0.008), clamp(max(tunnel * g_fade, black), 0., 0.99));
    // Negative-G redout & combat wound crimson wash.
    let r_fade = clamp(s.mood.y, 0., 1.);
    let red_edge = smoothstep(0.24 - r_fade * 0.22, 0.95, edge);
    c = mix(c, vec3f(0.58, 0.018, 0.008), clamp(r_fade * (0.28 + 0.72 * red_edge), 0., 0.78));
    let now = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    // Strongest in dark greys, little of it in bright light.
    c += grain(in.at.xy) * 0.045 * sqrt(max(c, vec3f(0.0006))) * (1. - 0.62 * smoothstep(0.1, 0.9, now)) * (1. + 0.5 * s.mood.w);
    return vec4f(max(c, vec3f(0.)), 1.);
}
