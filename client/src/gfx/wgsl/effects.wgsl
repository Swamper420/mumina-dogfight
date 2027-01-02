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
    @location(7) @interpolate(flat) clear: f32,   // how much of it shows through the mist
}

@vertex fn sprite(@builtin(vertex_index) i: u32, dot_: Dot) -> Sprite {
    let corner = vec2f(f32(i & 1u), f32(i >> 1u)) * 2. - 1.;
    let near = dot_.at - s.eye.xyz;
    let d = normalize(near);
    let right = normalize(cross(d, vec3f(0., 1., 0.001)));
    let up = cross(right, d);
    let c = cos(dot_.more.x);
    let z = sin(dot_.more.x);
    // Keep flames tall and slender rather than fat square billboards.
    let stretch = select(vec2f(1., 1.), vec2f(0.88, 1.32), dot_.more.z == 1.);
    let shaped = corner * stretch;
    let turned = vec2f(shaped.x * c - shaped.y * z, shaped.x * z + shaped.y * c);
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
    out.clear = clear_view(near);
    return out;
}

@fragment fn cloudlet(in: Sprite) -> @location(0) vec4f { return cloudlet_itself(in) * in.clear; }

fn cloudlet_itself(in: Sprite) -> vec4f {
    let kind = i32(in.more.z);
    let r = length(in.uv);
    if kind != 1 && r >= 1. { discard; }
    let far = max(length(in.near), 1e-4);
    let d = in.near / far;
    let thin = 1. - air(d, far);
    // Never cut the view of who flies through it.
    let close = smoothstep(1.5, 9., far);
    if kind == 0 || kind == 4 {
        // Billowing volumetric smoke with domain-warped folds and directional sun self-shadowing.
        let s0 = in.more.y;
        let t_age = in.more.w;
        let warp = vec2f(
            puff(vec3f(in.uv * 0.28 + s0 * 3.1, t_age * 0.08)) - 0.45,
            puff(vec3f(in.uv * 0.28 - s0 * 2.7 + 4.3, t_age * 0.08 + 1.9)) - 0.45,
        );
        let q = in.uv + warp * 0.34;
        let billow = puff(vec3f(q * 0.24, s0) + s0 * 7.1);
        let ridge = puff(vec3f(q * 0.58 + warp * 0.45 + s0 * 1.7, t_age * 0.14));
        let fine = puff(vec3f(in.uv * 1.35 - s0 * 2.3, t_age * 0.20 + s0));
        let edge_fade = 1. - smoothstep(0.68, 0.99, r);
        let fbm = billow * 0.55 + ridge * 0.31 + fine * 0.14;
        let body = smoothstep(0.06, 0.62, (1. - r) * 1.08 + (fbm - 0.46) * 1.15) * edge_fade;
        let billow_sun = puff(vec3f((q + in.light.xy * 0.22) * 0.24, s0) + s0 * 7.1);
        let self_shadow = smoothstep(-0.22, 0.24, billow - billow_sun + 0.04);
        let n = normalize(vec3f(in.uv * 1.1 + (ridge - 0.5) * 0.85 + (fine - 0.5) * 0.35, sqrt(max(1. - r * r, 0.04))));
        let ndl = clamp(dot(n, in.light.xyz) * 0.5 + 0.5, 0., 1.);
        let lit_top = mix(0.18, 1.0, ndl * (0.45 + 0.55 * self_shadow)) * in.light.w;
        // Melts into the ground instead of being cut off by it.
        let a = in.color.a * body * close * clamp(room_behind(in.at) / (0.25 + in.size * 0.55), 0., 1.);
        // Crisp silver lining when looking toward the sun through thinner edges.
        let ahead = pow(max(dot(d, s.sun.xyz), 1e-5), 6.) * (1. - body * 0.72) * 1.15;
        let under = 1. - smoothstep(-0.85, 0.45, in.uv.y);
        let direct = s.sunlight.rgb * vec3f(1.06, 0.98, 0.90) * (lit_top * 0.72 + ahead * in.light.w);
        let shadow_fill = vec3f(0.16, 0.21, 0.30) * s.dim.rgb;
        let fire_bounce = in.lamp * mix(1.15, 2.6, under);
        let c = in.color.rgb * (direct + shadow_fill + BOLT * s.core.w + fire_bounce);
        return vec4f(mix(sky(vec3f(d.x, max(d.y, 0.03), d.z)), c, thin) * a, a);
    }
    if kind == 1 {
        // Turbulent upward-licking flame plume with blackbody ramp and opaque carbonaceous soot.
        let uv = in.uv;
        let age = clamp(in.more.w, 0., 1.);
        let seed = in.more.y;
        let h = clamp((uv.y + 0.55) / 1.50, 0., 1.);
        let scroll = vec3f(seed * 3.7, uv.y * 0.45 - age * 1.55, age * 0.42 + seed * 1.3);
        let w1 = puff(scroll + vec3f(uv.x * 0.42, 0., 0.)) - 0.45;
        let w2 = puff(scroll.yxz * 1.25 + vec3f(2.7, -1.9, seed)) - 0.45;
        let whip = 0.14 + 0.46 * h * h;
        let p1 = vec3f((uv.x + w1 * whip) * 0.58 + seed * 2.3, uv.y * 0.52 - age * 1.75 + w2 * 0.22, age * 0.55 + seed);
        let turb1 = puff(p1);
        let turb2 = puff(p1 * 2.15 + vec3f(w2 * 0.65, -age * 0.85, 3.7 - seed * 0.9));
        let turb = turb1 * 0.62 + turb2 * 0.38;

        // Vertical tapered envelope: wide rounded base near uv.y = -0.35, whipping narrow tip near +1.0.
        let spine = w1 * mix(0.08, 0.48, h * h) + sin(uv.y * 3.1 - age * 5.2 + seed * 6.28) * 0.09 * h;
        let width = mix(0.82, 0.16, smoothstep(-0.45, 0.95, uv.y));
        let base_round = smoothstep(-0.92, -0.35, uv.y);
        let top_taper = 1. - smoothstep(0.55, 0.96, uv.y);
        let x_dist = abs(uv.x - spine) / max(width * (0.62 + 0.38 * base_round), 0.10);
        let edge_fade = (1. - smoothstep(0.72, 0.99, abs(uv.x))) * smoothstep(-0.96, -0.62, uv.y) * (1. - smoothstep(0.62, 0.98, uv.y));

        let shape = (1. - smoothstep(0.14, 1.08, x_dist)) * base_round * (0.28 + 0.72 * top_taper);
        let raw_body = shape * 1.25 + (turb - 0.46) * (0.76 + 0.66 * h) - age * 0.36;
        let body = smoothstep(0.02, 0.72, raw_body) * edge_fade;

        // Blackbody temperature cools upward, outward, and with age into dark oil soot.
        let core_pos = exp(-x_dist * x_dist * 1.25) * smoothstep(-0.90, -0.32, uv.y) * (1. - smoothstep(-0.15, 0.92, uv.y) * 0.72);
        let heat = clamp(
            core_pos * 1.08 + body * 0.34 + (turb2 - 0.42) * 0.58 - age * 0.92 - h * 0.32,
            0.,
            1.,
        );
        let smoke_env = s.sunlight.rgb * (0.28 + 0.34 * in.light.w) + vec3f(0.18, 0.22, 0.30) * s.dim.rgb + in.lamp * 0.65;
        let under_scatter = vec3f(0.45, 0.11, 0.015) * (0.35 + 0.65 * (1. - h)) * (0.4 + 0.6 * turb1);
        let c_soot = vec3f(0.028, 0.026, 0.024) * smoke_env + under_scatter * (1. - age * 0.65);
        let c_crimson = vec3f(1.05, 0.09, 0.008);
        let c_orange = vec3f(3.2, 0.58, 0.03);
        let c_gold = vec3f(6.0, 2.2, 0.22);
        let c_core = vec3f(9.2, 5.1, 1.5);
        var col = mix(c_soot, c_crimson, smoothstep(0.14, 0.30, heat));
        col = mix(col, c_orange, smoothstep(0.36, 0.60, heat));
        col = mix(col, c_gold, smoothstep(0.66, 0.84, heat));
        col = mix(col, c_core, smoothstep(0.89, 0.99, heat));

        let depth_soft = clamp(room_behind(in.at) / (0.25 + in.size * 0.45), 0., 1.);
        let spawn = mix(0.78, 1.0, smoothstep(0., 0.07, age));
        let alpha = clamp(body * spawn * (1. - smoothstep(0.58, 1., age)) * close * depth_soft * in.color.a, 0., 1.);
        let final_rgb = mix(sky(vec3f(d.x, max(d.y, 0.03), d.z)), col, thin);
        return vec4f(final_rgb * alpha, alpha);
    }
    if kind == 2 {
        // Expanding shockwave / condensation ring with subtle breakup and soft depth fade.
        let depth_soft = clamp(room_behind(in.at) / (0.4 + in.size * 0.18), 0., 1.);
        let ang_n = puff(vec3f(in.uv * 1.8 + in.more.y * 3.1, in.more.w * 0.7));
        let outer = smoothstep(0.68, 0.91, r) * (1. - smoothstep(0.92, 1., r));
        let inner = smoothstep(0.52, 0.74, r) * (1. - smoothstep(0.75, 0.88, r)) * 0.35;
        let ring = (outer * (0.72 + 0.55 * ang_n) + inner) * depth_soft;
        return vec4f(in.color.rgb * ring * thin * close, 0.);
    }
    if kind == 5 {
        // Volumetric fuel-air detonation fireball: high-frequency cauliflower soot crust wrapping chaotic incandescent fissures.
        let age = clamp(in.more.w, 0., 1.);
        let seed = in.more.y;
        let dir2 = in.uv / max(r, 0.001);
        let flow = in.uv * (1.15 + age * 0.55) - dir2 * age * 0.38;
        let w = vec2f(
            puff(vec3f(flow * 1.15 + seed * 3.1, age * 0.65)) - 0.45,
            puff(vec3f(flow * 1.15 - seed * 2.7 + 4.1, age * 0.65 + 1.9)) - 0.45,
        );
        let q = flow + w * 0.68;
        let n1 = puff(vec3f(q * 1.15, seed + age * 0.45));
        let n2 = puff(vec3f(q * 2.45 + w * 0.85, age * 0.85 - seed));
        let n3 = puff(vec3f(in.uv * 4.6 + w * 0.5 + seed * 1.9, age * 1.25));

        // Break up circular silhouette into ragged turbulent cauliflower lobes.
        let lobed_r = r - (n1 - 0.44) * 0.52 - (n2 - 0.45) * 0.28 - (n3 - 0.45) * 0.12;
        let edge_fade = 1. - smoothstep(0.76, 0.99, r);
        let body = smoothstep(0.08, 0.48, (1. - lobed_r) * 1.15 - age * 0.20) * edge_fade;
        let depth_soft = clamp(room_behind(in.at) / (0.30 + in.size * 0.55), 0., 1.);

        let n = normalize(vec3f(in.uv * 0.85 + (n2 - 0.5) * 1.35 + (n3 - 0.5) * 0.55, sqrt(max(1. - r * r, 0.05))));
        let ndl = clamp(dot(n, in.light.xyz) * 0.5 + 0.5, 0., 1.);

        // Convective fire pockets instead of a smooth radial bullseye disc.
        let pocket = n1 * 0.52 + n2 * 0.48;
        let interior = 1. - smoothstep(0.15, 0.92, lobed_r);
        let crack = smoothstep(0.42, 0.76, pocket * 0.78 + n3 * 0.22);
        let heat = clamp(
            interior * (0.68 - age * 0.58)
                + crack * (0.95 - age * 0.82)
                + (0.45 - n1) * 0.35
                + (1. - age) * 0.12,
            0.,
            1.15,
        );

        let soot_env = s.sunlight.rgb * (0.14 + 0.48 * ndl * in.light.w) + vec3f(0.09, 0.12, 0.18) * s.dim.rgb + in.lamp * 0.65;
        let c_soot = vec3f(0.015, 0.013, 0.012) * soot_env + vec3f(0.48, 0.085, 0.008) * (1. - age) * interior * (0.3 + 0.7 * n2);
        let c_crimson = vec3f(1.55, 0.11, 0.006);
        let c_orange = vec3f(4.4, 0.70, 0.024);
        let c_gold = vec3f(8.2, 2.55, 0.18);
        let c_white = vec3f(12.5, 6.2, 1.35);
        var col = mix(c_soot, c_crimson, smoothstep(0.22, 0.38, heat));
        col = mix(col, c_orange, smoothstep(0.44, 0.66, heat));
        col = mix(col, c_gold, smoothstep(0.72, 0.90, heat));
        col = mix(col, c_white, smoothstep(0.95, 1.12, heat));

        let spawn = mix(0.85, 1.0, smoothstep(0., 0.05, age));
        let fade_out = 1. - smoothstep(0.66, 1.0, age);
        let alpha = clamp(body * spawn * fade_out * close * depth_soft * in.color.a, 0., 1.);
        let final_rgb = mix(sky(vec3f(d.x, max(d.y, 0.03), d.z)), col, thin);
        return vec4f(final_rgb * alpha, alpha);
    }
    // Glow.
    let glow = pow(max(1. - r, 1e-5), 2.4) + 0.65 * pow(max(1. - r * 3.2, 1e-5), 1.5);
    return vec4f(in.color.rgb * glow * thin * close, 0.);
}

struct Beam {
    @location(0) a: vec4f,        // and half the width there
    @location(1) b: vec4f,
    @location(2) color_a: vec4f,
    @location(3) color_b: vec4f,
    @location(4) more: vec4f,     // kind, seed, metres along the trail at both ends
}

struct Streak {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) near: vec3f,
    @location(3) @interpolate(flat) more: vec4f,
    @location(4) clear: f32,
    @location(5) sun: vec4f,      // to the side, towards the eye, how far ahead of us, how much
    @location(6) long: f32,       // metres along the trail
}

@vertex fn beam(@builtin(vertex_index) i: u32, beam_: Beam) -> Streak {
    let end = f32(i >> 1u);
    let side = f32(i & 1u) * 2. - 1.;
    let a = beam_.a.xyz - s.eye.xyz;
    let b = beam_.b.xyz - s.eye.xyz;
    let at = mix(a, b, end);
    let along = normalize(b - a + vec3f(0., 0., 1e-5));
    let view_dir = normalize(at + vec3f(0., 0., 1e-5));
    let raw_cross = cross(along, view_dir);
    // Avoid billboard collapse when viewing an afterburner or beam straight along its axis.
    let fallback = cross(along, select(vec3f(0., 1., 0.), vec3f(1., 0., 0.), abs(along.y) > 0.9));
    let out_ = normalize(select(raw_cross, fallback, dot(raw_cross, raw_cross) < 1e-4));
    // Never thinner than a pixel, only fainter.
    let half_width = mix(beam_.a.w, beam_.b.w, end);
    let least = max(length(at) * s.lens.w * 0.8, 1e-5);
    let width = max(half_width, least);
    var out: Streak;
    out.near = at + out_ * side * width;
    out.at = s.view * vec4f(out.near, 1.);
    out.uv = vec2f(end, side);
    out.color = mix(beam_.color_a, beam_.color_b, end);
    let whole_ = min(half_width / least, 1.);
    if beam_.more.x == 3. || beam_.more.x == 4. { out.color.a *= whole_; } else { out.color *= whole_; }
    out.long = mix(beam_.more.z, beam_.more.w, end);
    let d = view_dir;
    out.sun = vec4f(dot(s.sun.xyz, out_), -dot(s.sun.xyz, d), dot(s.sun.xyz, d), 1.);
    // Flames and tracers shine by themselves.
    if beam_.more.x == 2. || beam_.more.x == 3. || beam_.more.x == 4. { out.sun.w = cloud_shadow(at + s.eye.xyz); }
    out.more = beam_.more;
    out.clear = clear_view(at);
    return out;
}

@fragment fn streak(in: Streak) -> @location(0) vec4f { return streak_itself(in) * in.clear; }

// Light that a rope of tiny drops throws at the eye. `c` is where across it.
fn steam(sun: vec4f, c: f32, solid: f32) -> vec3f {
    let facing = (sun.x * c + sun.y * sqrt(max(1. - c * c, 0.))) * 0.5 + 0.5;
    // Bright rims against the sun, where it is thin.
    let ahead = pow(max(sun.z, 1e-5), 6.) * (1. - 0.75 * solid) * 1.5;
    return s.sunlight.rgb * sun.w * (0.12 + facing * 0.32 + ahead) + sky_ambient(vec3f(0., 0.6, 0.)) * 0.95;
}

fn streak_itself(in: Streak) -> vec4f {
    let far = max(length(in.near), 1e-4);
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
        let beads = pow(max(cos(along * 25. - 0.6), 1e-5), 3.) * (1. - along);
        let core = pow(max(1. - narrow, 1e-5), 1.6);
        let veil = vec3f(0.42, 0.55, 1.9) * pow(max(1. - narrow, 1e-5), 0.8) * 0.55 * (1. - along);
        let fire = vec3f(9., 4.1, 1.7) * core * pow(max(1. - along, 1e-5), 1.7);
        let bead = vec3f(10., 7.4, 5.6) * beads * pow(max(1. - narrow * 1.7, 1e-5), 1.3);
        return vec4f((veil + fire + bead) * flicker * in.color.rgb * thin, 0.);
    }
    if kind == 2 {
        // Vapour: soft, lit by the sun, with warm rocket-motor glow right behind fresh missile exhaust.
        let at = in.near + s.eye.xyz;
        let wisps = puff(at / 31.) * 0.6 + puff(at / 9.) * 0.4;
        let soft = pow(max(1. - across, 1e-5), 1.3) * smoothstep(0.22, 0.62, wisps + (1. - across) * 0.16);
        let a = max(in.color.a, 0.) * soft * smoothstep(3., 16., far);
        let fresh = smoothstep(32., 1., in.long) * smoothstep(0.2, 0.8, in.color.a);
        let motor = vec3f(4.6, 1.85, 0.52) * fresh * (1. - across * 0.55);
        let trail_lit = steam(in.sun, in.uv.y, a) + lamplight_omni(in.near) * 0.65;
        return vec4f(mix(sky(in.near / far), in.color.rgb * 0.68 * trail_lit + motor, thin) * a, a);
    }
    if kind == 3 {
        // Thick oily wreckage smoke ribbon with an incandescent flame core behind burning debris.
        let at = in.near + s.eye.xyz;
        let wisps = puff(at / 19.) * 0.55 + puff(at / 6.5) * 0.45;
        let soft = pow(max(1. - across, 1e-5), 0.85) * smoothstep(0.16, 0.58, wisps + (1. - across) * 0.24);
        let a = clamp(max(in.color.a, 0.) * soft * smoothstep(2.5, 14., far), 0., 1.);
        let core_mask = smoothstep(48., 2., in.long) * pow(max(1. - across, 1e-5), 1.8) * smoothstep(0.15, 0.6, in.color.a);
        let flame_core = vec3f(6.8, 1.9, 0.20) * core_mask;
        let trail_lit = steam(in.sun, in.uv.y, a) * 0.55 + lamplight_omni(in.near) * 0.85;
        let rgb = in.color.rgb * trail_lit + flame_core;
        return vec4f(mix(sky(in.near / far), rgb, thin) * a, a);
    }
    if kind == 6 {
        // Blazing velocity-stretched magnesium/shrapnel streak.
        let along = clamp(in.uv.x, 0., 1.);
        let core = pow(max(1. - across, 1e-5), 2.1);
        let tail = pow(max(along, 1e-5), 0.65) * (1. - smoothstep(0.92, 1.0, along) * 0.35);
        let head = pow(max(along, 1e-5), 4.0) * pow(max(1. - across, 1e-5), 3.0) * 1.8;
        return vec4f((in.color.rgb * tail + vec3f(15., 11., 5.2) * head) * core * thin, 0.);
    }
    if kind == 4 {
        // A vortex: a thin core inside of a faint rope of air that turns around it. Later the rope
        // comes apart into two strands, and holes tear it up.
        let old = clamp(in.color.x, 0., 1.);
        let c = clamp(in.uv.y, -1., 1.);
        let width = 0.14 + 0.95 * pow(max(old, 1e-5), 0.7);
        // From far away the strands are too fine to see.
        let fine = smoothstep(2.5, 9., width / max(far * s.lens.w, 1e-6));
        let uneven = puff(vec3f(in.long / 61., in.more.y, 0.2)) * 16.;
        let turn = in.long * 1.5 + uneven - s.eye.w * 8. + in.more.y;
        // The rope seen from outside: grooves on its near side, and through it those on the far one.
        let round_ = asin(c * 0.98);
        let grooves = vec2f(cos(turn - round_), cos(turn + round_)) * 0.5 + 0.5;
        let rope = exp(-c * c * 2.2) * (0.10 + dot(grooves * grooves, vec2f(0.40, 0.16)));
        let core = exp(-c * c / mix(0.022, 0.12, old));
        let x = vec2f(sin(turn), -sin(turn)) * 0.58;
        let strands = exp(-(c - x) * (c - x) / 0.055) * (vec2f(cos(turn), -cos(turn)) * 0.3 + 0.7);
        let near_ = mix(rope + core * 0.9, (strands.x + strands.y) * 0.75 + rope * 0.5, smoothstep(0.08, 0.55, old));
        let body = mix(exp(-c * c * 3.) * 0.55, near_, fine);
        let torn = puff(vec3f(in.long / 23., c * 0.09 + in.more.y, s.eye.w * 0.05)) * 0.6 + puff(vec3f(in.long / 6.1, c * 0.2, in.more.y)) * 0.4;
        let whole_ = smoothstep(-0.12, 0.16, torn - mix(0.22, 0.60, old));
        let a = 1. - exp(-max(body * whole_ * max(in.color.a, 0.) * 1.25, 0.));
        let edge = (1. - across * across) * smoothstep(1.5, 8., far);
        let c2 = steam(in.sun, c, a * edge);
        return vec4f(mix(sky(in.near / far), c2, thin) * a * edge, a * edge);
    }
    if kind == 5 {
        // 3D rain / snow streaks dynamically lit by sunlight, sky, lightning, explosions & portals!
        let soft = pow(max(1. - across, 1e-5), 1.4);
        let lit = (s.sunlight.rgb * 0.25 + sky_ambient(vec3f(0., 1., 0.)) * 0.85 + lamplight_omni(in.near) * 2.2 + BOLT * s.core.w * 2.2);
        return vec4f(in.color.rgb * lit * soft * thin, 0.);
    }
    let soft = pow(max(1. - across, 1e-5), 1.5);
    return vec4f(in.color.rgb * soft * thin, 0.);
}
