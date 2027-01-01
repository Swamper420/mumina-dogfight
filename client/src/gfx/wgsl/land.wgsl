struct Ground {
    @builtin(position) at: vec4f,
    @location(0) near: vec3f,
}

// A square piece of land: corner, size, and how far away it is still drawn this finely.
@vertex fn shape(@location(0) grid: vec2f, @location(1) piece: vec4f) -> Ground {
    var at = piece.xy + grid * piece.z / 32.;
    // Points in between slide to their neighbours before the next coarser piece takes over.
    let h = land_height(at);
    let far = length(vec3f(at.x, h, at.y) - s.eye.xyz);
    let slide = clamp((far / piece.w - 0.72) / 0.25, 0., 1.);
    at -= fract(grid * 0.5) * 2. * slide * piece.z / 32.;
    // Keep the banks above water even when the mesh is coarse. Draw the river
    // by the full land-cover mask below, so its bends survive at distance.
    let height = max(land_height(at), select(-200., 0.15, valley()));
    let near = vec3f(at.x - s.eye.x, height - s.eye.y, at.y - s.eye.z);
    return Ground(s.view * vec4f(near, 1.), near);
}

const SAND = 0;
const GRASS = 1;
const MEADOW = 2;
const CLIFF = 3;
const SNOW = 4;

// Three-scale detail sampling (macro + medium + rotated ultra-close micro) hides tiling completely
// and keeps the ground razor-sharp even 10 metres off the deck.
fn layer(uv: vec2f, dx: vec2f, dy: vec2f, which: i32, far_blend: f32, close_blend: f32) -> vec3f {
    let wide = textureSampleGrad(ground, tiles, uv.yx * 0.093 + 0.37, which, dx.yx * 0.093, dy.yx * 0.093).rgb;
    if far_blend >= 1. { return wide; }
    let mid = textureSampleGrad(ground, tiles, uv, which, dx, dy).rgb;
    var detail = mid;
    if close_blend > 0.01 {
        let rot = mat2x2f(0.80, -0.60, 0.60, 0.80);
        let micro_uv = (rot * uv) * 4.8 + vec2f(0.19, 0.73);
        let micro = textureSampleGrad(ground, tiles, micro_uv, which, (rot * dx) * 4.8, (rot * dy) * 4.8).rgb;
        let m_lum = dot(micro, vec3f(0.333));
        // High-pass micro-grain modulation preserves true macro color while adding crisp close-up texture.
        detail = mid * mix(1., clamp(0.62 + m_lum * 0.88, 0.55, 1.48), close_blend * 0.72);
    }
    return mix(detail * (0.45 + 1.1 * wide.g / max(dot(wide, vec3f(0.33)), 0.05) * dot(wide, vec3f(0.6))), wide, far_blend);
}

fn bump(uv: vec2f, dx: vec2f, dy: vec2f, which: i32, close_blend: f32) -> vec2f {
    if max(dot(dx, dx), dot(dy, dy)) > 0.25 { return vec2f(0.); }
    var b = textureSampleGrad(bumps, tiles, uv, which, dx, dy).rg * 2. - 1.;
    if close_blend > 0.01 {
        let rot = mat2x2f(0.80, -0.60, 0.60, 0.80);
        let m_dx = (rot * dx) * 4.8;
        let m_dy = (rot * dy) * 4.8;
        if max(dot(m_dx, m_dx), dot(m_dy, m_dy)) < 0.30 {
            let mb = textureSampleGrad(bumps, tiles, (rot * uv) * 4.8 + vec2f(0.19, 0.73), which, m_dx, m_dy).rg * 2. - 1.;
            // Rotate micro-normal back into world tangent frame.
            let rot_inv = mat2x2f(0.80, 0.60, -0.60, 0.80);
            b += (rot_inv * mb) * close_blend * 0.62;
        }
    }
    return b;
}

struct Paved {
    color: vec3f,
    paved: f32,
    glow: vec3f,
}

// The airfield: concrete, asphalt, paint and night flood pools, by metres across and along the runway.
fn airfield(p: vec2f, pixel: vec2f, color: vec3f) -> Paved {
    let turn = s.field.z;
    let q = p - s.field.xy;
    let across = q.x * cos(turn) - q.y * sin(turn);
    let along = q.x * sin(turn) + q.y * cos(turn);
    if abs(across) > 330. || abs(along) > 1500. { return Paved(color, 0., vec3f(0.)); }
    let soft = max(length(pixel) * 0.6, 0.05);
    let box = vec2f(abs(across), abs(along));
    var c = color;
    let inside = 1. - smoothstep(-soft, soft, max(box.x - 30., box.y - 1300.));
    let taxi = 1. - smoothstep(-soft, soft, max(abs(across - 120.) - 11., box.y - 1200.));
    let apron = 1. - smoothstep(-soft, soft, max(abs(across - 205.) - 65., abs(along) - 420.));
    var links = 1.;
    for (var i = -1; i <= 1; i++) {
        links = min(links, smoothstep(-soft, soft, max(abs(along - f32(i) * 1000.) - 12., abs(across - 75.) - 46.)));
    }
    let concrete = max(max(taxi, apron), 1. - links);
    let paved = max(inside, concrete);
    let worn = 0.75 + 0.5 * puff(vec3f(p / 90., 0.2));
    c = mix(c, vec3f(0.20, 0.20, 0.195) * worn, concrete);
    c = mix(c, vec3f(0.055, 0.057, 0.06) * worn, inside);
    let dash = step(0.5, fract(along / 60.)) * (1. - smoothstep(0.45, 0.45 + soft, abs(across)));
    let side = 1. - smoothstep(0.4, 0.4 + soft, abs(box.x - 27.));
    // Rubber where planes touch down, oil in the middle, seams between slabs and patches of new tar.
    let touch = exp(-pow((box.y - 960.) / 150., 2.));
    let rubber = touch * smoothstep(0.30, 0.75, puff(vec3f(across / 5., along / 260., 0.6)) + 0.12) * smoothstep(13., 4., abs(box.x - 4.5));
    c = mix(c, vec3f(0.018), inside * clamp(rubber * 1.3, 0., 0.85));
    let near = 1. - smoothstep(0.1, 0.7, soft);
    if near > 0. {
        let slab = abs(fract(vec2f(across, along) / 7.5) - 0.5);
        let seam = smoothstep(0.488, 0.496, max(slab.x, slab.y));
        c *= 1. - seam * near * 0.35 * concrete;
        let patch_ = hash2(floor(vec2f(across / 9., along / 31.)));
        c *= 1. - inside * near * 0.28 * step(0.82, patch_.x) * step(0.35, fract(along / 31.));
        // Fine asphalt aggregate grain close up.
        let grit = puff(vec3f(p / 1.8, 0.42));
        c *= 1. + (grit - 0.5) * 0.16 * near * paved;
    }
    let stains = smoothstep(0.62, 0.80, puff(vec3f(q / 23., 0.45)) * 0.7 + puff(vec3f(q / 7., 0.15)) * 0.3) * apron;
    c = mix(c, vec3f(0.05), stains * 0.5);
    // Yellow lines that lead planes along the taxiway, apron parking boxes, and blast-pad chevrons.
    let lead = (1. - smoothstep(0.25, 0.25 + soft, abs(across - 120.))) * taxi;
    let hold_bar = step(abs(across - 60.), 1.6) * step(0.45, fract(along / 1000. + 0.5)) * (1. - links);
    let bay_box = apron * step(abs(across - 215.), 18.) * (1. - smoothstep(0.22, 0.22 + soft, abs(fract((along + 300.) / 27.) - 0.5) * 27.));
    let chevron = inside * step(1280., box.y) * step(box.y, 1300.) * (1. - smoothstep(0.8, 0.8 + soft, abs(fract((box.y - box.x * 0.7) / 14.) - 0.5) * 14.));
    c = mix(c, vec3f(0.66, 0.45, 0.04), clamp(max(max(lead, hold_bar * 0.7), max(bay_box * 0.55, chevron * 0.75)), 0., 1.) * 0.82);
    if !winter() {
        let grass = (1. - paved) * step(box.x, 110.) * (1. - smoothstep(1200., 1300., box.y));
        c *= 1. + grass * 0.13 * (step(0.5, fract(across / 24.)) * 2. - 1.);
    }
    let keys = step(1235., box.y) * step(box.y, 1275.) * step(0.45, fract(across / 5.4)) * step(box.x, 25.);
    // Runway aiming point white blocks at 950 m.
    let aiming = step(925., box.y) * step(box.y, 985.) * step(6.5, box.x) * step(box.x, 14.5);
    c = mix(c, vec3f(0.75), inside * max(max(dash * step(box.y, 1200.), side), max(keys, aiming)) * 0.86);
    var glow = vec3f(0.);
    if s.sunlight.w > 0.05 {
        let edge_z = (fract((along + 30.) / 60.) - 0.5) * 60.;
        let edge_x = box.x - 31.;
        let edge_pool = exp(-(edge_x * edge_x + edge_z * edge_z) * 0.012) * step(box.y, 1295.);
        let thresh = exp(-pow(box.y - 1298., 2.) * 0.015) * smoothstep(32., 18., box.x);
        let pole_z = (fract((along + 330.) / 132.) - 0.5) * 132.;
        let pole_x = across - 262.;
        let apron_pool = exp(-(pole_x * pole_x * 0.0005 + pole_z * pole_z * 0.0007)) * step(box.y, 430.);
        glow = (vec3f(1.3, 0.92, 0.48) * (edge_pool * 0.55 + apron_pool * 0.45)
            + vec3f(0.32, 0.95, 0.42) * thresh * 0.55) * s.sunlight.w;
    }
    return Paved(c, paved, glow);
}

@fragment fn surface(in: Ground) -> @location(0) vec4f {
    let p = in.near + s.eye.xyz;
    let far = length(in.near);
    let d = in.near / far;
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    if p.y < -2.5 { return vec4f(vec3f(0.10, 0.16, 0.16) * s.dim.rgb, 1.); }

    let map = on_land(p.xz);
    let baked = textureSampleGrad(relief, once, map, dpx.xz / s.field.w, dpy.xz / s.field.w);

    // Sub-texel organic shoreline domain warp for real-world riverbanks (eliminates 16 m grid stairs!).
    let shore_wobble = vec2f(
        puff(vec3f(p.xz / 44., 0.17)) - 0.5,
        puff(vec3f(p.zx / 41., 0.69)) - 0.5
    ) * 10.5 + vec2f(
        puff(vec3f(p.xz / 13., 0.41)) - 0.5,
        puff(vec3f(p.zx / 12., 0.83)) - 0.5
    ) * 3.2;
    let warped_map = on_land(p.xz + shore_wobble);
    let warped_b = textureSampleLevel(relief, once, warped_map, 0.).b;
    let coarse_b = textureSampleLevel(relief, once, warped_map, 1.).b;

    if valley() && p.y < 11. && min(baked.b, warped_b) < 0.48 {
        let bank = mix(warped_b, coarse_b, 0.38);
        // Never discard (keeps AMD Windows Vulkan stable).
        if bank < 0.25 { return vec4f(water(d), 1.); }
    }

    let slope = baked.xy * 2. - 1.;
    var n = normalize(vec3f(slope.x, sqrt(max(1. - dot(slope, slope), 0.02)), slope.y));
    let patchy = puff(vec3f(p.xz / 1900., 0.13));
    let speckle = puff(vec3f(p.xz / 260., 0.63));
    let micro_n = puff(vec3f(p.xz / 28., 0.31));
    let ultra_n = puff(vec3f(p.xz / 5.5, 0.77));

    let blend = smoothstep(380., 2800., far);
    let close_blend = smoothstep(680., 120., far);
    let size = 1. / 26.;
    let flat_uv = p.xz * size;
    let fx = dpx.xz * size;
    let fy = dpy.xz * size;

    let snowline = smoothstep(960., 1230., p.y + (patchy - 0.5) * 420. + (speckle - 0.5) * 160.);
    let snowy = select(snowline, 1., winter()) * smoothstep(0.52, 0.76, n.y);
    let steep = 1. - smoothstep(0.66, 0.83, n.y + (speckle - 0.5) * 0.16);
    let sandy = select(1. - smoothstep(1.6, 6.5, p.y + (speckle - 0.5) * 5.), 0., valley());
    let dry = smoothstep(180., 760., p.y + (patchy - 0.5) * 500.);

    let base = select(GRASS, SNOW, winter());
    var c = layer(flat_uv, fx, fy, base, blend, close_blend);
    if winter() {
        // Wind-sculpted snow drifts & subtle blue snow-shadow micro-contrast.
        let drift = puff(vec3f(p.xz / vec2f(65., 185.), 0.24));
        c *= vec3f(0.90, 0.96, 1.04) * (0.84 + 0.22 * patchy + 0.14 * drift);
    } else {
        c *= vec3f(0.92, 1.0, 0.72);
    }
    if dry > 0. && !winter() {
        c = mix(c, layer(flat_uv * 0.8, fx * 0.8, fy * 0.8, MEADOW, blend, close_blend) * vec3f(0.95, 0.9, 0.85), dry);
    }
    var tilt = bump(flat_uv, fx, fy, base, close_blend).xy;

    // Triplanar fractured granite rock cliffs & glacial striations (especially Aavasaksa fell outcrops).
    if steep > 0. {
        let k = 1. / 42.;
        let x = layer(p.zy * k, dpx.zy * k, dpy.zy * k, CLIFF, blend, close_blend);
        let z = layer(p.xy * k, dpx.xy * k, dpy.xy * k, CLIFF, blend, close_blend);
        let w = abs(n.x) / (abs(n.x) + abs(n.z) + 0.001);
        let rock = mix(z, x, smoothstep(0.35, 0.65, w));
        let grey = vec3f(dot(rock, vec3f(0.35, 0.45, 0.2)));
        // Nordic granite: pink-grey mineral tint + glacial horizontal strata + vertical joint fractures.
        let strata = 0.88 + 0.20 * sin(p.y * 0.14 + puff(vec3f(p.xz / 140., 0.3)) * 5.5);
        let crack = 1. - 0.30 * smoothstep(0.74, 0.88, puff(vec3f(p.xz / 19., p.y / 65.))) * close_blend;
        let granite_tint = select(vec3f(0.98, 0.97, 1.0), vec3f(1.02, 0.96, 0.95), valley());
        var rock_col = mix(rock, grey * granite_tint, 0.70) * 0.92 * strata * crack;
        // Lichen & hardy boreal moss clinging to shallower rocky shelves.
        if !winter() && valley() {
            let moss = smoothstep(0.55, 0.78, n.y) * smoothstep(0.42, 0.70, micro_n);
            rock_col = mix(rock_col, vec3f(0.11, 0.14, 0.07) * (0.7 + 0.6 * ultra_n), moss * 0.55);
        }
        c = mix(c, rock_col, steep);
        let bx = bump(p.zy * k, dpx.zy * k, dpy.zy * k, CLIFF, close_blend);
        let bz = bump(p.xy * k, dpx.xy * k, dpy.xy * k, CLIFF, close_blend);
        tilt = mix(tilt, mix(bz, bx, w) * 1.75, steep);
    }
    if sandy > 0. && !winter() {
        let sand = layer(flat_uv, fx, fy, SAND, blend, close_blend) * vec3f(1.45, 1.3, 1.05);
        let wet = 1. - 0.45 * (1. - smoothstep(0.2, 1.6, p.y));
        c = mix(c, sand * wet, sandy);
    }
    if snowy > 0. && !winter() {
        c = mix(c, layer(flat_uv, fx, fy, SNOW, blend, close_blend) * vec3f(1.12, 1.16, 1.25), snowy);
        tilt = mix(tilt, bump(flat_uv, fx, fy, SNOW, close_blend) * 0.5, snowy);
    }

    // ---- High-Definition Multi-Species Boreal Forest Canopy & Forest Floor ----
    let distant = smoothstep(0.52, 1.02, far / s.quality.z);
    let forest_mask = baked.a * (1. - steep);
    // Under close 3D trees, replace flat green grass with rich dark pine-needle & bilberry-moss forest floor!
    if !winter() && forest_mask > 0.05 {
        let floor_needles = mix(vec3f(0.048, 0.054, 0.028), vec3f(0.088, 0.074, 0.042), micro_n) * (0.75 + 0.5 * ultra_n);
        let dapple = 0.62 + 0.52 * puff(vec3f(p.xz / 14., 0.51));
        c = mix(c, floor_needles * dapple, forest_mask * (1. - distant) * 0.72);
    }
    let wood = forest_mask * select(distant, mix(0.6, 1., distant), winter());
    // Multi-species Nordic stand mosaic: dark Norway spruce, warm Scots pine, bright silver birch clusters.
    let stand = puff(vec3f(p.xz / 340., 0.29)) * 0.68 + speckle * 0.32;
    let spruce = vec3f(0.022, 0.048, 0.021);
    let pine = vec3f(0.038, 0.068, 0.025);
    let birch = vec3f(0.068, 0.105, 0.028);
    let summer_canopy = mix(mix(spruce, pine, smoothstep(0.32, 0.56, stand)), birch, smoothstep(0.62, 0.80, stand));
    let canopy = select(summer_canopy, vec3f(0.115, 0.16, 0.19), winter());
    var crown = 0.76;
    let seen = 1. - smoothstep(0.12, 0.50, max(length(dpx.xz), length(dpy.xz)) / 8.5);
    if wood > 0.05 && seen > 0. {
        let wild = p.xz + (vec2f(puff(vec3f(p.xz / 61., 0.2)), puff(vec3f(p.zx / 53., 0.7))) - 0.5) * 34.;
        var q = wild * mat2x2f(0.84, -0.54, 0.54, 0.84) / 8.5;
        q.x += hash2(vec2f(floor(q.y), 5.)).x;
        let own = hash2(floor(q));
        let to = fract(q) - 0.5 - (own - 0.5) * 0.5;
        let round = max(1. - dot(to, to) * (4. + 6. * own.x), 0.);
        crown = mix(crown, (0.30 + 1.08 * round) * (0.68 + 0.64 * own.y), seen);
        n = normalize(n + vec3f(to.x, 0., to.y) * 1.85 * seen * round * min(wood * 1.5, 1.));
    }
    c = mix(c, canopy * (0.58 + speckle * 1.18) * crown * 1.32, clamp(wood * 1.5, 0., 0.94));

    // ---- High-Definition Real-World Valley Biomes: Farmland Parcels, Crisp Roads, Peat Bogs & Riverbanks ----
    var lake = 0.;
    var road_mask = 0.;
    var bank_wet = 0.;
    if valley() {
        // 1. Sub-texel tightened road mask + gravel shoulders + drainage ditches!
        let texel = 1. / 2048.;
        let b_r = textureSampleLevel(relief, once, map + vec2f(texel, 0.), 0.).b;
        let b_l = textureSampleLevel(relief, once, map - vec2f(texel, 0.), 0.).b;
        let b_u = textureSampleLevel(relief, once, map + vec2f(0., texel), 0.).b;
        let b_d = textureSampleLevel(relief, once, map - vec2f(0., texel), 0.).b;
        let grad_b = vec2f(b_r - b_l, b_u - b_d);
        let grad_len = length(grad_b);
        // Road tangent is perpendicular to the relief gradient!
        let road_dir = select(vec2f(0.707, 0.707), normalize(vec2f(-grad_b.y, grad_b.x)), grad_len > 0.015);
        let road_along = dot(p.xz, road_dir);

        // Tighten bilinear road ridge into crisp highway width + gravel verges.
        let road_raw = smoothstep(0.515, 0.66, baked.b);
        let road_core = smoothstep(0.585, 0.74, baked.b);
        let road_shoulder = clamp(road_raw - road_core, 0., 1.);
        road_mask = road_core;

        // 2. Organic lakeshore & riparian riverbank (using domain-warped water mask!).
        lake = 1. - smoothstep(0.18, 0.30, mix(warped_b, baked.b, 0.35));
        let farm = (1. - smoothstep(0.385, 0.49, baked.b)) * (1. - lake);

        // 3. Open Nordic boreal peat mires (suo) & heather clearings on uncultivated non-forest ground.
        if !winter() {
            let open_land = (1. - farm) * (1. - forest_mask) * (1. - lake) * (1. - road_raw) * (1. - steep);
            let bog = smoothstep(0.46, 0.72, patchy * 0.65 + speckle * 0.35) * open_land;
            let heather = mix(vec3f(0.155, 0.138, 0.072), vec3f(0.105, 0.125, 0.068), micro_n);
            c = mix(c, heather * (0.78 + 0.44 * ultra_n), bog * 0.62);
        }

        // 4. Parcel-aware Ostrobothnian / Torne Valley farmland with varied crops, directional furrows & sarkaoja ditches!
        if farm > 0.01 {
            // Each 160 m farm parcel gets its own crop hue & plow orientation.
            let parcel_id = floor(p.xz / 155.);
            let parcel_rnd = hash2(parcel_id + vec2f(17.3, 41.9));
            let ang = floor(parcel_rnd.x * 4.) * (PI * 0.25) + (parcel_rnd.y - 0.5) * 0.35;
            let f_dir = vec2f(cos(ang), sin(ang));
            let f_perp = vec2f(-f_dir.y, f_dir.x);
            let u_across = dot(p.xz, f_perp);
            let u_along = dot(p.xz, f_dir);

            // Authentic Nordic agricultural palette: lush silage grass, golden barley, dark plowed peat loam, cut hay stubble.
            let crop_pick = clamp(smoothstep(0.31, 0.44, baked.b) * 0.62 + parcel_rnd.y * 0.45, 0., 1.);
            let lush_hay = vec3f(0.92, 1.48, 0.62);
            let golden_oat = vec3f(2.45, 1.72, 0.76);
            let plowed_loam = vec3f(0.66, 0.52, 0.38);
            let stubble = vec3f(1.85, 1.56, 0.94);
            var crop = mix(lush_hay, golden_oat, smoothstep(0.15, 0.58, crop_pick));
            crop = mix(crop, stubble, smoothstep(0.60, 0.78, crop_pick));
            crop = mix(crop, plowed_loam, smoothstep(0.80, 0.94, crop_pick));

            // Fine tractor plow furrows (visible within 1.8 km) + normal-map micro-ridges!
            let furrow_vis = smoothstep(1800., 220., far);
            let furrow_wave = sin(u_across * 1.45);
            let furrow = 1. + 0.095 * furrow_wave * furrow_vis;
            // Classic Finnish drainage ditches (sarkaoja) every ~26 m across fields.
            let ditch_phase = abs(fract(u_across / 26.) - 0.5) * 26.;
            let ditch = smoothstep(1.35, 0.28, ditch_phase) * smoothstep(2200., 350., far);
            // Parcel headland border strips.
            let edge_p = abs(fract(p.xz / 155.) - 0.5) * 155.;
            let hedgerow = smoothstep(4.5, 1.2, min(77.5 - edge_p.x, 77.5 - edge_p.y)) * smoothstep(2400., 400., far);

            if !winter() {
                var field_col = c * crop * furrow;
                field_col = mix(field_col, vec3f(0.045, 0.052, 0.032), ditch * 0.65);
                field_col = mix(field_col, vec3f(0.055, 0.078, 0.034), hedgerow * 0.52);
                c = mix(c, field_col, farm);
            } else {
                // In winter, plowed ditches and furrow ridges catch subtle wind-blown snow shadows!
                let snow_field = c * (0.94 + 0.14 * farm) * (1. - ditch * 0.18 - hedgerow * 0.25);
                c = mix(c, snow_field, farm);
            }
            tilt += f_perp * cos(u_across * 1.45) * 0.26 * furrow_vis * farm;
        } else if !winter() {
            c *= vec3f(1.06, 1.14, 0.94);
        }

        // 5. Crisp gravel shoulders + weathered asphalt highways with aggregate grain & road markings!
        if road_raw > 0.01 {
            let gravel = select(vec3f(0.24, 0.225, 0.20), vec3f(0.32, 0.34, 0.36), winter()) * (0.82 + 0.36 * ultra_n);
            c = mix(c, gravel, road_shoulder * 0.82);

            let asphalt_base = select(vec3f(0.088, 0.090, 0.094), vec3f(0.18, 0.205, 0.23), winter());
            let wear_tracks = 1. - 0.14 * smoothstep(0.64, 0.78, baked.b) * (0.7 + 0.3 * micro_n);
            let asphalt = asphalt_base * (0.86 + 0.28 * ultra_n) * wear_tracks;
            let road_vis = smoothstep(1300., 220., far);
            // Crisp dashed centerline along road crest + subtle edge stripes!
            let crest = smoothstep(0.82, 0.94, baked.b);
            let edge_line = smoothstep(0.055, 0.015, abs(baked.b - 0.67));
            let dash = step(0.42, fract(road_along / 16.));
            let paint_mark = clamp(crest * dash * 0.68 + edge_line * 0.32, 0., 1.) * road_vis * select(0.75, 0.18, winter());
            let road_col = mix(asphalt, vec3f(0.64, 0.62, 0.56), paint_mark);
            c = mix(c, road_col, road_core);
            // Subtle asphalt aggregate micro-bump, flattening coarse soil bumps.
            tilt = mix(tilt, vec2f(ultra_n - 0.5, micro_n - 0.5) * 0.18, road_core);
        }

        // 6. Rich riparian riverbank: wet silt, river pebbles & golden-olive shore reeds!
        let bank_band = smoothstep(0.43, 0.27, mix(warped_b, baked.b, 0.35)) * (1. - lake);
        bank_wet = smoothstep(0.35, 0.26, mix(warped_b, baked.b, 0.35)) * (1. - lake);
        if !winter() && bank_band > 0.01 {
            let pebbles = vec3f(0.16, 0.15, 0.13) * (0.68 + 0.64 * ultra_n);
            let reeds = vec3f(0.145, 0.155, 0.068) * (0.75 + 0.50 * micro_n);
            let reed_mask = smoothstep(0.32, 0.41, mix(warped_b, baked.b, 0.35)) * smoothstep(0.38, 0.68, micro_n);
            c = mix(c, reeds, reed_mask * 0.55);
            c = mix(c, pebbles * 0.58, bank_wet * 0.72);
        } else if winter() {
            c *= 1. - bank_wet * 0.15;
        }
        c = mix(c, vec3f(0.012, 0.042, 0.048), lake);
        tilt *= 1. - lake;
    }

    let field = airfield(p.xz, abs(dpx.xz) + abs(dpy.xz), c);
    c = field.color;
    var paved = max(field.paved, road_mask * 0.85);
    var lamp_glow = field.glow;
    if !carriers() {
        // Short paved strips and aprons at the two inland service bases.
        for (var i = 0; i < 2; i++) {
            let base = s.bases[i];
            let q = p.xz - base.xy;
            if dot(q, q) > 400. * 400. { continue; }
            let x = q.x * cos(base.z) - q.y * sin(base.z);
            let z = q.x * sin(base.z) + q.y * cos(base.z);
            if abs(x - 63.) < 80. && abs(z) < 185. {
                let slab = abs(fract(vec2f(x, z) / 8.) - 0.5);
                let seam = smoothstep(0.48, 0.495, max(slab.x, slab.y)) * close_blend;
                c = vec3f(0.19) * (0.88 + 0.24 * ultra_n) * (1. - seam * 0.28);
                paved = 1.;
            }
            if abs(x) < 23. && abs(z) < 350. {
                let dash = step(abs(x), 0.7) * step(0.5, fract(z / 32.));
                c = vec3f(0.062 + 0.47 * max(dash, step(21.8, abs(x)))) * (0.90 + 0.20 * ultra_n);
                paved = 1.;
            }
            if s.sunlight.w > 0.05 && abs(z) < 355. {
                let ez = (fract((z + 25.) / 50.) - 0.5) * 50.;
                let ex = abs(x) - 24.;
                lamp_glow += vec3f(1.25, 0.88, 0.45) * exp(-(ex * ex + ez * ez) * 0.015) * 0.5 * s.sunlight.w;
            }
        }
    }
    tilt *= 1. - field.paved;

    // Burnt where something fell.
    var embers = 0.;
    for (var i = 0; i < 8; i++) {
        let mark = s.scorch[i];
        if mark.z <= 0. { break; }
        let r = length(in.near.xz - mark.xy) / mark.z;
        if r >= 1.45 { continue; }
        let ragged = r + (puff(vec3f(p.xz / (mark.z * 2.4), 0.4)) - 0.5) * 1.1 + (puff(vec3f(p.xz / (mark.z * 0.7), 0.9)) - 0.5) * 0.4;
        c = mix(c, vec3f(0.011, 0.010, 0.009), (1. - smoothstep(0.35, 1., ragged)) * 0.94);
        let coal = smoothstep(0.62, 0.86, puff(vec3f(p.xz / (mark.z * 1.7), s.eye.w * 0.03)) * 0.6 + puff(vec3f(p.zx / (mark.z * 0.57), 0.2 - s.eye.w * 0.05)) * 0.6);
        embers = max(embers, mark.w * smoothstep(0.75, 0.15, ragged) * coal);
    }

    let fine = s.quality.y * (1. - smoothstep(600., 3800., far));
    n = normalize(n + vec3f(tilt.x, 0., tilt.y) * fine * 0.62);
    let lit = textureSampleLevel(daylight, once, map, 0.);
    let shade = lit.r * wide_shadow(in.near, vec3f(0., 1., 0.)) * deep_shadow(in.near, 9);
    let sun = shade * cloud_shadow(p) * max(dot(n, s.sun.xyz), 0.);
    var light = s.sunlight.rgb * sun + sky_ambient(n) * lit.g * 1.05;
    // Light that comes back from the sunny side of the valley.
    light += weathered(vec3f(0.20, 0.17, 0.10)) * (1. - lit.g) * 0.6;

    // Physically based wetness & roughness: storm puddles on highways/runways, wet riverbanks, crisp snow/granite!
    let puddles = paved * s.rim.w * smoothstep(0.42, 0.68, puff(vec3f(p.xz / 42., 0.35)));
    let wet = max(
        max(lake, max(bank_wet * 0.78, sandy * (1. - smoothstep(0.1, 1.9, p.y)))),
        max(s.rim.w * 0.55 * smoothstep(0.75, 0.95, n.y), puddles * 0.92),
    );
    let grain = dot(c, vec3f(0.33));
    let rough = mix(mix(mix(mix(0.94, 0.60 - grain * 0.45, steep), 0.48, snowy), 0.54, paved), mix(0.20, 0.08, puddles), wet);
    let facing = max(dot(n, -d), 0.03);
    let mirrors = (0.04 + 0.96 * pow(1. - facing, 5.)) * (1. - rough) * (1. - rough);
    c *= light + lamplight(in.near, n) + lamp_glow;
    if mirrors > 0.004 {
        let m = reflect(d, n);
        c = mix(c, sky(normalize(vec3f(m.x, abs(m.y) + 0.05, m.z))) * lit.g, min(mirrors, 0.75));
    }
    c += s.sunlight.rgb * sun * min(glint(n, -d, rough), 9.) * (0.05 + 0.12 * wet);
    // Single crystals of snow that happen to face the sun.
    if snowy > 0.2 && far < 700. {
        let cell = hash2(floor(p.xz * 3.1));
        let spark = step(0.985, cell.x) * smoothstep(0.93, 1., sin(cell.y * 90. + dot(d, vec3f(140., 90., 170.))));
        c += s.sunlight.rgb * lit.r * spark * snowy * smoothstep(700., 150., far) * 1.6;
    }
    return vec4f(haze(c + vec3f(5.5, 1.15, 0.16) * embers, d, far), 1.);
}
