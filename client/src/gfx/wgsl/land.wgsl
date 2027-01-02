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
    var height = max(land_height(at), select(-200., 0.15, valley()));
    // Micro-displacement on high-LOD near terrain patches for real 3D rock & crater-rim relief.
    if piece.z <= 260. && height > 2. {
        let micro = (puff(vec3f(at / 26., 0.37)) - 0.5) * 1.35 * (1. - slide);
        height += micro * smoothstep(450., 60., far);
    }
    let near = vec3f(at.x - s.eye.x, height - s.eye.y, at.y - s.eye.z);
    return Ground(s.view * vec4f(near, 1.), near);
}

const SAND = 0;
const GRASS = 1;
const MEADOW = 2;
const CLIFF = 3;
const SNOW = 4;

// Hex-grid stochastic texture bombing: 3-vertex triangular lattice with per-cell random rotation
// and offset + analytical rotated derivatives. Completely eliminates visible tiling at every altitude!
struct HexCell {
    id0: vec2f,
    id1: vec2f,
    id2: vec2f,
    w: vec3f,
}

fn hex_lattice(uv: vec2f) -> HexCell {
    let skew = mat2x2f(1.0, 0.0, -0.57735027, 1.15470054) * (uv * 1.15);
    let i = floor(skew);
    let f = fract(skew);
    let s = step(f.y, f.x);
    let id0 = i;
    let id1 = i + vec2f(s, 1.0 - s);
    let id2 = i + vec2f(1.0, 1.0);
    let w0 = 1.0 - max(f.x, f.y);
    let w1 = abs(f.x - f.y);
    let w2 = min(f.x, f.y);
    var w = vec3f(w0, w1, w2);
    // Crisp 4th-power barycentric blend preserves micro-detail contrast inside cells while hiding borders.
    w = w * w;
    w = w * w;
    w /= w.x + w.y + w.z;
    return HexCell(id0, id1, id2, w);
}

fn hex_sample(uv: vec2f, dx: vec2f, dy: vec2f, which: i32) -> vec3f {
    let h = hex_lattice(uv);
    let r0 = hash2(h.id0 + vec2f(f32(which) * 13.7, 3.1));
    let r1 = hash2(h.id1 + vec2f(f32(which) * 13.7, 3.1));
    let r2 = hash2(h.id2 + vec2f(f32(which) * 13.7, 3.1));
    // Keep rock cliffs mostly upright (+/-18 deg) so natural geological fractures stay horizontal/vertical.
    let spread = select(6.2831853, 0.62, which == CLIFF);
    let a0 = (r0.x - 0.5) * spread;
    let a1 = (r1.x - 0.5) * spread;
    let a2 = (r2.x - 0.5) * spread;
    let m0 = mat2x2f(cos(a0), -sin(a0), sin(a0), cos(a0));
    let m1 = mat2x2f(cos(a1), -sin(a1), sin(a1), cos(a1));
    let m2 = mat2x2f(cos(a2), -sin(a2), sin(a2), cos(a2));
    let c0 = textureSampleGrad(ground, tiles, m0 * uv + r0, which, m0 * dx, m0 * dy).rgb;
    let c1 = textureSampleGrad(ground, tiles, m1 * uv + r1, which, m1 * dx, m1 * dy).rgb;
    let c2 = textureSampleGrad(ground, tiles, m2 * uv + r2, which, m2 * dx, m2 * dy).rgb;
    return c0 * h.w.x + c1 * h.w.y + c2 * h.w.z;
}

// Multi-scale tiling-free aerial texture lookup: hex-bombed medium scale + macro variation + crisp micro detail.
fn layer(uv: vec2f, dx: vec2f, dy: vec2f, which: i32, far_blend: f32, close_blend: f32) -> vec3f {
    let wide = hex_sample(uv * 0.24 + vec2f(0.37, 0.71), dx * 0.24, dy * 0.24, which);
    if far_blend >= 0.99 { return wide; }
    let mid = hex_sample(uv * 0.85, dx * 0.85, dy * 0.85, which);
    var detail = mid;
    if close_blend > 0.01 {
        let rot = mat2x2f(0.80, -0.60, 0.60, 0.80);
        let micro_uv = (rot * uv) * 3.8 + vec2f(0.19, 0.73);
        let micro = textureSampleGrad(ground, tiles, micro_uv, which, (rot * dx) * 3.8, (rot * dy) * 3.8).rgb;
        let m_lum = dot(micro, vec3f(0.2126, 0.7152, 0.0722));
        detail = mid * mix(1., clamp(0.64 + m_lum * 0.80, 0.58, 1.42), close_blend * 0.82);
    }
    let w_lum = dot(wide, vec3f(0.2126, 0.7152, 0.0722));
    let macro_mod = clamp(0.72 + w_lum * 0.64, 0.68, 1.32);
    return mix(detail * macro_mod, wide, far_blend);
}

fn bump(uv: vec2f, dx: vec2f, dy: vec2f, which: i32, close_blend: f32) -> vec2f {
    if max(dot(dx, dx), dot(dy, dy)) > 0.28 { return vec2f(0.); }
    let h = hex_lattice(uv * 0.85);
    let r0 = hash2(h.id0 + vec2f(f32(which) * 13.7, 3.1));
    let r1 = hash2(h.id1 + vec2f(f32(which) * 13.7, 3.1));
    let r2 = hash2(h.id2 + vec2f(f32(which) * 13.7, 3.1));
    let spread = select(6.2831853, 0.62, which == CLIFF);
    let a0 = (r0.x - 0.5) * spread;
    let a1 = (r1.x - 0.5) * spread;
    let a2 = (r2.x - 0.5) * spread;
    let m0 = mat2x2f(cos(a0), -sin(a0), sin(a0), cos(a0));
    let m1 = mat2x2f(cos(a1), -sin(a1), sin(a1), cos(a1));
    let m2 = mat2x2f(cos(a2), -sin(a2), sin(a2), cos(a2));
    let uv_m = uv * 0.85;
    let dx_m = dx * 0.85;
    let dy_m = dy * 0.85;
    let b0 = transpose(m0) * (textureSampleGrad(bumps, tiles, m0 * uv_m + r0, which, m0 * dx_m, m0 * dy_m).rg * 2. - 1.);
    let b1 = transpose(m1) * (textureSampleGrad(bumps, tiles, m1 * uv_m + r1, which, m1 * dx_m, m1 * dy_m).rg * 2. - 1.);
    let b2 = transpose(m2) * (textureSampleGrad(bumps, tiles, m2 * uv_m + r2, which, m2 * dx_m, m2 * dy_m).rg * 2. - 1.);
    var b = b0 * h.w.x + b1 * h.w.y + b2 * h.w.z;
    if close_blend > 0.01 {
        let rot = mat2x2f(0.80, -0.60, 0.60, 0.80);
        let m_dx = (rot * dx) * 3.8;
        let m_dy = (rot * dy) * 3.8;
        if max(dot(m_dx, m_dx), dot(m_dy, m_dy)) < 0.30 {
            let mb = textureSampleGrad(bumps, tiles, (rot * uv) * 3.8 + vec2f(0.19, 0.73), which, m_dx, m_dy).rg * 2. - 1.;
            b += (transpose(rot) * mb) * close_blend * 0.62;
        }
    }
    return b;
}

// First 512² pixels index the 64 m tiles. Each route is two signed
// half-metre points followed by width, surface class and dash phase.
@group(0) @binding(14) var streets: texture_2d<f32>;

fn street_data(i: i32) -> vec4i {
    return vec4i(round(textureLoad(streets, vec2i(i % 1024, i / 1024), 0) * 255.));
}

fn street_point(i: i32) -> vec2f {
    let v = street_data(i);
    let xy = v.xz + 256 * v.yw;
    return vec2f(select(xy, xy - 65536, xy >= vec2i(32768))) * 0.5;
}

fn paint_line(d: f32, radius: f32, aa: f32) -> f32 {
    return (1. - smoothstep(max(0.,radius-aa),radius+aa,abs(d))) * min(1.,radius/aa);
}

struct StreetHit {
    color: vec3f,
    paved: f32,
    tilt: vec2f,
    rough: f32,
    ao: f32,
    glow: vec3f,
}

fn streets_at(p: vec2f, pixel: f32, grain: f32, noise: f32, base: vec3f, far: f32) -> StreetHit {
    let tile = vec2i(floor(p / 64.)) + 256;
    let header = street_data(tile.y * 512 + tile.x);
    if header.w == 0 { return StreetHit(base, 0., vec2f(0.), 0.94, 1., vec3f(0.)); }
    let first = header.x + header.y * 256 + header.z * 65536;
    let aa = clamp(pixel * 0.45, 0.035, 5.);
    var yard = 0.;
    var yard_edge = 100.;
    var yard_axis = vec2f(1., 0.);
    var yard_local = vec2f(0.);
    var paving = 0.;
    var pave_edge = 100.;
    var pave_axis = vec2f(1., 0.);
    var pave_local = vec2f(0.);
    var edge = 100.;
    var radius = 0.;
    var along = 0.;
    var signed_d = 0.;
    var kind = 0;
    var tangent = vec2f(1., 0.);
    var junction = 0.;
    var cross_edge = 100.;
    var drive = 0.;
    var drive_edge = 100.;
    var drive_radius = 1.;
    var drive_signed = 0.;
    var drive_along = 0.;
    var drive_tangent = vec2f(1., 0.);
    for (var k = 0; k < header.w; k++) {
        let i = first + k * 3;
        let a = street_point(i);
        let b = street_point(i + 1);
        let info = street_data(i + 2);
        let delta = b - a;
        let span = max(length(delta), 0.1);
        let axis = delta / span;
        let perp_seg = vec2f(-axis.y, axis.x);
        let rel = p - a;
        let t = dot(rel, axis);
        let lat = dot(rel, perp_seg);
        let r = f32(info.x) * 0.125;
        let dist = length(rel - axis * clamp(t, 0., span));
        let outside = dist - r;
        if info.y >= 5 {
            // Gardens and service yards have square ends.
            let boundary = max(abs(lat) - r, abs(t - span * 0.5) - span * 0.5);
            let coverage = 1. - smoothstep(-aa, aa + 1.3, boundary + noise - 0.5);
            if info.y == 5 {
                if coverage > yard {
                    yard = coverage;
                    yard_edge = boundary;
                    yard_axis = axis;
                    yard_local = vec2f(t, lat);
                }
            } else {
                if coverage > paving {
                    paving = coverage;
                    pave_edge = boundary;
                    pave_axis = axis;
                    pave_local = vec2f(t, lat);
                }
            }
            continue;
        }
        if info.y == 0 {
            let cov = 1. - smoothstep(-aa, aa, outside);
            drive = max(drive, cov);
            if outside < drive_edge {
                drive_edge = outside;
                drive_radius = max(r, 0.5);
                drive_signed = lat;
                drive_along = clamp(t, 0., span) + f32(info.z) / 16.;
                drive_tangent = axis;
            }
            continue;
        }
        if outside < 1. && edge < 1. && abs(dot(axis, tangent)) < 0.88 {
            junction = 1.;
        }
        if outside < edge {
            if abs(dot(axis, tangent)) < 0.72 {
                cross_edge = select(100., edge, kind == 2 || kind == 3);
            }
            edge = outside;
            radius = r;
            along = clamp(t, 0., span) + f32(info.z) / 16.;
            signed_d = lat;
            kind = info.y;
            tangent = axis;
        } else if (info.y == 2 || info.y == 3) && abs(dot(axis, tangent)) < 0.72 {
            cross_edge = min(cross_edge, outside);
        }
    }

    let close_micro = (1. - smoothstep(0.08, 0.55, pixel)) * smoothstep(140., 12., far);
    let mid_detail = 1. - smoothstep(0.3, 1.8, pixel);
    var col = base;
    var out_tilt = vec2f(0.);
    var out_rough = 0.94;
    var out_ao = 1.;
    var out_paved = 0.;

    // Garden lawns (kind == 5): subtle mowed-lawn stripes & garden-edge soil/mulch AO.
    if yard > 0.005 {
        let yard_perp = vec2f(-yard_axis.y, yard_axis.x);
        let stripe_phase = yard_local.x * (PI / 2.4);
        let mow = sin(stripe_phase) * mid_detail;
        var lawn_col = mix(base, vec3f(0.106, 0.152, 0.058) * (0.78 + 0.42 * noise), select(0.72, 0.08, winter()));
        if !winter() {
            lawn_col *= 1. + mow * 0.075;
            let mulch = (1. - smoothstep(-0.75, 0.15, yard_edge)) * smoothstep(-1.4, -0.45, yard_edge);
            lawn_col = mix(lawn_col, vec3f(0.068, 0.050, 0.034) * (0.75 + 0.5 * grain), mulch * 0.65);
        }
        let yard_ao = 1. - 0.18 * (1. - smoothstep(-0.55, 0.25, yard_edge)) * smoothstep(-1.25, -0.4, yard_edge);
        let yard_tilt = yard_axis * (mow * 0.055 * select(1., 0.15, winter()))
            + yard_perp * (smoothstep(-0.65, -0.1, yard_edge) * (1. - smoothstep(-0.1, 0.35, yard_edge)) * 0.08);
        col = mix(col, lawn_col, yard);
        out_tilt = mix(out_tilt, yard_tilt, yard);
        out_ao = mix(out_ao, yard_ao, yard);
        out_rough = mix(out_rough, select(0.92, 0.54, winter()), yard * 0.45);
    }

    // Paved yards & aprons (kind >= 6): interlocking paving stones / concrete slab joints + tire/oil weathering.
    if paving > 0.005 {
        let pave_perp = vec2f(-pave_axis.y, pave_axis.x);
        var yard_stone = vec3f(select(0.172, 0.39, winter())) * (0.86 + 0.28 * grain);
        var p_tilt = vec2f(0.);
        var p_ao = 1. - 0.18 * (1. - smoothstep(-0.45, 0.18, pave_edge));
        var p_rough = select(0.72, 0.52, winter());
        // Oil & tire weathering patches.
        let stain = smoothstep(0.54, 0.78, puff(vec3f(p / 8.5, 0.43)) * 0.65 + puff(vec3f(p / 2.6, 0.17)) * 0.35);
        yard_stone = mix(yard_stone, vec3f(0.055, 0.054, 0.052), stain * select(0.46, 0.12, winter()));
        p_rough = mix(p_rough, 0.44, stain * select(0.85, 0.2, winter()));
        // Concrete slab expansion joints (~3.2 m).
        if mid_detail > 0.02 {
            let slab_uv = pave_local / 3.2;
            let sf = fract(slab_uv) - 0.5;
            let slab_id = hash2(floor(slab_uv) + 11.7);
            yard_stone *= 0.90 + 0.20 * slab_id.x;
            let jx = smoothstep(0.465, 0.495, abs(sf.x));
            let jy = smoothstep(0.465, 0.495, abs(sf.y));
            let seam = max(jx, jy) * mid_detail;
            yard_stone *= 1. - seam * 0.36;
            p_ao *= 1. - seam * 0.26;
            p_rough = mix(p_rough, 0.90, seam);
            p_tilt += (pave_axis * (sign(sf.x) * jx) + pave_perp * (sign(sf.y) * jy)) * (0.28 * mid_detail);
        }
        // Close-up interlocking brick/paver stones (~0.45 m x 0.28 m staggered bond).
        if close_micro > 0.02 {
            let row = floor(pave_local.y / 0.28);
            let brick_uv = vec2f(pave_local.x / 0.45 + 0.5 * (row - floor(row * 0.5) * 2.), pave_local.y / 0.28);
            let bf = fract(brick_uv) - 0.5;
            let b_id = hash2(floor(brick_uv) + vec2f(3.3, 9.1));
            let bx = smoothstep(0.40, 0.48, abs(bf.x));
            let by = smoothstep(0.38, 0.47, abs(bf.y));
            let mortar = max(bx, by) * close_micro;
            if !winter() {
                yard_stone *= mix(0.88 + 0.24 * b_id.x, 0.58, mortar);
            }
            p_ao *= 1. - mortar * 0.24;
            p_rough = mix(p_rough, 0.92, mortar);
            p_tilt += (pave_axis * (sign(bf.x) * bx) + pave_perp * (sign(bf.y) * by)) * (0.34 * close_micro);
        }
        col = mix(col, yard_stone, paving);
        out_tilt = mix(out_tilt, p_tilt, paving);
        out_ao = mix(out_ao, p_ao, paving);
        out_rough = mix(out_rough, p_rough, paving);
        out_paved = max(out_paved, paving * 0.67);
    }

    // Gravel driveways & dirt paths (kind == 0): pebble micro-normal, sunken ruts, grassy center strip.
    let path_color = select(vec3f(0.192, 0.164, 0.125), vec3f(0.43, 0.45, 0.46), winter());
    if drive > 0.005 {
        let d_perp = vec2f(-drive_tangent.y, drive_tangent.x);
        let d_abs = abs(drive_signed);
        let d_sign = select(-1., 1., drive_signed >= 0.);
        let rut_off = min(drive_radius * 0.44, 0.95);
        let rut_d = d_abs - rut_off;
        let rut = exp(-rut_d * rut_d / 0.16);
        let center_strip = (1. - smoothstep(0.12, 0.48, d_abs / max(drive_radius * 0.55, 0.35))) * select(1., 0.15, winter());
        let peb = puff(vec3f(p / 0.46, 0.29));
        let peb_x = puff(vec3f(p / 0.46 + vec2f(0.22, 0.), 0.29)) - peb;
        let peb_z = puff(vec3f(p / 0.46 + vec2f(0., 0.22), 0.29)) - peb;
        var drv_col = path_color * (0.72 + 0.52 * grain) * (0.86 + 0.32 * peb);
        drv_col *= 1. - rut * select(0.16, 0.20, winter());
        let turf = vec3f(0.095, 0.128, 0.052) * (0.80 + 0.40 * noise);
        drv_col = mix(drv_col, turf, center_strip * 0.52);
        let drv_tilt = d_perp * (-sign(rut_d) * d_sign * rut * 0.26 * mid_detail)
            + vec2f(-peb_x, -peb_z) * (1.85 * close_micro);
        let drv_ao = 1. - rut * 0.14;
        let drv_rough = mix(select(0.93, 0.58, winter()), select(0.80, 0.42, winter()), rut);
        col = mix(col, drv_col, drive);
        out_tilt = mix(out_tilt, drv_tilt, drive);
        out_ao = mix(out_ao, drv_ao, drive);
        out_rough = mix(out_rough, drv_rough, drive);
        out_paved = max(out_paved, drive * 0.43);
    }

    // Analytic warm sodium-vapor night streetlight pools every 56 m alternating across the road verge.
    var out_glow = vec3f(0.);
    if s.sunlight.w > 0.05 && (kind == 2 || kind == 3) && edge < 14. && far < 2100. {
        let period = 56.;
        let pole_idx = floor(along / period);
        let lz = (fract(along / period) - 0.5) * period;
        let side_alt = select(-1., 1., (pole_idx - floor(pole_idx * 0.5) * 2.) > 0.5);
        let lx = signed_d - side_alt * (radius + 1.5);
        let d2 = lx * lx + lz * lz;
        let dist_fade = 1. - smoothstep(850., 2100., far);
        let edge_fade = 1. - smoothstep(8., 14., edge);
        // Stronger pools on town streets and intersections; gentler on open rural highways.
        let pool_gain = select(0.56, mix(0.24, 0.62, max(junction, 1. - smoothstep(2., 12., cross_edge))), kind == 3);
        let pool = exp(-d2 * 0.022) * edge_fade * dist_fade * pool_gain;
        out_glow = vec3f(1.35, 0.88, 0.42) * pool * s.sunlight.w;
    }

    if edge > aa + 3.4 {
        return StreetHit(col, out_paved, out_tilt, out_rough, out_ao, out_glow);
    }

    let side_dir = vec2f(-tangent.y, tangent.x);
    let side_sign = select(-1., 1., signed_d >= 0.);
    let across = edge + radius;
    let abs_lat = abs(signed_d);
    let verge = 1. - smoothstep(0.75 - aa, 1.58 + aa, edge + (noise - 0.5) * 0.51);
    let road = 1. - smoothstep(-aa, aa, edge);
    let gravel = path_color * (0.73 + 0.54 * grain);
    col = mix(col, gravel, verge * 0.86);

    // Drainage ditch darkening & bank slope beside roads (not railways).
    if kind >= 1 && kind <= 3 && edge > 0.2 && edge < 3.4 {
        let ditch_pos = edge - 1.95;
        let ditch_depth = exp(-ditch_pos * ditch_pos / 0.62) * (1. - junction);
        let ditch_col = select(vec3f(0.052, 0.062, 0.036), vec3f(0.36, 0.41, 0.47), winter()) * (0.76 + 0.44 * noise);
        col = mix(col, ditch_col, ditch_depth * 0.55);
        out_ao = min(out_ao, 1. - ditch_depth * 0.28);
        out_rough = mix(out_rough, select(0.58, 0.46, winter()), ditch_depth * 0.6);
        out_tilt += side_dir * (side_sign * ditch_pos * ditch_depth * 0.32 * mid_detail);
    }

    var s_col = vec3f(0.081, 0.083, 0.086);
    var s_tilt = vec2f(0.);
    var s_rough = 0.78;
    var s_ao = 1.;
    let wear = paint_line(abs(across - radius * 0.5) - 0.72, 0.26, aa);

    if kind <= 1 {
        // Gravel road: crisp pebble micro-normal, sunken wheel ruts + raised grassy center strip, dusty verge.
        let rut_off = min(radius * 0.48, 1.05);
        let rut_d = abs_lat - rut_off;
        let rut = exp(-rut_d * rut_d / 0.19) * (1. - junction * 0.5);
        let center_grass = (1. - smoothstep(0.14, 0.46, abs_lat / max(radius * 0.55, 0.45))) * (0.65 + 0.35 * noise) * select(1., 0.12, winter());
        let peb = puff(vec3f(p / 0.42, 0.37));
        let peb_x = puff(vec3f(p / 0.42 + vec2f(0.20, 0.), 0.37)) - peb;
        let peb_z = puff(vec3f(p / 0.42 + vec2f(0., 0.20), 0.37)) - peb;
        s_col = gravel * (0.86 + 0.26 * peb - 0.16 * rut);
        let grass_strip = vec3f(0.095, 0.132, 0.052) * (0.78 + 0.44 * noise);
        s_col = mix(s_col, grass_strip, center_grass * 0.58);
        // Dusty feathered edge transition.
        let dust_edge = smoothstep(-0.65, 0.15, edge);
        s_col = mix(s_col, mix(col, gravel * 1.08, 0.5), dust_edge * 0.45);
        s_tilt = side_dir * (-sign(rut_d) * side_sign * rut * 0.30 * mid_detail + side_sign * smoothstep(-0.3, 0.2, edge) * 0.12)
            + vec2f(-peb_x, -peb_z) * (2.2 * close_micro);
        s_rough = mix(select(0.94, 0.58, winter()), select(0.79, 0.40, winter()), rut);
        s_ao = 1. - rut * 0.16;
    } else if kind == 4 {
        // Railway: 3D-shaded timber sleepers, crushed granite ballast rock micro-bump, specular steel rails.
        let sleeper_cell = along / 0.68;
        let sf = fract(sleeper_cell) - 0.5;
        let sleeper_id = hash2(vec2f(floor(sleeper_cell), 3.7));
        let sleeper_mask = paint_line(sf, 0.18, aa / 0.68) * paint_line(across, 1.28, aa);
        let gap_mask = paint_line(abs(sf) - 0.22, 0.06, aa / 0.68) * paint_line(across, 1.22, aa);
        let rail_d = abs(abs_lat - 0.76);
        let steel = 1. - smoothstep(max(0., 0.065 - aa), 0.065 + aa, rail_d);
        let rail_foot = (1. - smoothstep(max(0., 0.13 - aa), 0.13 + aa, rail_d)) * (1. - steel);
        // Crushed granite ballast chips.
        let bal_a = puff(vec3f(p / 0.52, 0.61));
        let bal_x = puff(vec3f(p / 0.52 + vec2f(0.22, 0.), 0.61)) - bal_a;
        let bal_z = puff(vec3f(p / 0.52 + vec2f(0., 0.22), 0.61)) - bal_a;
        let ballast = mix(vec3f(0.105, 0.100, 0.095), vec3f(0.165, 0.155, 0.145), bal_a) * (0.76 + 0.48 * grain);
        let timber = vec3f(0.052, 0.036, 0.025) * (0.78 + 0.44 * sleeper_id.x) * (0.85 + 0.30 * grain);
        let rail_rust = vec3f(0.14, 0.082, 0.052) * (0.82 + 0.36 * grain);
        let rail_top = vec3f(0.48, 0.47, 0.45) * (0.90 + 0.14 * grain);
        s_col = mix(ballast, timber, sleeper_mask);
        s_col = mix(s_col, rail_rust, rail_foot);
        s_col = mix(s_col, rail_top, steel);
        // 3D beveled sleeper & rail crown normals + ballast embankment bevel.
        let bevel_along = sign(sf) * smoothstep(0.10, 0.20, abs(sf)) * smoothstep(0.24, 0.18, abs(sf)) * paint_line(across, 1.28, aa);
        let rail_crown = sign(abs_lat - 0.76) * side_sign * smoothstep(0.0, 0.08, rail_d) * (1. - smoothstep(0.06, 0.15, rail_d));
        let emb_bevel = side_sign * smoothstep(-0.35, 0.12, edge) * 0.34;
        s_tilt = vec2f(-bal_x, -bal_z) * (2.6 * close_micro * (1. - sleeper_mask * 0.7))
            + tangent * (bevel_along * 0.52 * mid_detail)
            + side_dir * (rail_crown * 0.58 * mid_detail + emb_bevel);
        s_ao = 1. - gap_mask * 0.30 - rail_foot * 0.20;
        s_rough = mix(mix(0.94, 0.86, sleeper_mask), 0.25, steel);
        s_rough = mix(s_rough, 0.68, rail_foot);
        if winter() {
            let snow_cov = (1. - steel) * (0.48 + 0.32 * noise) * (1. - sleeper_mask * 0.32);
            s_col = mix(s_col, vec3f(0.56, 0.62, 0.70), snow_cov);
            s_rough = mix(s_rough, 0.54, snow_cov);
        }
    } else {
        // Asphalt roads & highways (kind == 2, 3).
        let is_hwy = kind == 3;
        // High-frequency asphalt aggregate micro-bump.
        let agg = puff(vec3f(p / 0.36, 0.17));
        let agg_x = puff(vec3f(p / 0.36 + vec2f(0.18, 0.), 0.17)) - agg;
        let agg_z = puff(vec3f(p / 0.36 + vec2f(0., 0.18), 0.17)) - agg;
        // Dual wheel-track rubber polish (both lanes on wide highways, centered lane pair on narrow roads).
        let track_pair = select(
            paint_line(abs_lat - min(radius * 0.42, 0.78), 0.28, aa),
            paint_line(abs(across - radius * 0.5) - 0.72, 0.28, aa),
            is_hwy && radius >= 2.8,
        );
        // Domain-warped tar-sealed crack lines.
        let warp = vec2f(puff(vec3f(p / 13., 0.31)), puff(vec3f(p.yx / 11., 0.67))) - 0.385;
        let crack_field = puff(vec3f((p + warp * 3.8) / 4.2, 0.53));
        let crack_age = smoothstep(0.32, 0.66, puff(vec3f(p / 24., 0.11)));
        let tar_crack = (1. - smoothstep(0.008, 0.032, abs(crack_field - 0.385))) * crack_age * mid_detail * (1. - junction * 0.4);
        let crack_bevel = sign(crack_field - 0.385) * tar_crack;

        s_col = vec3f(0.082, 0.084, 0.088) * (0.78 + 0.32 * grain + 0.12 * noise + (agg - 0.385) * 0.28 - 0.18 * track_pair);
        s_col = mix(s_col, vec3f(0.018, 0.018, 0.020), tar_crack * 0.82);

        // Crowned road normal across the lane + subtle wheel-track groove + tar crack bevel.
        let crown_slope = clamp(signed_d / max(radius, 0.5), -1., 1.) * 0.085 * (1. - junction);
        s_tilt = side_dir * crown_slope
            + vec2f(-agg_x, -agg_z) * (1.35 * close_micro)
            + vec2f(crack_bevel * 0.16, crack_bevel * 0.12) * close_micro;
        s_rough = mix(0.78, 0.42, track_pair);
        s_rough = mix(s_rough, 0.32, tar_crack);

        // Worn/chipped thermoplastic lane markings on highways (and faint edge wear).
        if is_hwy {
            let stripe = paint_line(across - radius + 0.29, 0.095, aa);
            let dash = paint_line(across, 0.091, aa) * paint_line(fract(along / 12.) - 0.5, 0.157, aa / 12.);
            let chip = smoothstep(0.24, 0.62, grain * 0.65 + agg * 0.55 - track_pair * 0.28);
            let mark = max(dash, stripe) * (1. - junction) * smoothstep(2.4, 3.8, cross_edge) * (0.48 + 0.52 * chip);
            s_col = mix(s_col, vec3f(0.73, 0.70, 0.61), mark * 0.88);
            s_rough = mix(s_rough, 0.56, mark);
        }

        // Crisp anti-aliased pedestrian crosswalk zebra bars near street junctions.
        if !winter() && edge < 0. && radius >= 2.2 && radius <= 6.5 && mid_detail > 0.02 {
            let cw_zone = paint_line(cross_edge - 2.05, 1.40, aa) * (1. - junction);
            if cw_zone > 0.005 {
                let zebra = paint_line(fract(signed_d / 0.90) - 0.5, 0.24, aa / 0.90);
                let curb_inset = smoothstep(-0.22, -0.52, edge);
                let wear_chip = 0.62 + 0.38 * smoothstep(0.22, 0.64, grain * 0.6 + agg * 0.5 - track_pair * 0.26);
                let cw_cov = cw_zone * zebra * curb_inset * wear_chip * mid_detail;
                s_col = mix(s_col, vec3f(0.74, 0.72, 0.66), cw_cov * 0.86);
                s_rough = mix(s_rough, 0.58, cw_cov);
            }
        }

        // Close-range cast-iron manhole covers and curb storm-drain grates.
        if pixel < 0.12 && edge < 0. {
            let close_prop = 1. - smoothstep(0.06, 0.12, pixel);
            // Periodic cast-iron manhole cover along the lane.
            let mh_cell = floor(along / 38.);
            let mh_h = hash2(vec2f(mh_cell, 7.3));
            let mh_side_h = hash2(vec2f(mh_cell, 19.1));
            let mh_z = (fract(along / 38.) - 0.5) * 38. + (mh_h.x - 0.5) * 6.;
            let mh_x = signed_d - select(-1., 1., mh_side_h.x > 0.5) * min(radius * 0.35, 1.25);
            let mh_d = length(vec2f(mh_x, mh_z));
            let mh_on = step(0.42, mh_h.y) * (1. - junction) * close_prop;
            if mh_on > 0.01 && mh_d < 0.52 {
                let mh_disc = (1. - smoothstep(max(0., 0.34 - aa), 0.36 + aa, mh_d)) * mh_on;
                let mh_ring = paint_line(mh_d - 0.38, 0.03, aa) * mh_on;
                let waffle = sin(mh_x * 46.) * sin(mh_z * 46.);
                let iron = vec3f(0.056, 0.049, 0.045) * (0.86 + 0.14 * waffle);
                s_col = mix(s_col, iron, mh_disc);
                s_col = mix(s_col, vec3f(0.024, 0.022, 0.022), mh_ring * 0.9);
                s_rough = mix(s_rough, 0.48, mh_disc);
                s_ao *= 1. - mh_ring * 0.28;
                let mh_dir = vec2f(mh_x, mh_z) / max(mh_d, 0.02);
                s_tilt += (tangent * mh_dir.y + side_dir * mh_dir.x) * (mh_ring * 0.22);
            }
            // Curb storm-drain grates recessed along both curbs every 28 m.
            let dr_z = (fract(along / 28.) - 0.5) * 28.;
            let dr_x = edge + 0.38;
            let dr_box = max(abs(dr_z) - 0.29, abs(dr_x) - 0.17);
            if dr_box < 0.08 && junction < 0.5 {
                let dr_mask = (1. - smoothstep(-aa, aa, dr_box)) * close_prop;
                let slot = smoothstep(0.08, 0.24, abs(fract(dr_z / 0.085) - 0.5));
                let pit_col = vec3f(0.011, 0.011, 0.012);
                let bar_col = vec3f(0.068, 0.063, 0.058);
                s_col = mix(s_col, mix(pit_col, bar_col, slot), dr_mask);
                s_rough = mix(s_rough, mix(0.95, 0.44, slot), dr_mask);
                s_ao *= 1. - dr_mask * 0.46 * (1. - slot);
                s_tilt += side_dir * (side_sign * dr_mask * 0.18);
            }
        }

        // Raised beveled curb/shoulder normal + contact AO along edge.
        let curb_bevel = smoothstep(-0.26, -0.02, edge) * (1. - smoothstep(0.04, 0.24, edge));
        s_tilt += side_dir * (side_sign * curb_bevel * 0.28 * mid_detail);
        s_ao = 1. - smoothstep(-0.32, 0.02, edge) * 0.22;

        // Organic grass encroachment along the road verge.
        if !winter() {
            let encroach = smoothstep(-0.42 + (noise - 0.5) * 0.45 + (grain - 0.5) * 0.25, 0.04, edge);
            let verge_grass = vec3f(0.092, 0.122, 0.048) * (0.76 + 0.46 * grain);
            s_col = mix(s_col, verge_grass, encroach * 0.62);
            s_rough = mix(s_rough, 0.92, encroach * 0.55);
        }

        if winter() {
            let snow_bank = smoothstep(-0.45, 0.05, edge) * (1. - smoothstep(0.15, 1.35, edge));
            let lane_snow = (0.48 - 0.36 * max(track_pair, wear)) * (0.68 + 0.62 * noise);
            let snow_amt = clamp(max(lane_snow, snow_bank * 0.85), 0., 1.);
            s_col = mix(s_col, vec3f(0.54, 0.59, 0.67), snow_amt);
            s_rough = mix(s_rough, mix(0.32, 0.62, snow_bank), snow_amt);
        }
    }

    col = mix(col, s_col, road);
    out_tilt = mix(out_tilt, s_tilt, road);
    out_rough = mix(out_rough, s_rough, road);
    out_ao = mix(out_ao, s_ao, road);
    out_paved = max(out_paved, road);
    return StreetHit(col, out_paved, out_tilt, out_rough, out_ao, out_glow);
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

// Graded ground around the fictional airfields should not show the woodland or
// water that was there at the time of the survey.
fn clearing(delta: vec2f, turn: f32, extent: vec2f) -> f32 {
    let q = mat2x2f(cos(turn), sin(turn), -sin(turn), cos(turn)) * delta;
    let edge = abs(q) - extent;
    return 1. - smoothstep(-30., 80., max(edge.x, edge.y));
}

// Continue the sunlit and shaded sides of crowns beyond the last tree meshes.
// The four overlapping profiles are centred near grid corners. Keep the
// branches stationary and integrate them away as the pixel footprint grows.
fn crowns(p: vec2f, pixel: f32, amount: f32) -> vec3f {
    let visible = amount * (1. - smoothstep(2., 9., pixel));
    if visible < .01 { return vec3f(0.); }
    let basis = mat2x2f(.8, -.6, .6, .8);
    let branch = vec2f(puff(vec3f(p / 37., .2)), puff(vec3f(p.yx / 29., .6))) - .385;
    let q = basis * p / 8. + branch * 1.24;
    var crown = vec3f(0.);
    for (var k = 0; k < 4; k++) {
        let corner = floor(q) + vec2f(f32(k % 2), f32(k / 2));
        let jitter = hash2(corner);
        let to = q - corner - (jitter - .5) * .8;
        let height = (1. - dot(to, to) * mix(2.4, 4.8, jitter.y)) * (.68 + .46 * jitter.x);
        if height > crown.z { crown = vec3f(transpose(basis) * to, height); }
    }
    let slope = crown.xy * smoothstep(.0, .35, crown.z);
    return vec3f(slope * .83, (crown.z - .39) * .67) * visible;
}

struct SwathHit {
    tone: f32,
    tilt: vec2f,
    ditch: f32,
    windrow: f32,
    track: f32,
}

// Mowing, plowing and Finnish sarka-oja drainage ditches leave parallel passes.
// Estimate their direction from the strongest colour change across the surrounding 128 m.
fn swaths(p: vec2f, dx: vec2f, dy: vec2f) -> SwathHit {
    let map = on_land(p);
    let u = vec2f(64. / s.field.w, 0.);
    let gx = textureSampleLevel(summer, once, map + u, 2.).rgb - textureSampleLevel(summer, once, map - u, 2.).rgb;
    let gz = textureSampleLevel(summer, once, map + u.yx, 2.).rgb - textureSampleLevel(summer, once, map - u.yx, 2.).rgb;
    let axis = vec2f(dot(gx, vec3f(.5, .4, .1)), dot(gz, vec3f(.5, .4, .1)));
    let field_strength = smoothstep(.004, .028, length(axis));
    let edge_str = smoothstep(.026, .105, length(axis));
    let angle = atan2(axis.y, axis.x + 0.00001) * (12. / PI);
    let first = floor(angle);
    var value = 0.;
    var tilt = vec2f(0.);
    var ditch_sum = 0.;
    var windrow_sum = 0.;
    var track_sum = 0.;
    for (var i = 0; i < 2; i++) {
        let a = (first + f32(i)) * (PI / 12.);
        let across = vec2f(cos(a), sin(a));
        let x = dot(across, p);
        let width = max(abs(dot(dx, across)), abs(dot(dy, across)));
        let weight = select(1. - fract(angle), fract(angle), i == 1);
        let row_vis = 1. - smoothstep(1.6, 4., width);
        let furrow_vis = 1. - smoothstep(0.35, 1.35, width);
        let strips = cos(x * (2. * PI / 15.)) * (1. - smoothstep(3., 7., width));
        let rows = cos(x * (2. * PI / 7.5)) * row_vis;
        let furrows = sin(x * (2. * PI / 1.85)) * furrow_vis;
        let wheels = paint_line(abs(fract(x / 22.5 + .5) - .5) * 22.5 - .94, .22, max(.06, width * .5));
        let wheelway = paint_line(abs(fract(x / 45. + .5) - .5) * 45., .68, max(.18, width * .5));
        // Finnish sarka-oja parallel drainage ditches (~36 m spacing) with damp banks & grassy strips.
        let ditch_rel = (fract(x / 36. + 0.5) - 0.5) * 36.;
        let ditch_w = max(0.35, width * 0.6);
        let ditch = (1. - smoothstep(0.35, 1.15 + ditch_w, abs(ditch_rel))) * (1. - smoothstep(2.8, 7.5, width));
        let ditch_verge = smoothstep(0.55, 1.3, abs(ditch_rel)) * (1. - smoothstep(1.3, 2.55, abs(ditch_rel))) * (1. - smoothstep(2.8, 7.5, width));
        // Headland tractor tracks along sharp parcel transitions + cut hay windrow lines.
        let headland = edge_str * paint_line(abs(fract(x / 60. + 0.25) - 0.5) * 60. - 1.2, 0.35, max(0.12, width * 0.5));
        let windrow = paint_line(abs(fract(x / 10.5 + 0.2) - 0.5) * 10.5, 0.56, max(0.16, width * 0.5)) * (1. - smoothstep(2.0, 5.2, width));
        let bound_track = edge_str * paint_line(abs(ditch_rel) - 2.35, 0.48, max(0.14, width * 0.5)) * (1. - smoothstep(2.2, 6.0, width));
        value += (.088 * strips + .059 * rows + .042 * furrows - .22 * wheels - .21 * wheelway - .36 * ditch + .06 * ditch_verge - .18 * headland) * weight;
        // Anisotropic furrow, row & drainage-ditch bank normal tilt.
        let row_slope = sin(x * (2. * PI / 7.5)) * 0.11 * row_vis;
        let furrow_slope = -cos(x * (2. * PI / 1.85)) * 0.22 * furrow_vis;
        let ditch_slope = -sign(ditch_rel) * ditch * 0.42;
        tilt += across * (row_slope + furrow_slope + ditch_slope) * weight;
        ditch_sum += ditch * weight;
        windrow_sum += windrow * weight;
        track_sum += max(bound_track, headland * 0.7) * weight;
    }
    return SwathHit(value * field_strength, tilt * field_strength, ditch_sum * field_strength, windrow_sum * field_strength, track_sum * field_strength);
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

    // The alpha channel is dry land coverage, independent of land use. Filter
    // across the 16 m survey grid, then break up the contour at metre scales.
    var shore = 1.;
    var photo = vec3f(0.);
    var cleared = 0.;
    if valley() {
        cleared = clearing(p.xz - s.field.xy, s.field.z, vec2f(360., 1540.));
        if !carriers() {
            for (var i = 0; i < 2; i++) {
                let base = s.bases[i];
                cleared = max(cleared, clearing(p.xz - base.xy, base.z, vec2f(170., 390.)));
            }
        }
        // The anisotropic sampler preserves narrow strips seen at grazing angles.
        // Clamp inside the map to keep its opposite edge out of the footprint.
        let uv_photo = clamp(map, vec2f(.001), vec2f(.999));
        let rgb = textureSampleGrad(summer, tiles, uv_photo, dpx.xz / s.field.w, dpy.xz / s.field.w);
        photo = rgb.rgb;
        if !winter() {
            // Recover narrow field edges after bilinear filtering. Limit the
            // correction over water and the brightest village roofs.
            let neighbourhood = textureSampleLevel(summer, once, map, 1.35).rgb;
            let contrast = clamp(photo - neighbourhood, vec3f(-.024), vec3f(.024));
            let footprint = max(length(dpx.xz), length(dpy.xz));
            photo += contrast * (.53 * (1. - smoothstep(15., 40., footprint)));
            photo = max(photo, vec3f(.009));
        }
        if rgb.a < .999 {
            let drift = vec2f(puff(vec3f(p.xz / 53., .17)), puff(vec3f(p.zx / 47., .69))) - .385;
            let grit = vec2f(puff(vec3f(p.xz / 15., .41)), puff(vec3f(p.zx / 17., .83))) - .385;
            let uv = on_land(p.xz + drift * 17. + grit * 5.);
            let coverage = mix(textureSampleLevel(summer, once, uv, 0.).a, textureSampleLevel(summer, once, uv, 1.).a, .37);
            shore = mix(coverage, rgb.a, .23);
            if shore < .5 { return vec4f(water_at(d, far), 1.); }
        }
    }

    let slope = baked.xy * 2. - 1.;
    var n = normalize(vec3f(slope.x, sqrt(max(1. - dot(slope, slope), 0.02)), slope.y));
    let patchy = puff(vec3f(p.xz / 1900., 0.13));
    let speckle = puff(vec3f(p.xz / 260., 0.63));
    var detail_pos = p.xz;
    if valley() {
        let shift = vec2f(puff(vec3f(p.xz / 195., .17)), puff(vec3f(p.zx / 172., .53)));
        detail_pos += (shift - .385) * 34.;
    }
    let micro_n = puff(vec3f(detail_pos / 28., 0.31));
    let ultra_n = puff(vec3f(detail_pos / 5.5, 0.77));

    let blend = smoothstep(420., 3200., far);
    let close_blend = smoothstep(750., 110., far);
    let size = 1. / 36.;
    var flat_uv = p.xz * size;
    let fx = dpx.xz * size;
    let fy = dpy.xz * size;
    // Parallax Occlusion Mapping (POM) on close ground & rocky terrain for genuine 3D micro-relief.
    if far < 130. && s.quality.y > 0.6 {
        let pom_fade = smoothstep(130., 28., far);
        let view_t = d.xz / max(-d.y, 0.25);
        var uv_p = flat_uv;
        var layer_d = 0.;
        let step_uv = view_t * (0.018 * pom_fade / 5.);
        for (var k = 0; k < 5; k++) {
            let h_s = puff(vec3f(uv_p * 18., 0.41));
            if layer_d >= h_s { break; }
            uv_p -= step_uv;
            layer_d += 0.2;
        }
        flat_uv = uv_p;
    }

    let snowline = smoothstep(960., 1230., p.y + (patchy - 0.5) * 420. + (speckle - 0.5) * 160.);
    let snowy = select(snowline, 1., winter()) * smoothstep(0.52, 0.76, n.y);
    let steep = 1. - smoothstep(0.66, 0.83, n.y + (speckle - 0.5) * 0.16);
    let sandy = select(1. - smoothstep(1.6, 6.5, p.y + (speckle - 0.5) * 5.), 0., valley());
    let dry = smoothstep(180., 760., p.y + (patchy - 0.5) * 500.);

    let base = select(GRASS, SNOW, winter());
    var c = layer(flat_uv, fx, fy, base, blend, close_blend);
    if winter() {
        // Crisp, radiant Arctic snow with subtle wind-sculpted drift contrast.
        let drift = puff(vec3f(p.xz / vec2f(65., 185.), 0.24));
        c *= vec3f(1.04, 1.07, 1.12) * (0.90 + 0.14 * patchy + 0.10 * drift);
    } else {
        // Natural Nordic meadow & hillside chlorophyll variation (breaks up mid-distance velvet smoothness).
        let meadow_var = puff(vec3f(p.xz / 145., 0.44)) * 0.6 + speckle * 0.4;
        let lush_tint = mix(vec3f(0.86, 0.96, 0.82), vec3f(1.06, 1.08, 0.88), meadow_var);
        c *= lush_tint * (0.88 + 0.24 * micro_n);
    }
    if dry > 0. && !winter() && !valley() {
        c = mix(c, layer(flat_uv * 0.85, fx * 0.85, fy * 0.85, MEADOW, blend, close_blend) * vec3f(0.96, 0.95, 0.90), dry);
    }
    var tilt = bump(flat_uv, fx, fy, base, close_blend).xy;

    // Triplanar fractured Nordic granite/slate cliffs with organic geological weathering (zero periodic banding!).
    if steep > 0. {
        let k = 1. / 52.;
        let x = layer(p.zy * k, dpx.zy * k, dpy.zy * k, CLIFF, blend, close_blend);
        let z = layer(p.xy * k, dpx.xy * k, dpy.xy * k, CLIFF, blend, close_blend);
        let w = abs(n.x) / (abs(n.x) + abs(n.z) + 0.001);
        let rock = mix(z, x, smoothstep(0.32, 0.68, w));
        let rock_lum = dot(rock, vec3f(0.299, 0.587, 0.114));
        // Punchy weathered dark-granite contrast so sunlit cliffs never look pale or chalky.
        let contrasted = clamp((rock - vec3f(rock_lum)) * 1.12 + vec3f(pow(max(rock_lum, 0.001), 1.18)), vec3f(0.02), vec3f(1.));
        let grey = vec3f(dot(contrasted, vec3f(0.33, 0.44, 0.23)));
        // Organic non-periodic geological veins & vertical scree streaks instead of horizontal sine zebra stripes.
        let geology = 0.78 + 0.38 * puff(vec3f(p.xz / 180., p.y / 95.)) * (0.7 + 0.6 * puff(vec3f(p.xz / 42., p.y / 38.)));
        let scree = 0.86 + 0.28 * puff(vec3f(p.xz / 24., p.y / 140.));
        let fissure = 1. - 0.32 * smoothstep(0.68, 0.86, puff(vec3f(p.xz / 17., p.y / 48.)));
        let granite_tint = select(vec3f(0.84, 0.87, 0.92), vec3f(0.88, 0.86, 0.88), valley());
        var rock_col = mix(contrasted, grey * granite_tint, 0.45) * 0.78 * geology * scree * fissure;
        if !winter() {
            // Alpine moss & grass ledges clinging to flatter cliff shelves.
            let ledge_moss = smoothstep(0.56, 0.80, n.y) * smoothstep(0.38, 0.68, micro_n);
            rock_col = mix(rock_col, vec3f(0.075, 0.115, 0.055) * (0.72 + 0.56 * ultra_n), ledge_moss * 0.58);
        }
        c = mix(c, rock_col, steep);
        let bx = bump(p.zy * k, dpx.zy * k, dpy.zy * k, CLIFF, close_blend);
        let bz = bump(p.xy * k, dpx.xy * k, dpy.xy * k, CLIFF, close_blend);
        tilt = mix(tilt, mix(bz, bx, w) * 2.15, steep);
    }
    if sandy > 0. && !winter() {
        let sand = layer(flat_uv, fx, fy, SAND, blend, close_blend) * vec3f(1.08, 1.04, 0.98);
        let wet = 1. - 0.42 * (1. - smoothstep(0.2, 1.6, p.y));
        c = mix(c, sand * wet, sandy);
        tilt = mix(tilt, bump(flat_uv, fx, fy, SAND, close_blend) * 0.9, sandy);
    }
    if snowy > 0. && !winter() {
        c = mix(c, layer(flat_uv, fx, fy, SNOW, blend, close_blend) * vec3f(1.08, 1.11, 1.16), snowy);
        tilt = mix(tilt, bump(flat_uv, fx, fy, SNOW, close_blend) * 0.75, snowy);
    }

    // ---- High-Definition Multi-Species Boreal Forest Canopy & Forest Floor ----
    let distant = smoothstep(0.52, 1.02, far / s.quality.z);
    let forest_mask = baked.a * (1. - steep);
    let lake = 1. - smoothstep(.5, .59, shore);
    let bank_wet = 1. - smoothstep(.52, .68, shore);
    let pixel_xz = max(length(dpx.xz), length(dpy.xz));
    var ditch_wet = 0.;
    var mire_wet = 0.;
    var outcrop_mask = 0.;
    if valley() {
        let farm = (1. - smoothstep(.38, .50, baked.b)) * smoothstep(.77, .98, shore);
        let wood = smoothstep(.08, .73, forest_mask);
        // Keep tree stands visible beyond the mesh draw radius. The photograph
        // already includes gaps and clear-cuts, so only add sub-pixel crown relief.
        let canopy = wood * mix(.35, 1., smoothstep(.22, .87, far / s.quality.z));
        let crown = crowns(p.xz, pixel_xz, canopy * s.quality.y);
        n = normalize(n + vec3f(crown.x, 0., crown.y));
        let local = (micro_n - .385) * .56 + (ultra_n - .385) * .44;
        let grain = clamp(dot(c, vec3f(.25, .6, .15)) / .105, .31, 1.78) - 1.;
        let detail = mix(.48, .18, smoothstep(260., 2400., far)) * (1. - .34 * farm);
        var rows = 0.;
        var farm_windrow = 0.;
        var farm_track = 0.;
        if farm > .04 && pixel_xz < 13. {
            let sw = swaths(p.xz, dpx.xz, dpy.xz);
            let sw_w = farm * (1. - smoothstep(6., 13., pixel_xz));
            rows = sw.tone * sw_w;
            tilt += sw.tilt * sw_w * 0.85;
            ditch_wet = sw.ditch * sw_w * select(1., 0.15, winter());
            farm_windrow = sw.windrow * sw_w;
            farm_track = sw.track * sw_w;
        }
        if winter() {
            // Preserve snow over fields and use only stand density from summer.
            let frost = vec3f(.141, .174, .185) * (1. + local + photo.g * 2. + crown.z);
            let under_snow = wood * (1. - canopy);
            let needle_peek = vec3f(0.055, 0.052, 0.042) * (0.75 + 0.5 * ultra_n);
            c = mix(c * (1. + rows * .36), needle_peek, under_snow * 0.34 * smoothstep(0.32, 0.68, micro_n));
            c = mix(c, frost, canopy);
            c *= 1. - .16 * bank_wet;
        } else {
            // Keep the photographed hue and parcel structure. Layer close
            // material detail as luminance so it can't tint stubble green.
            let meadow = vec3f(.114, .142, .065) * (1. + local);
            var land = mix(photo, meadow, cleared);
            // Farmland 2.0: subtle parcel-hashed crop palette (barley/oats, emerald pasture, dark plowed peat),
            // hay-cut windrows and muddy tractor tracks aligned with swath direction.
            if farm > 0.04 {
                let parcel_q = p.xz + (vec2f(puff(vec3f(p.xz / 140., 0.19)), puff(vec3f(p.zx / 128., 0.67))) - 0.385) * 42.;
                let p_id = hash2(floor(parcel_q / 170.) + vec2f(4.1, 9.7));
                let p_lum = dot(photo, vec3f(0.299, 0.587, 0.114));
                let warm_bias = smoothstep(-0.015, 0.025, photo.r - photo.g);
                let dark_bias = smoothstep(0.085, 0.028, p_lum);
                let barley = vec3f(0.205, 0.158, 0.064);
                let pasture = vec3f(0.068, 0.128, 0.044);
                let peat_plowed = vec3f(0.056, 0.044, 0.032);
                var crop_tint = mix(pasture, barley, smoothstep(0.34, 0.72, p_id.x * 0.55 + warm_bias * 0.55));
                crop_tint = mix(crop_tint, peat_plowed, smoothstep(0.58, 0.86, p_id.y * 0.45 + dark_bias * 0.65));
                let crop_w = farm * (1. - cleared) * (0.12 + 0.10 * smoothstep(2600., 400., far));
                land = mix(land, mix(land, crop_tint, 0.60) * (0.86 + 0.28 * micro_n), crop_w);
                if farm_windrow > 0.005 {
                    let hay_col = vec3f(0.195, 0.168, 0.088) * (0.82 + 0.36 * ultra_n);
                    land = mix(land, hay_col, farm_windrow * (1. - cleared) * (1. - dark_bias * 0.75) * 0.30);
                }
                if farm_track > 0.005 {
                    let mud_col = vec3f(0.046, 0.036, 0.024) * (0.76 + 0.48 * ultra_n);
                    land = mix(land, mud_col, farm_track * (1. - cleared) * 0.52);
                    ditch_wet = max(ditch_wet, farm_track * 0.45);
                }
            }
            // Rich valley understory: dark pine-needle litter, bilberry/moss mottling, humus & canopy-dapple AO.
            let understory_mask = max(wood - canopy, 0.);
            if understory_mask > 0.01 {
                let density = smoothstep(.035, .12, land.g);
                let humus = puff(vec3f(p.xz / 11., 0.62));
                let moss_patch = smoothstep(0.32, 0.66, puff(vec3f(p.xz / 8.5, 0.27)));
                let needles = vec3f(0.054, 0.039, 0.025) * (0.74 + 0.52 * ultra_n);
                let bilberry = select(
                    vec3f(0.036, 0.062, 0.024),
                    vec3f(0.078, 0.052, 0.024),
                    autumn(),
                ) * (0.76 + 0.48 * micro_n);
                let dapple = 0.56 + 0.54 * puff(vec3f(p.xz / 13.5, 0.48));
                let understory = mix(needles, bilberry, moss_patch * 0.68) * (0.72 + 0.44 * density) * (0.68 + 0.50 * humus) * dapple;
                land = mix(land, understory, understory_mask * 0.78);
            }
            if autumn() {
                let leaves = smoothstep(.054, .112, photo.g) * wood;
                land = mix(land * vec3f(1.18, .90, .85), vec3f(.198,.105,.032), leaves * .63);
            }
            // Lowland peat-mire & mossy wetland patches in flat valley lowlands.
            let mire_zone = smoothstep(0.94, 0.99, n.y) * (1. - smoothstep(95., 180., p.y))
                * (1. - smoothstep(0.18, 0.52, forest_mask)) * (1. - farm) * smoothstep(0.75, 0.95, shore);
            if mire_zone > 0.01 {
                let mire_p = smoothstep(0.46, 0.74, puff(vec3f(p.xz / 420., 0.37)) * 0.65 + puff(vec3f(p.xz / 88., 0.71)) * 0.35);
                let hollow = smoothstep(0.42, 0.68, puff(vec3f(p.xz / 19., 0.83)));
                let peat = mix(vec3f(0.112, 0.086, 0.040), vec3f(0.044, 0.056, 0.030), hollow) * (0.80 + 0.42 * ultra_n);
                mire_wet = mire_zone * mire_p * (0.35 + 0.55 * hollow);
                land = mix(land, peat, mire_zone * mire_p * 0.58);
            }
            land *= max(.19, 1. + grain * detail + rows + local * (.81 + canopy * .54) + crown.z);
            land *= 1. - .19 * canopy;
            let reeds = mix(vec3f(.048, .075, .032), vec3f(.148, .14, .061), smoothstep(.29, .57, micro_n));
            land = mix(land, reeds * (1. + local), (1. - smoothstep(.64, .98, shore)) * .78);
            // Crisp wet-pebble / mud shoreline band along riverbanks.
            let peb_shore = puff(vec3f(p.xz / 0.68, 0.41));
            let mud_col = mix(vec3f(0.052, 0.045, 0.032), vec3f(0.095, 0.084, 0.064), peb_shore) * (0.78 + 0.44 * grain);
            land = mix(land, mud_col, bank_wet * 0.88);
            c = mix(land, c, steep);
        }
        tilt *= 1. - max(lake, farm * .46);
    } else {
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
        let birch = select(vec3f(0.068, 0.105, 0.028), vec3f(0.24, 0.145, 0.022), autumn());
        let summer_canopy = mix(mix(spruce, pine, smoothstep(0.32, 0.56, stand)), birch, smoothstep(0.62, 0.80, stand));
        let canopy = select(summer_canopy, vec3f(0.115, 0.16, 0.19), winter());
        var crown = 0.76;
        let seen = 1. - smoothstep(0.12, 0.50, pixel_xz / 8.5);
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
    }

    // Talus/scree rock fans bleeding down from steep cliffs onto gentler slopes.
    var talus_mask = 0.;
    let talus_elev = select(smoothstep(45., 160., p.y), smoothstep(40., 125., p.y), valley());
    if talus_elev > 0.01 && !winter() && n.y > 0.70 && n.y < 0.90 {
        let nbr_slope = textureSampleLevel(relief, once, map, 2.).xy * 2. - 1.;
        let nbr_steep = smoothstep(0.18, 0.45, length(nbr_slope));
        let talus_band = smoothstep(0.70, 0.77, n.y) * (1. - smoothstep(0.83, 0.90, n.y));
        let scree_fan = smoothstep(0.28, 0.74, puff(vec3f(p.xz / 34., p.y / 55.)) * 0.65 + puff(vec3f(p.xz / 9.5, 0.31)) * 0.35);
        talus_mask = talus_elev * talus_band * max(nbr_steep, smoothstep(0.79, 0.71, n.y) * 0.68) * scree_fan * (1. - steep) * (1. - snowy * 0.78);
        if talus_mask > 0.01 {
            let scree_col = mix(vec3f(0.145, 0.138, 0.132), vec3f(0.215, 0.204, 0.190), ultra_n) * (0.76 + 0.48 * micro_n);
            c = mix(c, scree_col, talus_mask * 0.80);
            tilt = mix(tilt, bump(flat_uv * 1.45, fx * 1.45, fy * 1.45, CLIFF, close_blend) * 1.55, talus_mask * 0.65);
        }
    }

    // Exposed glaciated granite outcrops & stepped bedrock ledges on Aavasaksa fells and Island ridges.
    let fell_elev = select(smoothstep(260., 680., p.y), smoothstep(115., 230., p.y), valley());
    if fell_elev > 0.01 && !winter() {
        let whaleback = puff(vec3f(p.xz / 95., 0.59)) * 0.62 + puff(vec3f(p.xz / 29., 0.19)) * 0.38;
        let ledge_strata = smoothstep(0.58, 0.84, 0.5 + 0.5 * sin(p.y * 0.62 + whaleback * 4.6));
        outcrop_mask = fell_elev * smoothstep(0.52, 0.74, whaleback + ledge_strata * 0.14) * smoothstep(0.97, 0.74, n.y) * (1. - snowy * 0.85) * (1. - steep);
        if outcrop_mask > 0.01 {
            let striation = 0.86 + 0.28 * puff(vec3f(p.xz * mat2x2f(0.84, -0.54, 0.54, 0.84) / vec2f(16., 3.8), 0.71));
            let shield_granite = vec3f(0.165, 0.162, 0.168) * striation * (0.80 + 0.40 * ultra_n) * (0.86 + 0.22 * ledge_strata);
            c = mix(c, shield_granite, outcrop_mask * 0.84);
            tilt = mix(tilt, bump(flat_uv * 1.15, fx * 1.15, fy * 1.15, CLIFF, close_blend) * 1.25, outcrop_mask * 0.74);
        }
    }

    // Subtle aspect microclimate tinting (sun-warmed south slopes n.z > 0 vs cooler mossy north slopes n.z < 0).
    let aspect_slope = smoothstep(0.98, 0.80, n.y) * (1. - steep * 0.55) * (1. - lake);
    let south_warm = clamp(n.z * 1.8, -1., 1.) * aspect_slope;
    let aspect_tint = select(
        mix(vec3f(0.92, 0.99, 1.03), vec3f(1.06, 1.02, 0.92), south_warm * 0.5 + 0.5),
        mix(vec3f(0.94, 0.98, 1.04), vec3f(1.03, 1.01, 0.97), south_warm * 0.5 + 0.5),
        winter(),
    );
    c *= aspect_tint;

    let street = streets_at(p.xz, pixel_xz, ultra_n, micro_n, c, far);
    let road_mask = street.paved * (1. - lake);
    c = mix(street.color, c, lake);
    tilt = tilt * (1. - road_mask * 0.92) + street.tilt * (1. - lake);
    let field = airfield(p.xz, abs(dpx.xz) + abs(dpy.xz), c);
    c = field.color;
    var paved = max(field.paved, road_mask * 0.85);
    var lamp_glow = field.glow + street.glow * (1. - lake);
    let street_ao = mix(1., street.ao, (1. - lake) * (1. - field.paved));

    // Centimeter-scale multi-octave procedural micro-normal & albedo crispness (< 55 m).
    let cm_fade = smoothstep(55., 8., far) * (1. - lake) * (1. - road_mask * 0.85) * (1. - field.paved);
    var cm_rough_mod = 0.;
    if cm_fade > 0.005 {
        let cm_aa = 1. - smoothstep(0.15, 0.65, pixel_xz);
        let g1 = puff(vec3f(p.xz / 0.92, 0.27));
        let rot_cm = mat2x2f(0.80, -0.60, 0.60, 0.80);
        let p_cm = rot_cm * p.xz;
        let g2 = puff(vec3f(p_cm / 0.24, 0.63));
        let g_dx = puff(vec3f(p.xz / 0.92 + vec2f(0.14, 0.), 0.27)) - g1;
        let g_dz = puff(vec3f(p.xz / 0.92 + vec2f(0., 0.14), 0.27)) - g1;
        let g2_dx = puff(vec3f(p_cm / 0.24 + vec2f(0.22, 0.), 0.63)) - g2;
        let g2_dz = puff(vec3f(p_cm / 0.24 + vec2f(0., 0.22), 0.63)) - g2;
        let micro_grad = vec2f(-g_dx, -g_dz) * 1.45 + transpose(rot_cm) * vec2f(-g2_dx, -g2_dz) * 1.15;
        tilt += micro_grad * (cm_fade * cm_aa * select(1.0, 0.35, winter()));
        if !winter() {
            let crisp = ((g1 - 0.385) * 0.22 + (g2 - 0.385) * 0.28) * cm_fade;
            c *= clamp(1. + crisp, 0.72, 1.32);
            cm_rough_mod = (g2 - 0.385) * 0.14 * cm_fade;
        } else {
            let fine_frost = (g2 - 0.385) * 0.08 * cm_fade;
            c *= 1. + fine_frost;
        }
    }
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

    // Blast craters: sub-texel 3D bowl & raised rim relief, soil/bedrock stratigraphy, shattered pavement & radial ejecta.
    var embers = 0.;
    var crater_ao = 1.;
    var crater_disturb = 0.;
    var crater_slope = vec2f(0.);
    for (var i = 0; i < 16; i++) {
        let mark = s.scorch[i];
        if mark.z <= 0. { break; }
        let delta = in.near.xz - mark.xy;
        let dist = length(delta);
        let r = dist / mark.z;
        if r >= 1.85 { continue; }
        let dir = delta / max(dist, 0.05);
        let ang = atan2(delta.y, delta.x);
        // Multi-scale irregular rim + radial blast ejecta rays.
        let n_big = puff(vec3f(p.xz / max(mark.z * 1.4, 6.), 0.4));
        let n_mid = puff(vec3f(p.xz / max(mark.z * 0.42, 2.2), 0.9));
        let n_clod = puff(vec3f(p.xz / 2.6, 0.17));
        let rays = 0.5 + 0.5 * sin(ang * 11. + n_big * 5.2) * cos(ang * 7. - n_mid * 4.1);
        let ragged = r + (n_big - 0.5) * 0.42 + (n_mid - 0.5) * 0.22;

        // Analytical radial height profile derivative (dh/dr) for crisp 3D inner bowl & upturned rim lighting!
        // Inner bowl rises steeply from center to rim (r ~ 0.85), then falls back to grade on outer lip (0.85..1.35).
        let bowl_wall = smoothstep(0.08, 0.78, ragged) * (1. - smoothstep(0.76, 0.96, ragged));
        let rim_outer = smoothstep(0.84, 1.02, ragged) * (1. - smoothstep(1.02, 1.42, ragged));
        let grad_mag = (bowl_wall * 1.15 - rim_outer * 0.65) * (0.72 + 0.56 * n_clod);
        crater_slope += -dir * grad_mag + (vec2f(n_mid, n_clod) - 0.5) * 0.42 * (1. - smoothstep(0.9, 1.45, ragged));

        // Bowl ambient occlusion: deep center falls into grounded shadow.
        let in_bowl = 1. - smoothstep(0.25, 0.94, ragged);
        crater_ao = min(crater_ao, 1. - in_bowl * 0.58);

        // Stratified earth, fractured bedrock & shattered pavement inside the blast zone.
        let dirt_col = mix(vec3f(0.095, 0.068, 0.044), vec3f(0.155, 0.118, 0.078), n_mid) * (0.72 + 0.56 * n_clod);
        let bedrock = vec3f(0.075, 0.074, 0.072) * (0.68 + 0.64 * n_clod);
        let rubble_pav = vec3f(0.135, 0.132, 0.128) * (0.62 + 0.76 * step(0.45, n_clod));
        let exposed = mix(dirt_col, rubble_pav, paved * 0.78);
        let rim_ejecta = smoothstep(1.42, 0.78, ragged) * (0.58 + 0.42 * rays);
        let wall_earth = 1. - smoothstep(0.55, 1.02, ragged);
        let core_rock = 1. - smoothstep(0.15, 0.56, ragged);
        let char_mask = (1. - smoothstep(0.42, 1.38 + rays * 0.25, ragged)) * 0.88;

        c = mix(c, exposed * 0.82, clamp(rim_ejecta * 0.72, 0., 0.85));
        c = mix(c, exposed, wall_earth * 0.92);
        c = mix(c, bedrock, core_rock * 0.72);
        c = mix(c, vec3f(0.012, 0.011, 0.010), char_mask * (0.55 + 0.45 * in_bowl));
        crater_disturb = max(crater_disturb, clamp(rim_ejecta + wall_earth, 0., 1.));

        // Glowing hot embers & fissures in the deep center that cool over time.
        let coal = smoothstep(0.50, 0.80, puff(vec3f(p.xz / max(mark.z * 1.1, 4.), s.eye.w * 0.03)) * 0.6 + puff(vec3f(p.zx / max(mark.z * 0.42, 2.), 0.2 - s.eye.w * 0.05)) * 0.6);
        embers = max(embers, mark.w * smoothstep(0.82, 0.10, ragged) * coal);
    }

    // 256-slot world-space deferred decals (persistent bullet scorches, craters, oil/fuel burns).
    let n_decals = i32(s.cam_vel.x);
    for (var i = 0; i < n_decals; i++) {
        let dec = decals[i];
        let rad = dec.pos_radius.w;
        if rad <= 0. { continue; }
        let delta = p.xz - dec.pos_radius.xz;
        let d2 = dot(delta, delta);
        if d2 >= rad * rad * 1.96 { continue; }
        let dy = abs(p.y - dec.pos_radius.y);
        if dy > rad * 1.2 + 8. { continue; }
        let r = sqrt(d2) / rad;
        let n_d = puff(vec3f(p.xz / max(rad * 0.6, 1.5), dec.extra.z));
        let ragged = r + (n_d - 0.5) * 0.45;
        let mask = (1. - smoothstep(0.28, 1.05, ragged)) * 0.86;
        let tint = select(vec3f(0.015, 0.014, 0.013), vec3f(0.008, 0.009, 0.011), dec.normal_kind.w > 1.5);
        c = mix(c, tint, mask);
        crater_disturb = max(crater_disturb, mask * 0.7);
        embers = max(embers, dec.extra.y * smoothstep(0.65, 0.10, ragged) * smoothstep(0.55, 0.82, n_d));
    }

    let fine = s.quality.y * (1. - smoothstep(600., 3800., far));
    // Subtle macro relief normal boost at 400 m - 4 km so ridges and moraines stay sculpted.
    let macro_boost = smoothstep(280., 700., far) * (1. - smoothstep(3200., 5500., far)) * (1. - lake) * (1. - field.paved);
    n = normalize(
        n + vec3f(slope.x, 0., slope.y) * (macro_boost * 0.30)
          + vec3f(tilt.x, 0., tilt.y) * fine * 0.62
          + vec3f(crater_slope.x, 0., crater_slope.y) * 0.72,
    );
    let lit = textureSampleLevel(daylight, once, map, 0.);
    let shade = lit.r * wide_shadow(in.near, vec3f(0., 1., 0.)) * deep_shadow(in.near, 9);
    let sun = shade * cloud_shadow(p) * max(dot(n, s.sun.xyz), 0.);
    let ibl_irrad = textureSampleLevel(env_map, tiles, n, 5.).rgb;
    let total_ao = crater_ao * street_ao;
    var light = (s.sunlight.rgb * sun + mix(sky_ambient(n), ibl_irrad, 0.45) * lit.g * 1.08) * total_ao;
    // Real-time GI bounce from sunlit terrain & nearby explosions/fires.
    light += (weathered(vec3f(0.20, 0.17, 0.10)) * (1. - lit.g) * 0.6 + gi_bounce(p, n, in.near)) * total_ao;

    // Physically based wetness & roughness: storm puddles on highways/runways, wet riverbanks, crisp snow/granite/rails!
    let puddles = paved * s.rim.w * smoothstep(0.42, 0.68, puff(vec3f(p.xz / 42., 0.35))) * (1. - crater_disturb);
    let wet = max(
        max(lake, max(max(bank_wet * 0.84, max(ditch_wet * 0.65, mire_wet * 0.58)), sandy * (1. - smoothstep(0.1, 1.9, p.y)))),
        max(s.rim.w * 0.55 * smoothstep(0.75, 0.95, n.y), puddles * 0.92),
    );
    let grain = dot(c, vec3f(0.33));
    var base_rough = mix(mix(mix(0.94, 0.60 - grain * 0.45, steep), 0.48, snowy), 0.52, outcrop_mask);
    base_rough = mix(base_rough, 0.82, talus_mask * 0.65);
    base_rough = mix(base_rough, 0.54, field.paved);
    base_rough = mix(base_rough, street.rough, road_mask * (1. - field.paved));
    var rough = mix(base_rough + cm_rough_mod, mix(0.20, 0.08, puddles), wet);
    rough = clamp(mix(rough, 0.96, crater_disturb * 0.85), 0.06, 0.99);
    let facing = max(dot(n, -d), 0.03);
    let mirrors = (0.04 + 0.96 * pow(1. - facing, 5.)) * (1. - rough) * (1. - rough);
    c *= light + lamplight(in.near, n) + lamp_glow;
    c += street.glow * (1. - lake) * puddles * 0.045;
    if mirrors > 0.004 {
        let m = reflect(d, n);
        let env_r = textureSampleLevel(env_map, tiles, normalize(vec3f(m.x, abs(m.y) + 0.05, m.z)), clamp(rough * 5., 0., 5.)).rgb;
        c = mix(c, env_r * lit.g, min(mirrors, 0.75));
    }
    // Broadleaf and needle canopies scatter light. Keep the strong specular
    // response on exposed wet surfaces and avoid bright outlines on riverbanks.
    var specular = .05 + .12 * wet;
    if valley() {
        let foliage = smoothstep(.08, .73, forest_mask) * (1. - paved);
        specular *= (1. - .86 * foliage) * (1. - .77 * bank_wet);
    }
    c += s.sunlight.rgb * sun * min(glint(n, -d, rough), 9.) * specular;
    // Single crystals of snow that happen to face the sun.
    if snowy > 0.2 && far < 700. {
        let cell = hash2(floor(p.xz * 3.1));
        let spark = step(0.985, cell.x) * smoothstep(0.93, 1., sin(cell.y * 90. + dot(d, vec3f(140., 90., 170.))));
        c += s.sunlight.rgb * lit.r * spark * snowy * smoothstep(700., 150., far) * 1.6;
    }
    return vec4f(haze(c + vec3f(12.5, 2.8, 0.32) * embers, d, far), 1.);
}
