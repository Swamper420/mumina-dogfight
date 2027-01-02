// Close-up GPU-instanced ground cover: meadow grass, wildflowers, forest ferns/bilberry,
// coastal/river reeds, autumn amber sedges, and frosted winter stems.
// Zero extra VRAM — reads only existing @group(0) scene textures and @group(1) summer albedo.

@group(0) @binding(14) var streets: texture_2d<f32>;
@group(1) @binding(1) var summer: texture_2d<f32>;

struct Blade {
    @builtin(position) at: vec4f,
    @location(0) color: vec3f,
    @location(1) near: vec3f,
    @location(2) uv: vec2f,       // x: across blade (0..1), y: root to tip (0..1)
    @location(3) tip_col: vec3f,  // wildflower / seed-head tip tint
    @location(4) @interpolate(flat) info: vec4f, // x: flower/seed flag, y: sun_vis, z: kind (0=grass,1=fern,2=reed), w: burnt
}

fn street_data(i: i32) -> vec4i {
    return vec4i(round(textureLoad(streets, vec2i(i % 1024, i / 1024), 0) * 255.));
}

fn street_point(i: i32) -> vec2f {
    let v = street_data(i);
    let xy = v.xz + 256 * v.yw;
    return vec2f(select(xy, xy - 65536, xy >= vec2i(32768))) * 0.5;
}

// Returns 0 = open ground, 1 = garden/yard lawn, 2 = paved road/rail/driveway/apron, 3 = road verge.
fn streets_class(p: vec2f) -> i32 {
    let tile = vec2i(floor(p / 64.)) + 256;
    if tile.x < 0 || tile.y < 0 || tile.x >= 512 || tile.y >= 512 { return 0; }
    let header = street_data(tile.y * 512 + tile.x);
    if header.w == 0 { return 0; }
    let first = header.x + header.y * 256 + header.z * 65536;
    var yard = 0;
    var verge = false;
    for (var k = 0; k < header.w; k++) {
        let i = first + k * 3;
        let a = street_point(i);
        let b = street_point(i + 1);
        let info = street_data(i + 2);
        let delta = b - a;
        let span = max(length(delta), 0.1);
        let axis = delta / span;
        let t = dot(p - a, axis);
        let r = f32(info.x) * 0.125;
        if info.y >= 5 {
            let boundary = max(abs(dot(p - a, vec2f(-axis.y, axis.x))) - r, abs(t - span * 0.5) - span * 0.5);
            if boundary < 0.8 {
                if info.y == 5 { yard = 1; } else { return 2; }
            }
            continue;
        }
        let dist = length(p - a - axis * clamp(t, 0., span));
        let margin = select(1.05, 0.55, info.y == 0);
        if dist < r + margin { return 2; }
        if info.y != 0 && dist < r + margin + 3.2 { verge = true; }
    }
    return select(yard, 3, yard == 0 && verge);
}

fn on_airfield(p: vec2f) -> bool {
    let turn = s.field.z;
    let q = p - s.field.xy;
    if dot(q, q) > 1520. * 1520. { return false; }
    let cs = cos(turn);
    let sn = sin(turn);
    let across = q.x * cs - q.y * sn;
    let along = q.x * sn + q.y * cs;
    let ax = abs(across);
    let az = abs(along);
    if ax < 32. && az < 1305. { return true; }
    if abs(across - 120.) < 13. && az < 1205. { return true; }
    if abs(across - 205.) < 68. && az < 425. { return true; }
    if abs(across - 75.) < 48. && (az < 14. || abs(az - 1000.) < 14.) { return true; }
    return false;
}

fn on_inland_base(p: vec2f) -> bool {
    if carriers() { return false; }
    for (var i = 0; i < 2; i++) {
        let base = s.bases[i];
        let q = p - base.xy;
        if dot(q, q) > 390. * 390. { continue; }
        let cs = cos(base.z);
        let sn = sin(base.z);
        let x = q.x * cs - q.y * sn;
        let z = q.x * sn + q.y * cs;
        if abs(x - 63.) < 82. && abs(z) < 187. { return true; }
        if abs(x) < 24.5 && abs(z) < 352. { return true; }
    }
    return false;
}

// Each instance is a 16x16-cell patch: block.xy = cell origin, block.z = spacing (m),
// block.w = outer fade radius (negative encodes Tier 1 mid carpet fading in from ~32..48 m).
// 256 cells * 3 crossed tapered blades * 6 verts = 4608 verts per instance.
@vertex fn sprout(@builtin(vertex_index) all: u32, @location(0) block: vec4f) -> Blade {
    var out: Blade;
    let cell_idx = all / 18u;
    let corner = all % 18u;
    let blade = corner / 6u;
    let v = corner % 6u;

    let cell = block.xy + vec2f(f32(cell_idx % 16u), f32(cell_idx / 16u));
    let r = hash2(cell + 13.7);
    let q = hash2(cell * 1.37 + 91.1);
    let at = (cell + vec2f(0.15) + r * 0.70) * block.z;

    let half_map = s.field.w * 0.49;
    if abs(at.x) > half_map || abs(at.y) > half_map {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }

    let raw_h = land_height(at);
    if raw_h <= 0.15 {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }

    // Match the close-terrain micro-displacement in land.wgsl so roots sit flush.
    let base_near = vec3f(at.x, raw_h, at.y) - s.eye.xyz;
    let far = length(base_near);
    let is_tier1 = block.w < 0.;
    let radius = max(abs(block.w), 1.);
    if far > radius || dot(base_near, s.forward.xyz) < -8. {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }
    var dist_fade = 1.;
    if is_tier1 {
        let inner_max = select(48., 48. * 0.72, s.quality.w > 0.5);
        let inner_min = inner_max * (32. / 48.);
        if far < inner_min {
            out.at = vec4f(0., 0., -1., 1.);
            return out;
        }
        dist_fade = smoothstep(inner_min, inner_max, far) * smoothstep(radius, radius * 0.55, far);
    } else {
        let fade_start = select(radius * 0.52, radius * 0.75, radius <= 52.);
        dist_fade = smoothstep(radius, fade_start, far);
    }
    if dist_fade <= 0.01 {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }

    let map = on_land(at);
    let baked = textureSampleLevel(relief, once, map, 0.);
    let slope = baked.xy * 2. - 1.;
    let ground_n = normalize(vec3f(slope.x, sqrt(max(1. - dot(slope, slope), 0.02)), slope.y));
    if ground_n.y < 0.72 {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }

    // In winter only sparse frosted dry sedges poke out of the snow.
    if winter() && q.x < 0.64 {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }

    // Skip water/shore edges on valleys and sample summer photo strictly on valleys.
    var shore = 1.;
    var photo = vec3f(0.);
    var is_valley = valley();
    if is_valley {
        let rgb = textureSampleLevel(summer, once, clamp(map, vec2f(0.001), vec2f(0.999)), 0.);
        photo = rgb.rgb;
        shore = rgb.a;
        if shore < 0.51 {
            out.at = vec4f(0., 0., -1., 1.);
            return out;
        }
    }

    // Skip high alpine snowline in non-winter seasons.
    let snow_alt = raw_h + (puff(vec3f(at / 1900., 0.13)) - 0.5) * 420.;
    if !winter() && snow_alt > 1060. {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }

    // Skip blast craters, char grass in the surrounding blast ring.
    var burnt = 0.;
    var blast_push = vec2f(0.);
    for (var k = 0; k < 16; k++) {
        let mark = s.scorch[k];
        if mark.z <= 0. { break; }
        let delta = base_near.xz - mark.xy;
        let d2 = dot(delta, delta);
        let clear_r = mark.z * 0.96;
        if d2 < clear_r * clear_r {
            out.at = vec4f(0., 0., -1., 1.);
            return out;
        }
        let ring_r = mark.z * 1.95;
        if d2 < ring_r * ring_r {
            let d = sqrt(d2);
            let ring = 1. - smoothstep(clear_r, ring_r, d);
            burnt = max(burnt, ring);
            blast_push += (delta / max(d, 0.1)) * ring * 0.55;
        }
    }

    // Skip paved runways, taxiways, aprons, roads, rail beds, driveways & paved yards.
    if on_airfield(at) || on_inland_base(at) {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }
    let st = streets_class(at);
    if st == 2 {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }

    // Classify ground cover biome.
    let wood = baked.a;
    let is_reed = (is_valley && shore < 0.82) || (!is_valley && raw_h < 2.2);
    let is_fern = !is_reed && wood > 0.08 && st == 0;
    let is_bilberry = is_fern && q.x < 0.34;
    let is_cattail = is_reed && blade == 0u && q.x > 0.44;
    let is_plume = is_reed && !is_cattail && q.y > 0.48;
    let kind = select(select(0., 1., is_fern), 2., is_reed);

    // Pre-pick wildflower species on meadows/clearings (boosted on Finnish road verges st == 3).
    let flower_chance = select(0.84, 0.52, st == 3);
    var flower_id = 0.;
    if !winter() && !autumn() && !is_reed && !is_fern && st != 1 && blade == 0u && q.y > flower_chance && raw_h < 680. {
        let pick = fract(r.y * 7.13 + q.x * 3.17);
        if pick < 0.40 {
            flower_id = 1.; // Oxeye daisy
        } else if pick < 0.74 {
            flower_id = 2.; // Buttercup
        } else {
            flower_id = 3.; // Fireweed (maitohorsma)
        }
    }

    // Slight height offset to match land.wgsl close-terrain micro-displacement.
    var h = raw_h;
    if h > 2. {
        let micro = (puff(vec3f(at / 26., 0.37)) - 0.5) * 1.35;
        h += micro * smoothstep(450., 60., far);
    }

    // Per-blade geometry in local tuft space.
    let quad_u = array<f32, 6>(0., 1., 1., 0., 1., 0.)[v];
    let quad_v = array<f32, 6>(0., 0., 1., 0., 1., 1.)[v];
    let br = hash2(cell * 2.11 + vec2f(f32(blade) * 17.3, 5.7));

    let angle = r.x * 2. * PI + f32(blade) * (PI / 3.) + (br.x - 0.5) * 0.42;
    let side = vec2f(cos(angle), sin(angle));
    let out_dir = vec2f(-side.y, side.x) * select(-1., 1., br.y > 0.5);

    // Height, width, taper & lean per biome.
    let patch_var = puff(vec3f(at / 19., 0.53));
    var blade_h = mix(0.28, 0.58, br.y * 0.65 + patch_var * 0.35);
    var base_w = mix(0.065, 0.115, br.x);
    var tip_w = base_w * 0.18;
    var lean = mix(0.08, 0.24, br.x);
    var flex = 1.0;

    if st == 1 {
        // Neat garden lawn.
        blade_h *= 0.62;
        base_w *= 0.85;
        lean *= 0.65;
    } else if is_reed {
        blade_h = mix(0.88, 1.62, br.y * 0.6 + patch_var * 0.4);
        base_w = mix(0.048, 0.078, br.x);
        tip_w = base_w * 0.22;
        if is_cattail {
            // Wider quad holds slender stalk + plump velvety cattail head carved in fragment shader.
            base_w = mix(0.115, 0.145, br.x);
            tip_w = base_w * 0.88;
        } else if is_plume {
            tip_w = base_w * 1.35;
        }
        lean = mix(0.16, 0.38, br.x);
        flex = 1.45;
    } else if is_fern {
        if is_bilberry {
            blade_h = mix(0.24, 0.46, br.y * 0.6 + patch_var * 0.4);
            base_w = mix(0.16, 0.24, br.x);
            tip_w = base_w * 0.78;
            lean = mix(0.14, 0.32, br.y);
            flex = 0.55;
        } else {
            blade_h = mix(0.38, 0.76, br.y * 0.6 + patch_var * 0.4);
            base_w = mix(0.24, 0.38, br.x);
            // Lance-shaped frond envelope carved into paired leaflets in blade_ink.
            tip_w = base_w * 0.88;
            lean = mix(0.24, 0.48, br.y);
            flex = 0.72;
        }
    } else if flower_id > 0.5 {
        // Widen wildflower quads so daisy/buttercup/fireweed blossom clusters read crisply.
        blade_h = select(mix(0.38, 0.66, br.y), mix(0.62, 1.02, br.y), flower_id > 2.5);
        base_w = select(0.19, 0.18, flower_id > 2.5);
        tip_w = select(0.26, 0.22, flower_id > 2.5);
        lean = mix(0.06, 0.18, br.x);
    }
    if winter() {
        blade_h *= 0.70;
        base_w *= 0.62;
        tip_w *= 0.62;
    }
    // Slight tier balance + distance width boost prevents shimmer near the horizon.
    let tier_w = select(0.92, 1.15, is_tier1);
    let width_aa = (1. + smoothstep(28., radius, far) * 0.85) * tier_w;
    let width = mix(base_w, tip_w, pow(quad_v, 0.85)) * width_aa;
    blade_h *= dist_fade;

    // Gentle wind gust wave + dynamic jet downwash from low-flying aircraft (`s.stirs`).
    let world_tuft = vec3f(at.x, h, at.y);
    var wash = 0.;
    var wash_push = vec2f(0.);
    for (var k = 0; k < 8; k++) {
        let st_pos = s.stirs[k * 2];
        let st_vel = s.stirs[k * 2 + 1];
        if st_pos.w <= 0. || st_vel.w == 0. { continue; }
        let dist = length(world_tuft - st_pos.xyz);
        let hit = smoothstep(105., 16., dist);
        if hit > 0. {
            wash = max(wash, hit);
            wash_push += normalize(world_tuft.xz - st_pos.xz + vec2f(0.01)) * hit * 0.78;
        }
    }

    let t = s.eye.w;
    let gust = puff(vec3f(at / 44. - vec2f(0.16, 0.08) * t, 0.27));
    let sway_phase = t * (1.75 + r.x * 0.85) + dot(at, vec2f(0.19, 0.13));
    let breeze = sin(sway_phase) * 0.09 + (gust - 0.38) * 0.32;
    let flutter = sin(t * 14. + dot(at, vec2f(1.3, 0.9)) + f32(blade) * 2.1) * 0.16 * wash;
    let wind_dir = vec2f(0.86, 0.51);
    let bend_vec = (out_dir * lean + wind_dir * breeze * flex + wash_push + blast_push) * blade_h
        + wind_dir * flutter * blade_h;
    let v2 = quad_v * quad_v;
    let flatten = min(length(wash_push), 0.75) * 0.36;

    // Slight radial offset from cell center so the 3 crossed blades form a full clump.
    let spread = select(0.11, 0.16, is_fern);
    let root_xz = at + out_dir * spread * (0.4 + 0.6 * br.x);
    let local_xz = side * (quad_u - 0.5) * width + bend_vec * v2;
    let world_y = h - 0.06 + blade_h * quad_v * (1. - flatten * v2);
    let near = vec3f(root_xz.x + local_xz.x, world_y, root_xz.y + local_xz.y) - s.eye.xyz;

    // Biome + seasonal tinting.
    var col: vec3f;
    var tip_col = vec3f(0.);
    var has_flower = 0.;
    if winter() {
        // Frosted dry sedges/stems poking out of Arctic snow.
        col = mix(vec3f(0.22, 0.19, 0.13), vec3f(0.46, 0.43, 0.34), patch_var);
        col = mix(col, vec3f(0.68, 0.76, 0.84), 0.38 * quad_v);
    } else if is_reed {
        if autumn() {
            col = mix(vec3f(0.22, 0.16, 0.055), vec3f(0.36, 0.25, 0.075), patch_var * 0.6 + br.y * 0.4);
        } else {
            col = mix(vec3f(0.10, 0.142, 0.038), vec3f(0.23, 0.21, 0.068), patch_var * 0.5 + br.x * 0.5);
        }
        if is_cattail {
            has_flower = 1.;
            tip_col = vec3f(0.115, 0.058, 0.026); // Velvety dark brown cattail/bulrush head
        } else if is_plume {
            has_flower = 2.;
            tip_col = select(vec3f(0.38, 0.30, 0.15), vec3f(0.44, 0.32, 0.16), autumn());
        }
    } else if is_fern {
        if is_bilberry {
            has_flower = -1.;
            if autumn() {
                // Iconic Finnish autumn crimson-ruby bilberry understory (ruska).
                col = mix(vec3f(0.18, 0.042, 0.020), vec3f(0.32, 0.085, 0.022), patch_var * 0.55 + r.y * 0.45);
            } else {
                col = mix(vec3f(0.022, 0.062, 0.026), vec3f(0.052, 0.108, 0.032), patch_var * 0.55 + br.y * 0.45);
            }
        } else if autumn() {
            col = mix(vec3f(0.095, 0.072, 0.024), vec3f(0.24, 0.125, 0.028), patch_var * 0.55 + r.y * 0.45);
        } else {
            col = mix(vec3f(0.030, 0.078, 0.018), vec3f(0.078, 0.138, 0.028), patch_var * 0.55 + br.y * 0.45);
        }
    } else {
        // Meadows, fields, verges & lawns.
        let meadow_base = select(
            mix(vec3f(0.058, 0.112, 0.022), vec3f(0.135, 0.168, 0.036), patch_var * 0.65 + r.y * 0.35),
            mix(vec3f(0.24, 0.165, 0.034), vec3f(0.34, 0.235, 0.052), patch_var * 0.65 + r.y * 0.35),
            autumn(),
        );
        if is_valley && !autumn() {
            // Harmonize tightly with the surveyed valley ground albedo beneath each tuft.
            let tint = clamp(photo * 1.15, vec3f(0.03, 0.05, 0.015), vec3f(0.32, 0.34, 0.16));
            col = mix(meadow_base, tint, 0.62);
        } else if is_valley && autumn() {
            let luma = dot(photo, vec3f(0.3, 0.55, 0.15));
            col = meadow_base * clamp(0.62 + luma * 3.2, 0.65, 1.35);
        } else {
            col = meadow_base;
        }
        if st == 1 && !autumn() {
            col = mix(col, vec3f(0.072, 0.135, 0.028), 0.55);
        }
        if flower_id > 0.5 {
            has_flower = flower_id;
            if flower_id < 1.5 {
                // Oxeye daisy white petals.
                tip_col = vec3f(0.86, 0.84, 0.76);
            } else if flower_id < 2.5 {
                // Golden buttercup.
                tip_col = vec3f(0.88, 0.66, 0.08);
            } else {
                // Magenta-purple fireweed (maitohorsma).
                tip_col = vec3f(0.68, 0.19, 0.56);
            }
        }
    }

    // Scorched/charred turf near blast rings.
    col = mix(col, vec3f(0.022, 0.019, 0.015), burnt * 0.92);
    tip_col = mix(tip_col, vec3f(0.022, 0.019, 0.015), burnt);

    // Terrain-matched lighting with baked daylight, wide shadows, self shadow & cloud shadows.
    let n = normalize(mix(ground_n, vec3f(0., 1., 0.), 0.65));
    let lit = textureSampleLevel(daylight, once, map, 0.);
    let sun_vis = lit.r * deep_shadow(near, 1) * wide_shadow(near, n) * cloud_shadow(near + s.eye.xyz);
    let sun_term = sun_vis * max(dot(n, s.sun.xyz) * 0.72 + 0.28, 0.);
    let shade_col = s.sunlight.rgb * sun_term + sky_ambient(n) * lit.g + lamplight(near, n);

    out.color = col * shade_col * (0.85 + 0.30 * br.x);
    out.tip_col = tip_col * (s.sunlight.rgb * sun_vis * 0.92 + sky_ambient(vec3f(0., 1., 0.)) * lit.g + lamplight(near, n));
    out.near = near;
    out.uv = vec2f(quad_u, quad_v);
    out.info = vec4f(has_flower, sun_vis, kind, burnt);
    out.at = s.view * vec4f(near, 1.);
    return out;
}

@fragment fn blade_ink(in: Blade) -> @location(0) vec4f {
    let far = max(length(in.near), 0.001);
    let view_dir = in.near / far;
    let t = in.uv.y;
    let across = abs(in.uv.x - 0.5) * 2.; // 0 at central axis, 1 at quad edge
    let far_keep = smoothstep(32., 105., far);
    let kind = in.info.z;
    let flag = in.info.x;

    // Tapered leaf edge softness & subtle central rib contrast.
    var rib = 1. - 0.14 * (1. - smoothstep(0., 0.35, across));
    var ao = mix(0.32, 1.18, smoothstep(0., 0.92, t));
    var c = in.color * ao * rib;

    if kind > 0.5 && kind < 1.5 {
        // Forest undergrowth: serrated pinnate fern fronds or mossy bilberry tufts.
        ao = mix(0.24, 1.12, smoothstep(0., 0.9, t));
        if flag < -0.5 {
            // Compact forked bilberry shrublet with rounded alternating leaves.
            let twig_phase = t * 5.0 - across * 0.55;
            let leaf_lobe = sin(clamp(fract(twig_phase), 0., 1.) * PI);
            let env = sin(clamp(t, 0.05, 0.98) * PI * 0.92);
            let edge = mix(env * (0.35 + 0.72 * leaf_lobe), env * 0.95, far_keep * 0.65);
            let stem = across < mix(0.10, 0.18, far_keep) && t < 0.88;
            if t > 0.08 && across > edge && !stem { discard; }
            c = in.color * ao * (0.90 + 0.22 * leaf_lobe);
        } else {
            // Serrated/feathered pinnate fern frond: paired lateral leaflets along central rachis.
            let env = sin(pow(clamp(t, 0.02, 0.99), 0.68) * PI);
            let pinna_phase = (t - 0.10) * 8.5 - across * 0.42;
            let lp = fract(pinna_phase);
            let leaflet_w = abs(lp - 0.5) * 2.; // 0 along leaflet midrib, 1 at gap
            let serrate = 0.05 * sin(across * 22.);
            let half_pinna = mix(0.68 * (1. - across * 0.30) + serrate, 0.96, far_keep * 0.72);
            let in_leaflet = leaflet_w < half_pinna && across < mix(env * 1.04, env * 0.98, far_keep * 0.5);
            let rachis = across < mix(0.08, 0.16, far_keep) && t < 0.96;
            if t > 0.10 && !in_leaflet && !rachis { discard; }
            let pinna_shade = mix(0.76, 1.18, smoothstep(0.0, 0.75, 1. - leaflet_w));
            rib = 1. - 0.18 * (1. - smoothstep(0., 0.14, across));
            c = in.color * ao * rib * pinna_shade;
        }
    } else if kind > 1.5 {
        // Shoreline reeds: plump velvety brown cattail heads or feathery plumes.
        if flag > 0.5 && flag < 1.5 {
            let stalk_w = mix(0.20, 0.34, far_keep);
            if t < 0.61 {
                if across > stalk_w { discard; }
                c = in.color * ao * rib;
            } else if t <= 0.89 {
                let ht = (t - 0.61) / 0.28;
                let cap = pow(max(sin(clamp(ht, 0.001, 0.999) * PI), 0.), 0.26);
                let head_w = mix(0.86, 0.94, far_keep) * cap;
                if across > head_w { discard; }
                // Soft cylindrical velvety shading across the dark brown seed head.
                let cyl = sqrt(max(1. - (across / max(head_w, 0.05)) * (across / max(head_w, 0.05)), 0.08));
                let velvet = 0.80 + 0.38 * cyl + 0.14 * sin(t * 95. + in.uv.x * 24.);
                let rim = smoothstep(0.65, 1.0, across / max(head_w, 0.05)) * 0.22;
                c = in.tip_col * velvet * (1. + rim) * mix(0.86, 1.06, ht);
            } else {
                // Slender dry tan spike poking out above the cattail head.
                if across > mix(0.11, 0.24, far_keep) { discard; }
                c = in.tip_col * vec3f(2.1, 1.9, 1.5) * mix(0.85, 1.15, t);
            }
        } else if flag >= 1.5 {
            let start = 0.68;
            if t >= start {
                let pt = (t - start) / (1. - start);
                let plume_env = sin(clamp(pt, 0.02, 0.99) * PI * 0.92);
                let feather = 0.72 + 0.28 * sin(pt * 28. - across * 5.);
                if across > mix(plume_env * feather, plume_env, far_keep * 0.7) { discard; }
                c = mix(c, in.tip_col * (0.85 + 0.30 * feather), smoothstep(start, start + 0.10, t));
            }
        }
    } else if flag > 0.5 {
        // Crisp Finnish wildflower blossom clusters at blade tips (softly blended past 45-72 m).
        let flower_fade = smoothstep(72., 20., far);
        let grass_col = in.color * ao * rib;
        if flag < 1.5 {
            // Oxeye daisy: crisp white radial petals with golden-yellow center disc.
            if t > 0.68 {
                let p = vec2f((in.uv.x - 0.5) * 2., (t - 0.85) / 0.15);
                let rad = length(p);
                let ang = atan2(p.y, p.x);
                let petals = 0.76 + 0.22 * cos(ang * 9.);
                let stem = across < mix(0.13, 0.24, far_keep) && t < 0.84;
                if rad > mix(petals, 0.98, far_keep * 0.7) && !stem { discard; }
                if rad <= mix(petals, 0.98, far_keep * 0.7) {
                    let disc = 1. - smoothstep(0.24, 0.36, rad);
                    let petal_col = in.tip_col * (0.88 + 0.18 * cos(ang * 9.));
                    let center_col = in.tip_col * vec3f(1.02, 0.74, 0.08);
                    c = mix(grass_col, mix(petal_col, center_col, disc), flower_fade);
                }
            } else if across > mix(0.14, 0.28, far_keep) {
                discard;
            }
        } else if flag < 2.5 {
            // Golden buttercup: tight cluster of 5-petal bright yellow blooms.
            if t > 0.72 {
                let p = vec2f((in.uv.x - 0.5) * 2., (t - 0.86) / 0.14);
                let rad = length(p);
                let ang = atan2(p.y, p.x);
                let petals = 0.74 + 0.24 * cos(ang * 5.);
                let stem = across < mix(0.13, 0.24, far_keep) && t < 0.84;
                if rad > mix(petals, 0.98, far_keep * 0.7) && !stem { discard; }
                if rad <= mix(petals, 0.98, far_keep * 0.7) {
                    let throat = 1. - smoothstep(0.12, 0.32, rad);
                    c = mix(grass_col, in.tip_col * mix(1.06, 0.62, throat), flower_fade);
                }
            } else if across > mix(0.14, 0.28, far_keep) {
                discard;
            }
        } else {
            // Fireweed (maitohorsma): tall magenta-purple raceme spike of paired blossoms.
            let spike_start = 0.54;
            if t > spike_start {
                let st = (t - spike_start) / (1. - spike_start);
                let env = (1. - st * 0.72) * (0.55 + 0.45 * sin(clamp(st, 0., 1.) * PI));
                let floret_phase = st * 6.5 - across * 0.35;
                let lobe = abs(fract(floret_phase) - 0.5) * 2.;
                let blossom = lobe < mix(0.68, 0.95, far_keep * 0.65) && across < mix(env * 1.05, env, far_keep * 0.5);
                let stem = across < mix(0.14, 0.24, far_keep) && t < 0.96;
                if !blossom && !stem { discard; }
                c = select(c, mix(grass_col, in.tip_col * mix(0.76, 1.18, 1. - lobe * 0.6), flower_fade), blossom);
            } else if across > mix(0.16, 0.28, far_keep) {
                discard;
            }
        }
    }

    // Backlit sun subsurface translucency when looking toward the sun through blades.
    let back = pow(max(dot(view_dir, s.sun.xyz), 0.), 3.2);
    let trans_col = select(vec3f(0.18, 0.24, 0.045), vec3f(0.30, 0.22, 0.06), autumn());
    let trans = select(trans_col, vec3f(0.32, 0.34, 0.36), winter());
    c += trans * s.sunlight.rgb * in.info.y * back * (0.35 + 0.65 * t) * (1. - in.info.w * 0.9) * 0.85;

    return vec4f(haze(c, view_dir, far), 1.);
}
