// In front of the shaders of the sea and of the land, which has rivers in the valleys.
@group(1) @binding(0) var env_map: texture_cube<f32>;
@group(1) @binding(1) var summer: texture_2d<f32>;
@group(1) @binding(2) var<storage, read> decals: array<Decal>;

struct Waves {
    high: f32,
    crests: f32,
    slope: vec2f,
    rough: f32,
}

const WAVES = array(
    // Direction, waves in 2 pi metres, and in 2 pi seconds.
    vec4f(0.9060, 0.4232, 0.03307, 0.56928), vec4f(0.6123, 0.7906, 0.04134, 0.63647),
    vec4f(0.8318, 0.5550, 0.05167, 0.71160), vec4f(0.9861, 0.1660, 0.06459, 0.79559),
    vec4f(0.6516, 0.7586, 0.08074, 0.88950), vec4f(0.9317, 0.3631, 0.10092, 0.99449),
    vec4f(0.3103, 0.9506, 0.12615, 1.11188), vec4f(0.7662, 0.6426, 0.15769, 1.24311),
    vec4f(0.9991, 0.0423, 0.19711, 1.38984), vec4f(0.4125, 0.9110, 0.24639, 1.55389),
    vec4f(0.9122, 0.4097, 0.30798, 1.73731), vec4f(0.9212, -0.3890, 0.38498, 1.94237),
    vec4f(0.6031, 0.7977, 0.48122, 2.17163), vec4f(0.9994, 0.0338, 0.60153, 2.42796),
    vec4f(0.0247, 0.9997, 0.75191, 2.71454), vec4f(0.8317, 0.5552, 0.93989, 3.03495),
    vec4f(0.8929, -0.4503, 1.17486, 3.39318), vec4f(0.3013, 0.9535, 1.46858, 3.79369),
    vec4f(0.9900, 0.1408, 1.83572, 4.24147), vec4f(-0.4720, 0.8816, 2.29465, 4.74211),
    vec4f(0.6441, 0.7649, 2.86831, 5.30184), vec4f(0.9136, -0.4065, 3.58539, 5.92763),
);

// Each wave pushes the smaller ones about, so that they gather at sharp crests. Those smaller than
// a pixel turn into roughness.
fn waves(start: vec2f, dx: vec2f, dy: vec2f, gust: f32, many: i32) -> Waves {
    var p = start;
    var w = Waves(0., 0., vec2f(0.), 0.0011);
    var waves = WAVES;
    for (var i = 0; i < many; i++) {
        let wave = waves[i];
        let small = f32(i) / 21.;
        let k = wave.z;
        let steep = mix(0.045, 0.150, sqrt(small)) * mix(1., gust, small);
        let across = k * vec2f(dot(wave.xy, dx), dot(wave.xy, dy));
        let seen = 1. - smoothstep(0.5, 6., dot(across, across));
        w.rough += steep * steep * 0.054 * (1. - seen * seen);
        if seen <= 0. { continue; }
        let phase = dot(wave.xy, p) * k - s.eye.w * wave.w + f32(i * i) * 1.7;
        let crest = exp(sin(phase) - 1.);
        let push = crest * cos(phase);
        w.high += (crest - 0.466) * steep / k * seen;
        w.crests += (crest - 0.466) * steep * seen;
        w.slope += wave.xy * push * steep * seen;
        p -= wave.xy * push * 0.34 / k * seen;
    }
    return w;
}

// Light that waves gather on the sea floor.
fn caustic(at: vec2f) -> f32 {
    let p = fract(at / 21.) * 2. * PI - 250.;
    let t = s.eye.w * 0.8 + 23.;
    var i = p;
    var c = 1.;
    for (var n = 0; n < 4; n++) {
        let u = t * (1. - 3.5 / f32(n + 1));
        i = p + vec2f(cos(u - i.x) + sin(u + i.y), sin(u - i.y) + cos(u + i.x));
        c += 1. / max(length(vec2f(p.x * 0.005 / sin(i.x + u), p.y * 0.005 / cos(i.y + u))), 0.001);
    }
    return min(pow(abs(1.17 - pow(c / 4., 1.4)), 8.), 4.);
}

fn rock_at(p: vec2f) -> f32 {
    let q = clamp((p / s.field.w + 0.5) * 2048., vec2f(0.), vec2f(2047.));
    return textureLoad(heights, vec2i(q), 0).r;
}

// The island as the water sees it: colour, and whether it is there at all.
fn mirrored(p: vec3f, m: vec3f, far: f32, steps: i32) -> vec4f {
    let grow = select(1.42, 1.2, steps > 20);
    var t = 14. + far * 0.012;
    var before = 0.;
    var hit = false;
    for (var i = 0; i < steps; i++) {
        let q = p + m * t;
        if q.y > 1780. { break; }
        if rock_at(q.xz) > q.y { hit = true; break; }
        before = t;
        t *= grow;
    }
    if !hit { return vec4f(0.); }
    for (var i = 0; i < 6; i++) {
        let middle = (before + t) * 0.5;
        let q = p + m * middle;
        if rock_at(q.xz) > q.y { t = middle; } else { before = middle; }
    }
    let q = p + m * t;
    let map = on_land(q.xz);
    let baked = textureSampleLevel(relief, once, map, 1.);
    let slope = baked.xy * 2. - 1.;
    let n = normalize(vec3f(slope.x, sqrt(max(1. - dot(slope, slope), 0.02)), slope.y));
    let speckle = puff(vec3f(q.xz / 260., 0.63));
    var c = mix(vec3f(0.085, 0.092, 0.038), vec3f(0.17, 0.135, 0.075), smoothstep(180., 760., q.y));
    if winter() { c = vec3f(0.75, 0.81, 0.88); }
    let forest = select(vec3f(0.030, 0.056, 0.020), vec3f(0.115, 0.16, 0.19), winter());
    c = mix(c, forest, baked.a * 0.8);
    c = mix(c, vec3f(0.34, 0.33, 0.32) * (0.6 + speckle * 0.7), 1. - smoothstep(0.66, 0.83, n.y));
    c = mix(c, vec3f(0.85), smoothstep(1000., 1200., q.y) * smoothstep(0.52, 0.76, n.y));
    let lit = textureSampleLevel(daylight, once, map, 0.);
    c *= s.sunlight.rgb * lit.r * max(dot(n, s.sun.xyz), 0.) + sky_ambient(n) * lit.g;
    return vec4f(mix(c, sky(vec3f(m.x, max(m.y, 0.03), m.z)), 1. - exp(-t / 21000.)), 1.);
}

// Foam around a carrier and the wake behind it.
fn wake(p: vec2f, base: vec2f, turn: f32) -> f32 {
    let w = p - base;
    if dot(w, w) > 2600. * 2600. { return 0.; }
    let across = abs(w.x * cos(turn) - w.y * sin(turn));
    let along = w.x * sin(turn) + w.y * cos(turn);
    let behind = along + 135.;
    if behind < -30. { return 0.; }
    let flow = vec2f(across, along - s.eye.w * 13.);
    let noise = puff(vec3f(flow * mat2x2f(0.8, -0.6, 0.6, 0.8) / 173., 0.3)) * 0.6 + puff(vec3f(flow * mat2x2f(0.28, 0.96, -0.96, 0.28) / 71., 0.8)) * 0.5;
    let hull = smoothstep(27., 17., across) * smoothstep(-22., 0., behind) * smoothstep(300., 250., behind);
    let stern = max(along - 120., 0.);
    let churned = smoothstep(20. + stern * 0.035, 6., across) * smoothstep(0., 40., stern) * exp(-stern / 620.);
    let arm = exp(-pow((across - 12. - behind * 0.30) / (7. + behind * 0.035), 2.)) * exp(-behind / 480.);
    return clamp((hull * 1.3 + churned * 1.25 + arm * 0.95) * smoothstep(0.30, 0.78, noise + churned * 0.25), 0., 1.);
}

// The water that is seen in this direction, with the air in front of it.
fn water(toward: vec3f) -> vec3f {
    let d = vec3f(toward.x, min(toward.y, -0.00002), toward.z);
    let far = min(-max(s.eye.y, 0.3) / d.y, 400000.);
    return water_at(d, far);
}

// Inland lakes can sit well above the river datum. Shade the actual terrain
// intersection to keep ripples, shadows and reflections fixed to the bank.
fn water_at(d: vec3f, far: f32) -> vec3f {
    let p = s.eye.xyz + d * far;
    let rich = s.quality.x > 30.;

    let inside = max(abs(p.x), abs(p.z)) < s.field.w * 0.5 - 20.;
    if valley() && !inside { return haze(vec3f(0.), d, far); }
    let map = on_land(p.xz);
    // Wind-scoured river ice with pressure cracks and sastrugi snowdrifts. Keep a channel open around the carriers.
    if winter() && valley() {
        let reach = min(distance(p.xz, s.bases[0].xy), distance(p.xz, s.bases[1].xy));
        let drift = puff(vec3f(p.xz / vec2f(190., 540.), 0.36));
        if !carriers() || reach > 280. + 200. * drift {
            let sastrugi_p = p.xz / vec2f(42., 185.);
            let sastrugi = puff(vec3f(sastrugi_p, 0.21));
            let sastrugi_dx = puff(vec3f(sastrugi_p + vec2f(0.08, 0.), 0.21)) - sastrugi;
            let sastrugi_dz = puff(vec3f(sastrugi_p + vec2f(0., 0.04), 0.21)) - sastrugi;
            let fine_snow = puff(vec3f(p.xz / 17., 0.61));
            let frost = smoothstep(0.28, 0.68, drift * 0.66 + sastrugi * 0.22 + fine_snow * 0.12);
            let bare = 1. - frost;
            // Sparse, subtle hairline thermal & pressure cracks visible through bare river ice.
            let cw = vec2f(puff(vec3f(p.xz / 135., 0.73)), puff(vec3f(p.zx / 120., 0.19))) - 0.385;
            let cp = p.xz + cw * 26.;
            let crack_zone = smoothstep(0.50, 0.68, puff(vec3f(p.xz / 180., 0.31)));
            let c1 = puff(vec3f(cp / 150., 0.47));
            let c2 = puff(vec3f(cp * mat2x2f(0.78, -0.62, 0.62, 0.78) / 48., 0.89));
            let crack_fade = 1. - smoothstep(160., 950., far);
            let major_crack = (1. - smoothstep(0.0015, 0.007, abs(c1 - 0.385))) * crack_fade * crack_zone;
            let minor_crack = (1. - smoothstep(0.001, 0.005, abs(c2 - 0.385))) * crack_fade * crack_zone * smoothstep(180., 35., far);
            let crack = clamp(major_crack * 0.72 + minor_crack * 0.42, 0., 1.);
            let crack_edge = sign(c1 - 0.385) * major_crack + sign(c2 - 0.385) * minor_crack * 0.4;
            // Deep cobalt-teal clear ice, subtle hairline fractures, broad wind-scoured snowdrifts.
            let ice_base = mix(vec3f(0.075, 0.155, 0.225), vec3f(0.145, 0.24, 0.305), puff(vec3f(p.xz / 110., 0.55)));
            let snow_col = mix(vec3f(0.49, 0.61, 0.73), vec3f(0.70, 0.77, 0.85), smoothstep(0.26, 0.72, sastrugi));
            var ice = mix(ice_base, snow_col, frost);
            ice = mix(ice, vec3f(0.56, 0.68, 0.78), crack * 0.38 * bare);
            let ice_n = normalize(vec3f(
                -sastrugi_dx * 1.45 * frost + crack_edge * 0.08 * bare,
                1.,
                -sastrugi_dz * 1.05 * frost + crack_edge * 0.06 * bare,
            ));
            let shade = textureSampleLevel(daylight, once, map, 0.).r * wide_shadow(d * far, ice_n) * cloud_shadow(p);
            let near_ice = d * far;
            let sun_hit = max(dot(ice_n, s.sun.xyz), 0.);
            let lit = sky_ambient(ice_n) + s.sunlight.rgb * sun_hit * shade + lamplight(near_ice, ice_n);
            let rough = mix(mix(0.72, 0.11, bare), 0.32, crack * bare);
            let facing = max(dot(ice_n, -d), 0.03);
            let shine = (0.03 + 0.97 * pow(1. - facing, 5.)) * bare * (0.68 - crack * 0.25);
            let m = normalize(vec3f(d.x, abs(d.y) + 0.02, d.z));
            var c = mix(ice * lit, sky(m), shine);
            c += s.sunlight.rgb * shade * min(glint(ice_n, -d, rough), 8.) * bare * 0.32;
            for (var i = 0; i < i32(s.extra.y); i++) {
                let lamp = s.lamps[i * 2];
                let to = lamp.xyz - near_ice;
                let part = dot(to, to) / (lamp.w * lamp.w);
                if part >= 1. { continue; }
                let half_lamp = normalize(-d + normalize(to));
                let a = rough * rough;
                let nh = max(dot(ice_n, half_lamp), 0.);
                let k = nh * nh * (a * a - 1.) + 1.;
                let spec = min(a * a / (PI * k * k) * 0.25, 6.);
                let att = (1. - part) * (1. - part) / (1. + 22. * part);
                let vis = lamp_visibility(i, near_ice, ice_n);
                c += s.lamps[i * 2 + 1].rgb * att * vis * spec * (0.14 + 0.42 * bare);
            }
            return haze(c, d, far);
        }
    }
    // What one pixel covers, longer the flatter it is looked at.
    let ahead = normalize(d.xz + vec2f(0.00001));
    let pixel = far * s.lens.w;
    let dx = vec2f(-ahead.y, ahead.x) * pixel;
    let dy = ahead * pixel / max(-d.y, 0.0005);

    // Gusts darken and roughen the water in patches.
    let gust = 0.55 + 0.75 * s.rim.w + 0.95 * smoothstep(0.30, 0.72, puff(vec3f(p.xz / 2700. - s.eye.w * vec2f(0.004, 0.003), 0.41)) * 0.65
        + puff(vec3f(p.zx / 760., s.eye.w * 0.003)) * 0.35);
    var shallow = 40.;
    if !valley() && inside { shallow = clamp((0.5 - textureSampleLevel(relief, once, map, 0.).b) * 64., 0., 40.); }
    // The coast calms the waves.
    let calm = select(0.45 + 0.55 * smoothstep(1., 22., shallow), 0.25, valley());
    // Nothing in nature lies in rows.
    let bend = vec2f(puff(vec3f(p.xz / 1300., 0.11)), puff(vec3f(p.zx / 1130., 0.57))) * 130.
        + vec2f(puff(vec3f(p.xz / 310., 0.21)), puff(vec3f(p.zx / 270., 0.87))) * 26.;
    let w = waves(p.xz + bend, dx, dy, gust * calm, select(13, 22, rich));
    var ripple_n = vec2f(0.);
    if s.rim.w > 0.05 && far < 420. {
        let cell_p = p.xz * 0.55;
        let cid = floor(cell_p);
        let h = hash2(cid + 19.3);
        let t_drop = fract(s.eye.w * (1.4 + h.x * 1.1) + h.y);
        let delta = fract(cell_p) - (0.2 + 0.6 * h);
        let rd = length(delta);
        let wave = sin((rd - t_drop * 0.52) * 34.) * exp(-abs(rd - t_drop * 0.52) * 14.) * (1. - t_drop);
        ripple_n = (delta / max(rd, 0.02)) * wave * s.rim.w * smoothstep(420., 60., far) * 0.42;
    }
    // Short, wind-driven ripples on rivers. Transfer unresolved slopes to
    // roughness instead of letting sub-pixel waves flicker at a distance.
    var rough = w.rough;
    let footprint = sqrt(length(dx) * length(dy));
    var river_filament = 0.;
    var bridge_foam = 0.;
    if valley() {
        let wind = s.eye.w * vec2f(.74, .24);
        let resolved = 1. - smoothstep(.45, 3.2, footprint);
        // Two oblique cuts through the noise volume keep long views down the
        // channel from lining up with repeats of the same patch of ripples.
        let q = p.xz - wind + bend * .35;
        let ripple = vec2f(puff(vec3f(q / 21., dot(q, vec2f(.014, .023)))),
                           puff(vec3f(q.yx / 15., dot(q, vec2f(-.043, .019)))));
        ripple_n += (ripple - .385) * vec2f(.27, .16) * gust * resolved;
        rough = .00055 + w.rough * .19 + .0013 * gust * (1. - resolved);
        if !winter() {
            // Subtle directional river current streaks & drifting foam/pollen filaments aligned downstream.
            let f_dir = vec2f(-0.310, 0.951);
            let f_perp = vec2f(0.951, 0.310);
            let f_uv = vec2f(dot(p.xz, f_perp), dot(p.xz, f_dir)) + vec2f(bend.x * 0.22, bend.y * 0.06);
            let streak_n = puff(vec3f(f_uv / vec2f(11., 95.) - vec2f(0., s.eye.w * 0.022), 0.33));
            let fil_n = puff(vec3f(f_uv / vec2f(3.8, 34.) - vec2f(0., s.eye.w * 0.048), 0.71));
            let fil_aa = 1. - smoothstep(0.6, 4.2, footprint);
            ripple_n += f_perp * ((streak_n - 0.385) * 0.075 + (fil_n - 0.385) * 0.048) * fil_aa;
            river_filament = smoothstep(0.56, 0.78, streak_n * 0.65 + fil_n * 0.45) * smoothstep(0.46, 0.72, fil_n) * fil_aa;

            // Subtle downstream eddy/wake ripples behind Aavasaksa's Torne bridge piers.
            // Centerline: (2752 - 245, -4920 - 80) to (2752 + 245, -4920 + 80), 13 pier intervals.
            let br_rel = p.xz - vec2f(2752., -4920.);
            if dot(br_rel, br_rel) < 380. * 380. {
                let b_t = vec2f(0.9506, 0.3103);
                let b_n = vec2f(-0.3103, 0.9506);
                let br_along = dot(br_rel, b_t);
                let br_down = dot(br_rel, b_n);
                if abs(br_along) < 268. && br_down > -18. && br_down < 120. {
                    let pier_step = 515.44 / 13.;
                    let pier_x = (fract(br_along / pier_step + 0.5) - 0.5) * pier_step;
                    let in_span = smoothstep(256., 234., abs(br_along));
                    let d_pos = max(br_down, 0.);
                    let arm_w = 1.4 + d_pos * 0.11;
                    let wake_n = puff(vec3f(p.xz / 9.5 - b_n * s.eye.w * 0.25, 0.41));
                    let wake_arm = exp(-pow((abs(pier_x) - arm_w) / (1.15 + d_pos * 0.035), 2.))
                        * exp(-d_pos / 28.) * smoothstep(-1.5, 2.5, br_down) * in_span;
                    let bow = exp(-pow(pier_x / 2.8, 2.) - pow((br_down + 1.5) / 2.2, 2.)) * in_span;
                    let swirl_phase = br_down * 0.65 - s.eye.w * 2.6 + sign(pier_x) * 1.1;
                    let eddy = sin(swirl_phase) * exp(-abs(pier_x) / max(arm_w * 0.9, 1.4))
                        * exp(-d_pos / 24.) * smoothstep(-1., 3., br_down) * in_span;
                    let pier_aa = 1. - smoothstep(0.6, 3.8, footprint);
                    let eddy_dir = sign(pier_x) * b_t;
                    ripple_n += (eddy_dir * (wake_arm * 0.16 + eddy * 0.10) - b_n * (bow * 0.20)) * pier_aa;
                    bridge_foam = clamp((bow * 0.34 + wake_arm * 0.18 + max(eddy, 0.) * 0.06) * smoothstep(0.28, 0.72, wake_n) * pier_aa, 0., 0.38);
                }
            }
        }
    }
    // Crisp high-frequency capillary wind ripples within 160 m for low-altitude micro-shimmer.
    let cap_fade = smoothstep(160., 20., far);
    if cap_fade > 0.005 {
        let cap_aa = 1. - smoothstep(0.08, 0.58, footprint);
        let cap_amp = cap_fade * cap_aa * gust * select(1., 0.78, valley());
        if cap_amp > 0.005 {
            let da = s.eye.w * vec2f(0.92, 0.34);
            let db = s.eye.w * vec2f(-0.46, 0.84);
            let qa = (p.xz - da) / 2.5;
            let qb = (p.xz * mat2x2f(0.76, -0.65, 0.65, 0.76) - db) / 1.05;
            let qc = (p.xz * mat2x2f(0.42, 0.91, -0.91, 0.42) + da * 0.62) / 0.44;
            let ca = vec2f(puff(vec3f(qa, 0.19)), puff(vec3f(qa.yx, 0.53))) - 0.385;
            let cb = vec2f(puff(vec3f(qb, 0.71)), puff(vec3f(qb.yx, 0.37))) - 0.385;
            let cc = vec2f(puff(vec3f(qc, 0.83)), puff(vec3f(qc.yx, 0.29))) - 0.385;
            ripple_n += (ca * 0.095 + cb * 0.082 + cc * 0.052) * cap_amp;
        }
        rough += (1. - cap_aa) * 0.00055 * gust * cap_fade;
    }
    let slope = w.slope * calm + ripple_n;

    let n = normalize(vec3f(-slope.x, 1., -slope.y));
    let to_eye = -d;
    let facing = max(dot(n, to_eye), 0.02);
    let blur = select(22., 6., valley()) * sqrt(rough);
    var shine = 0.02 + 0.98 * pow(1. - facing, 5.) / (1. + blur * (1. - facing));

    let day = s.sunlight.rgb / DAYLIGHT;
    var sun = cloud_shadow(p);
    if inside { sun *= textureSampleLevel(daylight, once, map, 0.).r; }
    if far < 2500. { sun *= wide_shadow(d * far, vec3f(0., 1., 0.)) * deep_shadow(d * far, 9); }

    var c: vec3f;
    if valley() {
        // A little light reaches the bed on the margins. The main channel
        // is dark and reflects the sky and wooded slopes at grazing angles.
        let bank_near = textureSampleLevel(summer, once, map, 1.).a;
        let bank_wide = textureSampleLevel(summer, once, map, 2.).a;
        let shallows = smoothstep(.06, .53, mix(bank_near, bank_wide, .32));
        let sediment = puff(vec3f(p.xz / vec2f(370., 820.) + bend / 690., .25));
        let river = mix(vec3f(.009, .025, .029), vec3f(.029, .040, .028), smoothstep(.26, .62, sediment));
        let bent_r = refract(d, n, 0.75);
        let bed_uv = p.xz + bent_r.xz * ((1. - shallows) * 1.45) + slope * 0.65;
        var bed = vec3f(.072, .064, .034) * (.66 + .72 * puff(vec3f(bed_uv / 24., .31)));
        if shallows > 0.04 && far < 260. {
            let bed_fade = smoothstep(260., 35., far) * shallows;
            let cobble = puff(vec3f(bed_uv / 1.85, 0.43));
            let pebble = puff(vec3f(bed_uv * mat2x2f(0.8, -0.6, 0.6, 0.8) / 0.52, 0.79));
            let stones = mix(vec3f(0.055, 0.048, 0.030), vec3f(0.118, 0.098, 0.062), smoothstep(0.24, 0.68, cobble));
            bed = mix(bed, stones * (0.72 + 0.68 * pebble), bed_fade * 0.82);
        }
        var river_light = s.dim.rgb * .49 + sun * day * .64;
        if rich && shallows > 0.08 && far < 220. && pixel < 1.2 {
            river_light += s.sunlight.rgb * sun * caustic(bed_uv * 1.3) * 0.24 * shallows * (1. - smoothstep(0.3, 1.2, pixel));
        }
        c = mix(river, bed, shallows) * river_light;
        // Crisp dark wet-rock/bank contact shading right at the water's edge.
        let bank_contact = smoothstep(0.34, 0.54, bank_near);
        c *= 1. - 0.38 * bank_contact;
        shine *= 1. - 0.34 * bank_contact;
    } else {
        // ---- What is under the water ----
        var under = clamp(shallow - w.high * 0.4, 0., 40.);
        let bent = refract(d, n, 0.75);
        var bed_p = p.xz + bent.xz / max(-bent.y, 0.3) * under * 0.8;
        if inside && shallow < 25. {
            let there = on_land(bed_p);
            under = clamp((0.5 - textureSampleLevel(relief, once, there, 0.).b) * 64., 0., 40.);
        }
        let path = under * (1. / max(-bent.y, 0.4) + 1.1) * 0.5;
        let clear = exp(-path * vec3f(0.34, 0.066, 0.052));
        var bottom = vec3f(0.62, 0.55, 0.40);
        // Close-up refracted sand ripples & wet pebbles on shallow (< 3.5 m) seabed.
        if inside && under < 3.5 && far < 280. {
            let shallow_fade = smoothstep(3.5, 0.25, under) * smoothstep(280., 35., far);
            let sand_rip = sin(dot(bed_p, vec2f(0.76, 0.65)) * 3.1 + puff(vec3f(bed_p / 4.2, 0.27)) * 3.4);
            let peb = puff(vec3f(bed_p / 0.48, 0.61));
            let fine_sand = puff(vec3f(bed_p * mat2x2f(0.8, -0.6, 0.6, 0.8) / 1.9, 0.39));
            let peb_tint = mix(vec3f(0.42, 0.37, 0.28), vec3f(0.74, 0.66, 0.50), smoothstep(0.22, 0.72, peb));
            bottom = mix(bottom, peb_tint * (0.86 + 0.14 * sand_rip) * (0.82 + 0.36 * fine_sand), shallow_fade * 0.85);
        }
        let weed = smoothstep(0.45, 0.66, puff(vec3f(p.xz / 210., 0.9))) * smoothstep(1.5, 5., under);
        bottom = mix(bottom, vec3f(0.10, 0.13, 0.07), weed * 0.75);
        var light = vec3f(0.30, 0.36, 0.42) * s.dim.rgb + s.sunlight.rgb * sun * 0.30;
        if rich && under < 14. && pixel < 1.6 {
            let caust_boost = mix(0.32, 0.48, smoothstep(3.5, 0.6, under));
            light += s.sunlight.rgb * sun * caustic(p.xz + slope * under) * caust_boost * smoothstep(0., 1.0, under) * (1. - smoothstep(0.4, 1.6, pixel));
        }
        // Light from inside the water, most of all through the crests in front of the sun.
        let through = pow(max(dot(normalize(vec3f(d.x, 0., d.z)), normalize(vec3f(s.sun.xyz.x, 0., s.sun.xyz.z))), 0.), 3.);
        let lift = clamp(w.crests * 1.4 + 0.25, 0., 1.);
        var inner = vec3f(0.0055, 0.040, 0.074) * (0.40 * s.dim.rgb + 0.75 * sun * day);
        inner += vec3f(0.010, 0.120, 0.105) * sun * day * lift * (0.16 + 0.55 * through) * (1. - 0.7 * smoothstep(300., 5000., far));
        c = mix(inner, bottom * light, clear);
        // Subtle dark wet-rock/sand contact shading right at the shoreline edge.
        let shore_contact = smoothstep(1.15, 0.08, shallow);
        c *= 1. - 0.28 * shore_contact;
        shine *= 1. - 0.24 * shore_contact;
    }

    // ---- What it mirrors ----
    var m = reflect(d, normalize(vec3f(n.x, n.y * 1.25, n.z)));
    m.y = abs(m.y) + sqrt(rough) * 0.35 + 0.004;
    m = normalize(m);
    var up = mix(sky(m), textureSampleLevel(env_map, tiles, m, clamp(rough * 5., 0., 5.)).rgb, 0.55);
    let over = p.xz + m.xz / max(m.y, 0.05) * 2000.;
    up = mix(up, weathered(mix(vec3f(0.62, 0.66, 0.74), vec3f(1.5, 1.25, 1.0), 0.45)), cloud_cover(over) * smoothstep(0.04, 0.2, m.y) * 0.55);
    if rich && shine > 0.03 && max(abs(p.x), abs(p.z)) < s.field.w * 0.62 {
        let island = mirrored(p, m, far, select(17, 34, s.quality.x > 50.));
        up = mix(up, island.rgb, island.a * 0.92);
    }
    c = mix(c, up, shine);

    // Glitter: the share of facets that throw the sun at the eye.
    let half_way = normalize(to_eye + s.sun.xyz);
    let tilt = half_way.xz / half_way.y + slope;
    let facets = exp(-dot(tilt, tilt) / (2. * rough)) / (2. * PI * rough);
    let mirror_like = 0.02 + 0.98 * pow(1. - max(dot(half_way, to_eye), 0.), 5.);
    c += s.sunlight.rgb * min(facets * mirror_like * 0.30 / (4. * max(facing, 0.12) * max(s.sun.y, 0.2)), 15.) * sun;

    for (var i = 0; i < i32(s.extra.y); i++) {
        // Long, broken reflections of fire.
        let lamp = s.lamps[i * 2];
        let to = lamp.xyz - d * far;
        let part = dot(to, to) / (lamp.w * lamp.w);
        if part >= 1. { continue; }
        let half_lamp = normalize(to_eye + normalize(to));
        let lean = half_lamp.xz / max(half_lamp.y, 0.05) + slope;
        let wide = rough + 0.006;
        let there = exp(-dot(lean, lean) / (2. * wide)) / (2. * PI * wide);
        let fresnel = 0.02 + 0.98 * pow(1. - max(dot(half_lamp, to_eye), 0.), 5.);
        let att = (1. - part) * (1. - part) / (1. + 18. * part);
        let vis = lamp_visibility(i, d * far, vec3f(0., 1., 0.));
        c += s.lamps[i * 2 + 1].rgb * att * vis * (min(there * fresnel * 0.38, 4.) + vec3f(0.0025, 0.006, 0.007));
    }

    // ---- Foam ----
    var foam = 0.;
    let lace = puff(vec3f(p.xz * mat2x2f(0.8, -0.6, 0.6, 0.8) / 83. + slope * 0.2, s.eye.w * 0.012));
    let fine = puff(vec3f(p.zx * mat2x2f(0.28, 0.96, -0.96, 0.28) / 23., 0.4 + s.eye.w * 0.02));
    // White horses where the wind is strong.
    let breaks = smoothstep(0.30, 0.62, w.crests * calm + (gust - 1.) * 0.22 + (lace - 0.5) * 0.45);
    foam = breaks * smoothstep(0.35, 0.8, fine * 0.7 + lace * 0.4) * (1. - smoothstep(1.2, 5., length(dy)));
    if !valley() && shallow < 9. {
        // Surf rolls in and leaves lacy receding swash lines along Island beaches.
        let edge = puff(vec3f(p.xz / 130., 0.6));
        let roll = fract(shallow * 0.17 + s.eye.w * 0.085 + edge * 1.3);
        let roll2 = fract(shallow * 0.38 + s.eye.w * 0.19 + edge * 0.7 + fine * 0.2);
        let wash = pow(roll, 5.) + 0.35 * roll;
        let swash = pow(roll2, 6.) * smoothstep(2.6, 0.3, shallow);
        let holes = smoothstep(0.32, 0.78, lace * 0.65 + fine * 0.45 + wash * 0.35);
        foam = max(foam, smoothstep(9., 1.5, shallow) * wash * holes);
        foam = max(foam, swash * smoothstep(0.28, 0.72, fine * 0.7 + lace * 0.4) * 0.72);
        foam = max(foam, smoothstep(1.3, 0.08, shallow) * (0.42 + 0.58 * holes));
    }
    if valley() && inside {
        // Riverbank shore-lapping foam lines & downstream current ribbons along shallow Nordic shores.
        let bank_a = textureSampleLevel(summer, once, map, 1.).a;
        let bank_edge = smoothstep(.24, .58, bank_a);
        let rim = smoothstep(.34, .50, bank_a) * (1. - smoothstep(.50, .62, bank_a));
        let ripple_flow = puff(vec3f(p.xz / vec2f(14., 38.) + vec2f(0., s.eye.w * 0.06), 0.52));
        let lap = 0.5 + 0.5 * sin(bank_a * 48. - s.eye.w * 1.85 + fine * 4.5);
        foam = max(foam, bank_edge * smoothstep(0.40, 0.76, fine * 0.6 + ripple_flow * 0.55) * 0.18);
        foam = max(foam, rim * smoothstep(0.25, 0.80, lap * (0.55 + 0.45 * fine)) * 0.44);
        foam = max(foam, bridge_foam * (0.58 + 0.42 * fine));
    }
    // Subtle drifting pollen/foam filaments on unfrozen river currents.
    if valley() && river_filament > 0.01 {
        let fil_col = vec3f(0.76, 0.75, 0.62) * (vec3f(0.30, 0.36, 0.44) * s.dim.rgb + s.sunlight.rgb * sun * 0.32);
        c = mix(c, fil_col, river_filament * 0.22);
    }
    if carriers() {
        foam = max(foam, max(wake(p.xz, s.bases[0].xy, s.bases[0].z), wake(p.xz, s.bases[1].xy, s.bases[1].z)));
    }
    // Low-flying jets carve a churning downwash furrow behind them across the water.
    if far < 1400. {
        for (var i = 0; i < 8; i++) {
            let st = s.stirs[i * 2];
            let vel = s.stirs[i * 2 + 1];
            if st.w <= 0. || vel.w <= 0. || st.y > 42. { continue; }
            let spd = length(vel.xz);
            if spd < 40. { continue; }
            let dir = vel.xz / spd;
            let rel = p.xz - st.xz;
            let behind = -dot(rel, dir);
            if behind < -8. || behind > 220. { continue; }
            let across = abs(rel.x * dir.y - rel.y * dir.x);
            let band = smoothstep(10. + behind * 0.08, 2.5, across) * smoothstep(-4., 12., behind) * exp(-behind / 95.);
            let low_jet = smoothstep(42., 8., st.y);
            foam = max(foam, band * low_jet * (0.55 + 0.45 * fine));
        }
    }
    c = mix(c, vec3f(0.80, 0.84, 0.86) * (vec3f(0.30, 0.36, 0.44) * s.dim.rgb + BOLT * s.core.w + s.sunlight.rgb * sun * 0.34), clamp(foam, 0., 1.) * 0.9);
    return haze(c, d, far);
}
