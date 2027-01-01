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

fn layer(uv: vec2f, dx: vec2f, dy: vec2f, which: i32, far: f32) -> vec3f {
    // Two sizes hide that it repeats.
    let wide = textureSampleGrad(ground, tiles, uv.yx * 0.093 + 0.37, which, dx.yx * 0.093, dy.yx * 0.093).rgb;
    if far >= 1. { return wide; }
    let close = textureSampleGrad(ground, tiles, uv, which, dx, dy).rgb;
    return mix(close * (0.45 + 1.1 * wide.g / max(dot(wide, vec3f(0.33)), 0.05) * dot(wide, vec3f(0.6))), wide, far);
}

fn bump(uv: vec2f, dx: vec2f, dy: vec2f, which: i32) -> vec2f {
    // Finer than a pixel.
    if max(dot(dx, dx), dot(dy, dy)) > 0.25 { return vec2f(0.); }
    return textureSampleGrad(bumps, tiles, uv, which, dx, dy).rg * 2. - 1.;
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
        // Runway edge lamp pools every 60 m, threshold bars, and apron floodlights.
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
    if valley() && p.y < 11. && baked.b < 0.45 {
        // Blend in the next coarser mask to round off steps along narrow bends.
        let bank = mix(baked.b, textureSampleLevel(relief, once, map, 1.).b, 0.56);
        // Not a discard that lets the sea show through: with that, AMD's Vulkan
        // driver for Windows loses the graphics card.
        if bank < 0.25 { return vec4f(water(d), 1.); }
    }
    let slope = baked.xy * 2. - 1.;
    var n = normalize(vec3f(slope.x, sqrt(max(1. - dot(slope, slope), 0.02)), slope.y));
    let patchy = puff(vec3f(p.xz / 1900., 0.13));
    let speckle = puff(vec3f(p.xz / 260., 0.63));

    let blend = smoothstep(350., 2600., far);
    let size = 1. / 26.;
    let flat_uv = p.xz * size;
    let fx = dpx.xz * size;
    let fy = dpy.xz * size;

    let snowline = smoothstep(960., 1230., p.y + (patchy - 0.5) * 420. + (speckle - 0.5) * 160.);
    let snowy = select(snowline, 1., winter()) * smoothstep(0.52, 0.76, n.y);
    let steep = 1. - smoothstep(0.66, 0.83, n.y + (speckle - 0.5) * 0.16);
    let sandy = select(1. - smoothstep(1.6, 6.5, p.y + (speckle - 0.5) * 5.), 0., valley());
    let dry = smoothstep(180., 760., p.y + (patchy - 0.5) * 500.);

    // Reuse the mountain snow down to sea level. The steepest cliffs stay bare.
    let base = select(GRASS, SNOW, winter());
    var c = layer(flat_uv, fx, fy, base, blend);
    if winter() {
        c *= vec3f(0.90, 0.96, 1.04) * (0.84 + 0.23 * patchy + 0.14 * speckle);
    } else {
        c *= vec3f(0.92, 1.0, 0.72);
    }
    if dry > 0. && !winter() {
        c = mix(c, layer(flat_uv * 0.8, fx * 0.8, fy * 0.8, MEADOW, blend) * vec3f(0.95, 0.9, 0.85), dry);
    }
    var tilt = bump(flat_uv, fx, fy, base).xy;
    if steep > 0. {
        let k = 1. / 47.;
        let x = layer(p.zy * k, dpx.zy * k, dpy.zy * k, CLIFF, blend);
        let z = layer(p.xy * k, dpx.xy * k, dpy.xy * k, CLIFF, blend);
        let w = abs(n.x) / (abs(n.x) + abs(n.z) + 0.001);
        let rock = mix(z, x, smoothstep(0.35, 0.65, w));
        // Colder than the photograph, with subtle geological rock strata along steep faces.
        let grey = vec3f(dot(rock, vec3f(0.35, 0.45, 0.2)));
        let strata = 0.90 + 0.18 * sin(p.y * 0.11 + puff(vec3f(p.xz / 180., 0.3)) * 5.0);
        c = mix(c, mix(rock, grey * vec3f(0.98, 0.97, 1.0), 0.72) * 0.92 * strata, steep);
        let bx = bump(p.zy * k, dpx.zy * k, dpy.zy * k, CLIFF);
        let bz = bump(p.xy * k, dpx.xy * k, dpy.xy * k, CLIFF);
        tilt = mix(tilt, mix(bz, bx, w) * 1.6, steep);
    }
    if sandy > 0. && !winter() {
        let sand = layer(flat_uv, fx, fy, SAND, blend) * vec3f(1.45, 1.3, 1.05);
        let wet = 1. - 0.45 * (1. - smoothstep(0.2, 1.6, p.y));
        c = mix(c, sand * wet, sandy);
    }
    if snowy > 0. && !winter() {
        c = mix(c, layer(flat_uv, fx, fy, SNOW, blend) * vec3f(1.12, 1.16, 1.25), snowy);
        tilt = mix(tilt, bump(flat_uv, fx, fy, SNOW) * 0.5, snowy);
    }
    // Woods too far away for single trees.
    let distant = smoothstep(0.55, 1.05, far / s.quality.z);
    let wood = baked.a * select(distant, mix(0.6, 1., distant), winter()) * (1. - steep);
    let canopy = select(vec3f(0.030, 0.056, 0.020), vec3f(0.115, 0.16, 0.19), winter());
    // Crowns with a sunny and a dark side, as long as a pixel is smaller than they are.
    var crown = 0.75;
    let seen = 1. - smoothstep(0.12, 0.45, max(length(dpx.xz), length(dpy.xz)) / 9.);
    if wood > 0.05 && seen > 0. {
        // Rows that are out of step and lean over each other, or they would look planted.
        let wild = p.xz + (vec2f(puff(vec3f(p.xz / 61., 0.2)), puff(vec3f(p.zx / 53., 0.7))) - 0.5) * 34.;
        var q = wild * mat2x2f(0.84, -0.54, 0.54, 0.84) / 9.;
        q.x += hash2(vec2f(floor(q.y), 5.)).x;
        let own = hash2(floor(q));
        let to = fract(q) - 0.5 - (own - 0.5) * 0.5;
        let round = max(1. - dot(to, to) * (4. + 6. * own.x), 0.);
        crown = mix(crown, (0.35 + 1.0 * round) * (0.7 + 0.6 * own.y), seen);
        n = normalize(n + vec3f(to.x, 0., to.y) * 1.7 * seen * round * min(wood * 1.5, 1.));
    }
    c = mix(c, canopy * (0.6 + speckle * 1.2) * crown * 1.3, clamp(wood * 1.5, 0., 0.92));
    var lake = 0.;
    if valley() {
        let road = smoothstep(0.52, 0.83, baked.b);
        lake = 1. - smoothstep(0.16, 0.31, baked.b);
        let farm = 1. - smoothstep(0.385, 0.49, baked.b);
        // Mapped parcels vary from green pasture to grain, with subtle plowed furrow lines close up.
        let furrow = 1. + 0.06 * sin((p.x * 0.42 + p.z * 0.21)) * smoothstep(1400., 250., far) * farm;
        let crop = mix(vec3f(1.20, 1.71, 0.78), vec3f(2.93, 1.93, 0.90), smoothstep(0.33, 0.43, baked.b)) * furrow;
        c *= select(mix(vec3f(1.08, 1.16, 0.94), crop, farm), vec3f(0.85 + 0.17 * farm), winter());
        // Crisp weathered asphalt roads with subtle centerline & gravel shoulder contrast.
        let asphalt = select(vec3f(0.125, 0.122, 0.118), vec3f(0.19, 0.215, 0.24), winter()) * (0.88 + 0.24 * speckle);
        let road_center = smoothstep(0.76, 0.92, baked.b) * smoothstep(900., 180., far) * step(0.45, fract((p.x + p.z) / 18.));
        let road_col = mix(asphalt, vec3f(0.58, 0.56, 0.50), road_center * select(0.42, 0.12, winter()));
        c = mix(c, road_col, road);
        // Rich darkened wet riverbank edge around lakes and streams.
        let bank_wet = smoothstep(0.44, 0.29, baked.b) * (1. - lake) * select(0.32, 0.12, winter());
        c *= 1. - bank_wet;
        c = mix(c, vec3f(0.012, 0.042, 0.048), lake);
        tilt *= 1. - max(road, lake);
    }
    let field = airfield(p.xz, abs(dpx.xz) + abs(dpy.xz), c);
    c = field.color;
    var paved = field.paved;
    var lamp_glow = field.glow;
    if !carriers() {
        // Short paved strips and aprons at the two inland service bases.
        for (var i = 0; i < 2; i++) {
            let base = s.bases[i];
            let q = p.xz - base.xy;
            if dot(q, q) > 400. * 400. { continue; }
            let x = q.x * cos(base.z) - q.y * sin(base.z);
            let z = q.x * sin(base.z) + q.y * cos(base.z);
            if abs(x - 63.) < 80. && abs(z) < 185. { c = vec3f(0.19); paved = 1.; }
            if abs(x) < 23. && abs(z) < 350. {
                let dash = step(abs(x), 0.7) * step(0.5, fract(z / 32.));
                c = vec3f(0.062 + 0.47 * max(dash, step(21.8, abs(x))));
                paved = 1.;
            }
            if s.sunlight.w > 0.05 && abs(z) < 355. {
                let ez = (fract((z + 25.) / 50.) - 0.5) * 50.;
                let ex = abs(x) - 24.;
                lamp_glow += vec3f(1.25, 0.88, 0.45) * exp(-(ex * ex + ez * ez) * 0.015) * 0.5 * s.sunlight.w;
            }
        }
    }
    tilt *= 1. - paved;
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

    let fine = s.quality.y * (1. - smoothstep(500., 3500., far));
    n = normalize(n + vec3f(tilt.x, 0., tilt.y) * fine * 0.55);
    let lit = textureSampleLevel(daylight, once, map, 0.);
    let shade = lit.r * wide_shadow(in.near, vec3f(0., 1., 0.)) * deep_shadow(in.near, 9);
    let sun = shade * cloud_shadow(p) * max(dot(n, s.sun.xyz), 0.);
    var light = s.sunlight.rgb * sun + sky_ambient(n) * lit.g * 1.05;
    // Light that comes back from the sunny side of the valley.
    light += weathered(vec3f(0.20, 0.17, 0.10)) * (1. - lit.g) * 0.6;
    // Wet sand and storm puddles on paved runways mirror the sky, snow and rock shine a little.
    let puddles = paved * s.rim.w * smoothstep(0.42, 0.68, puff(vec3f(p.xz / 42., 0.35)));
    let wet = max(max(lake, sandy * (1. - smoothstep(0.1, 1.9, p.y))), max(s.rim.w * 0.55 * smoothstep(0.75, 0.95, n.y), puddles * 0.92));
    let grain = dot(c, vec3f(0.33));
    let rough = mix(mix(mix(mix(0.95, 0.62 - grain * 0.5, steep), 0.50, snowy), 0.58, paved), mix(0.20, 0.08, puddles), wet);
    let facing = max(dot(n, -d), 0.03);
    let mirrors = (0.04 + 0.96 * pow(1. - facing, 5.)) * (1. - rough) * (1. - rough);
    c *= light + lamplight(in.near, n) + lamp_glow;
    if mirrors > 0.004 {
        let m = reflect(d, n);
        c = mix(c, sky(normalize(vec3f(m.x, abs(m.y) + 0.05, m.z))) * lit.g, min(mirrors, 0.75));
    }
    c += s.sunlight.rgb * sun * min(glint(n, -d, rough), 9.) * (0.05 + 0.10 * wet);
    // Single crystals of snow that happen to face the sun.
    if snowy > 0.2 && far < 700. {
        let cell = hash2(floor(p.xz * 3.1));
        let spark = step(0.985, cell.x) * smoothstep(0.93, 1., sin(cell.y * 90. + dot(d, vec3f(140., 90., 170.))));
        c += s.sunlight.rgb * lit.r * spark * snowy * smoothstep(700., 150., far) * 1.6;
    }
    return vec4f(haze(c + vec3f(5.5, 1.15, 0.16) * embers, d, far), 1.);
}
