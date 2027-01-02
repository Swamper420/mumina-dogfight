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
        let raw = tap(in.uv + t * offsets[i]);
        let warm = smoothstep(1.2, 2.2, raw.r / max(raw.b, 0.05));
        let s_col = min(raw, vec3f(mix(16., 28., warm)));
        let kw = base_w[i] / (1. + luma(s_col));
        sum += s_col * kw;
        weight += kw;
    }
    let c = sum / max(weight, 1e-4);
    let top = max(c.r, max(c.g, c.b));
    let thresh = mix(1.25, 0.82, s.zenith.w);
    let knee = 0.45;
    let soft = clamp(top - thresh + knee, 0., 2. * knee);
    let contrib = max(top - thresh, soft * soft / (4. * knee + 1e-4)) / max(top, 1e-4);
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
        sum += log(dot(c, vec3f(0.2126, 0.7152, 0.0722)) + 0.0005) * w;
        weight += w;
    }
    // Night has to stay night, while bright missile/explosion flashes briefly contract the pupil.
    let usual = max(0.20 * dot(s.dim.rgb, vec3f(0.2126, 0.7152, 0.0722)), 0.0006);
    let wide = clamp(pow(usual / exp(sum / weight), 0.34), 0.65, 1.35);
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
    // Crisp hexagonal/polygonal chromatic optical-coating lens ghosts along the sun-center axis.
    let spots = array(
        vec4f(0.42, 0.032, 1.0, 0.0),
        vec4f(0.76, 0.058, 0.48, 0.5),
        vec4f(1.18, 0.024, 0.85, 1.0),
        vec4f(1.52, 0.095, 0.34, 0.35),
        vec4f(1.88, 0.044, 0.90, 0.85),
    );
    let tints = array(
        vec3f(0.18, 0.72, 1.45),
        vec3f(1.25, 0.78, 0.34),
        vec3f(0.62, 0.44, 1.50),
        vec3f(0.16, 0.56, 1.32),
        vec3f(0.88, 0.48, 1.35),
    );
    for (var i = 0; i < 5; i++) {
        let spot = spots[i];
        let off = (uv - sun - axis * spot.x) * vec2f(shape, 1.);
        let ang = atan2(off.y, off.x);
        let hex = 0.90 + 0.10 * cos(ang * 6. + 0.3);
        let d = length(off) / (spot.y * hex);
        let disc = (1. - smoothstep(0.82, 1.0, d)) * (0.28 + 0.72 * d * d);
        let rim = smoothstep(0.74, 0.92, d) * (1. - smoothstep(0.92, 1.0, d)) * 0.55;
        c += tints[i] * (disc + rim) * spot.z * 0.115;
    }
    let to = (uv - sun) * vec2f(shape, 1.);
    let r = length(to);
    // BF3 blinding solar core + wide atmospheric veiling glare.
    c += vec3f(1.0, 0.86, 0.60) * exp(-r * 4.2) * 0.58;
    c += vec3f(0.88, 0.74, 0.54) * exp(-r * 1.15) * 0.34;
    // Razor-sharp electric cyan-blue horizontal anamorphic sun streak + soft wide secondary streak.
    c += vec3f(0.12, 0.56, 1.85) * exp(-abs(to.y) * 230.) * exp(-abs(to.x) * 0.50) * 1.75;
    c += vec3f(0.08, 0.36, 1.25) * exp(-abs(to.y) * 28.) * exp(-abs(to.x) * 0.85) * 0.42;
    // Subtle diffraction halo ring around the sun.
    c += vec3f(0.12, 0.42, 1.15) * exp(-pow((r - 0.38) * 16., 2.)) * 0.14;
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

// BF3 dirty camera lens: out-of-focus circular dust bokeh rings, micro-specks, and soft diagonal smudges.
@fragment fn dirt(in: Full) -> @location(0) vec4f {
    let uv = in.uv;
    let p = uv * vec2f(s.size.z / s.size.w, 1.);
    var sum = 0.;
    for (var k = 0; k < 4; k++) {
        let q = p * (3.8 + f32(k) * 5.2) + f32(k) * 19.3;
        let cell = floor(q);
        for (var i = 0; i < 4; i++) {
            let c = cell + vec2f(f32(i & 1), f32(i >> 1u)) - step(fract(q), vec2f(0.5));
            let r = hash2(c + 3.7 + f32(k) * 11.);
            let z = hash2(c + 51.9 + f32(k) * 7.);
            let is_big = k < 2;
            let size = select(0.08 + 0.22 * z.x * z.x, 0.16 + 0.32 * z.x * z.x, is_big);
            let d = length(q - c - r) / size;
            let fill = (1. - smoothstep(0.82, 1.0, d)) * (0.20 + 0.80 * smoothstep(0.28, 0.94, d));
            let bokeh_ring = smoothstep(0.68, 0.88, d) * (1. - smoothstep(0.88, 1.0, d)) * select(0.35, 1.15, is_big);
            sum += (fill * 0.62 + bokeh_ring) * z.y * z.y * select(0.45, 0.68, is_big);
        }
    }
    // Soft diagonal glass wipe smudges.
    let diag = vec2f(p.x * 0.82 - p.y * 0.57, p.x * 0.57 + p.y * 0.82);
    let smear = puff(vec3f(diag * vec2f(0.28, 0.95) + p.yx * 0.14, 0.7));
    return vec4f((sum + smoothstep(0.44, 0.84, smear) * 0.48) * 0.48, silver(in.at.xy) * 0.4 + 0.5);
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
    return sum * vec3f(1., 0.84, 0.62) * s.extra.z * 1.15;
}

// BF3 razor-thin, buttery-smooth horizontal cyan-blue anamorphic lens streaks (warms slightly on heavy fire/explosions).
@fragment fn streak(in: Full) -> @location(0) vec4f {
    let t = 1. / f32(textureDimensions(source).x);
    var c = vec3f(0.);
    for (var i = -32; i <= 32; i++) {
        let end = 1. - abs(f32(i)) / 33.;
        let s_raw = tap(in.uv + vec2f((f32(i) * 2.1 + 0.5) * t, 0.));
        let over = max(s_raw - 2.30, vec3f(0.));
        c += over * exp(-abs(f32(i)) * 0.062) * end * end;
    }
    let clamped = min(c, vec3f(65.));
    let warm = smoothstep(1.15, 2.2, clamped.r / max(clamped.b, 0.05));
    let tint = mix(vec3f(0.08, 0.48, 1.55), vec3f(0.82, 0.60, 1.18), warm * 0.38);
    return vec4f(dot(clamped, vec3f(0.36)) * tint * 0.024 + sunbeams(in), 1.);
}

// Battlefield 3 (Frostbite 2) signature grading: cold steel-blue/cyan-teal shadows, desaturated grit,
// vivid scorched-orange fire preservation, warm bleached highlights, and punchy contrast across all maps.
fn grade(color: vec3f) -> vec3f {
    let grey = dot(color, vec3f(0.2126, 0.7152, 0.0722));
    let warm_pop = smoothstep(0.08, 0.42, color.r - max(color.g * 0.55, color.b));
    let sat = mix(select(0.68, 0.80, winter()), 1.22, warm_pop);
    var c = mix(vec3f(grey), color, sat);
    let dark = 1. - smoothstep(0.0, 0.54, grey);
    let mid = smoothstep(0.08, 0.52, grey) * (1. - smoothstep(0.50, 0.92, grey));
    let light = smoothstep(0.42, 0.98, grey);
    let night = s.zenith.w;
    // Cold steel-blue / cyan-teal shadows.
    c *= mix(vec3f(1.), vec3f(0.56, 0.94, 1.38), dark * mix(0.95, 0.62, night));
    // Subtle cool steel-cyan midtone bias on non-fire pixels.
    c *= mix(vec3f(1.), vec3f(0.86, 0.98, 1.12), mid * (1. - warm_pop * 0.90) * select(1.0, 0.72, winter()));
    // Warm bleached amber-gold highlights (protected icy-white in winter).
    let warm_tint = select(vec3f(1.18, 1.02, 0.80), vec3f(1.00, 1.03, 1.08), winter());
    c *= mix(vec3f(1.), warm_tint, light * mix(0.90, 0.55, night));
    // Subtle cool cyan-blue shadow toe lift.
    c += vec3f(0.001, 0.011, 0.024) * dark * (1. - night * 0.76);
    // Crisp Frostbite 2 black crush and punchy high-contrast S-curve.
    let crushed = max((c - 0.018) / 0.982, vec3f(0.));
    let curve = crushed * crushed * (3. - 2. * crushed);
    return mix(crushed, curve, mix(0.56, 0.34, night));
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
    var blast_split = vec2f(0.);
    for (var i = 0; i < 4; i++) {
        // Air pressed together bends light.
        let blast = s.blasts[i];
        if blast.w <= 0. { continue; }
        let to = (in.uv - blast.xy) * flat_out;
        let r = length(to);
        let x = (r - blast.z) / (0.012 + blast.z * 0.14);
        let ring = exp(-x * x) * blast.w;
        let dir_b = to / max(r, 0.001) / flat_out;
        uv -= dir_b * ring;
        blast_split += dir_b * ring * 0.20;
        shade += ring * 1.15;
    }
    let from_middle = in.uv - 0.5;
    let out_there = dot(from_middle, from_middle);
    // Camera rotational + translational velocity motion blur via previous-frame reprojection.
    let dir_now = ray(uv);
    let prev_clip = s.prev_view * vec4f(dir_now * 400. + s.cam_vel.yzw, 1.);
    var vel = vec2f(0.);
    if prev_clip.w > 0.1 {
        let prev_uv = prev_clip.xy / prev_clip.w * vec2f(0.5, -0.5) + 0.5;
        vel = clamp((uv - prev_uv) * 0.42, vec2f(-0.028), vec2f(0.028)) * s.quality.y;
    }
    // BF3 optics: crisp center with subtle corner chromatic fringe, strong suppression/shock split.
    let stress = 0.28 + 1.25 * s.mood.z + 1.25 * s.mood.y + 2.0 * s.mood.w;
    let split = from_middle * (0.0012 + 0.030 * out_there) * stress + blast_split;
    let smear = from_middle * (0.085 * s.mood.z + 0.012 * s.mood.w) * smoothstep(0.14, 0.74, sqrt(out_there)) + vel;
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
    c += soft * mix(0.24, 0.34, s.zenith.w);
    c += textureSampleLevel(streaks, once, in.uv, 0.).rgb * select(1.0, 0.75, winter());
    let shine = flare(in.uv) * select(1.0, 0.80, winter());
    let sun_near = exp(-length((in.uv - s.lens.xy) * vec2f(s.size.z / s.size.w, 1.)) * 2.1) * s.lens.z;
    let dirt_val = textureSampleLevel(dust, once, in.uv, 0.).r;
    let dirt_scale = select(1.85, 1.20, winter());
    c += dirt_val * dirt_scale * (min(soft, vec3f(6.5)) * 0.34 + vec3f(0.90, 0.94, 1.12) * sun_near * 0.68);
    c += shine;
    c *= vec3f(1.) + vec3f(1.08, 0.84, 0.58) * s.extra.w;
    c += vec3f(0.10, 0.036, 0.008) * s.extra.w * s.extra.w;

    c = grade(film(c * 0.96 * s.dim.w * textureLoad(pupil, vec2i(0), 0).r));
    let grey = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let edge = length(from_middle * vec2f(1.05, 1.));
    let vig = (0.56 + 0.28 * s.mood.w) * smoothstep(0.26, 0.94, edge);
    c *= 1. - vig;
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
    // Strongest in dark greys, boosted under blast shock/suppression.
    c += grain(in.at.xy) * 0.044 * sqrt(max(c, vec3f(0.0006))) * (1. - 0.55 * smoothstep(0.15, 0.9, now)) * (1. + 1.1 * s.mood.w);
    return vec4f(max(c, vec3f(0.)), 1.);
}
