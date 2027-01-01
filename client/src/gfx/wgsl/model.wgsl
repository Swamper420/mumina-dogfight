struct Thing {
    @location(3) near: vec3f,
    @location(4) turn: vec4f,
    @location(5) stretch: vec3f,
    @location(6) paint: vec4f,   // colour of the team, and how much of it
    @location(7) state: vec4f,   // heat of the nozzles, damage, kind of camouflage and 8 times the number, seed
    @location(8) controls: vec4f, // nose up, right wing down, nose right, airbrake or sweep
}

struct Corner {
    @location(0) at: vec4f,
    @location(1) normal: vec4f,
    @location(9) hinge: vec4f,
    @location(10) axis: vec4f,
    @location(11) moves: vec4f,   // degrees for each control
}

struct Skin {
    @builtin(position) at: vec4f,
    @location(0) near: vec3f,
    @location(1) normal: vec3f,
    @location(2) own: vec3f,
    @location(3) @interpolate(flat) material: i32,
    @location(4) @interpolate(flat) paint: vec4f,
    @location(5) @interpolate(flat) state: vec4f,
    @location(6) own_normal: vec3f,
    @location(7) @interpolate(flat) turn: vec4f,
    @location(8) @interpolate(flat) stretch: vec3f,
    @location(9) uv: vec2f,       // only Miku has one
    // On planes, see fittings.rs: the nozzle and its radius, or on canopies the crew, the top,
    // the front and the back. Then where on wings and fins the badge and the number are.
    @location(10) @interpolate(flat) mark: vec4f,
    @location(11) @interpolate(flat) badge: vec2f,
}

fn turned(q: vec4f, v: vec3f) -> vec3f {
    return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

// One turn after another.
fn turns(a: vec4f, b: vec4f) -> vec4f {
    return vec4f(a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz), a.w * b.w - dot(a.xyz, b.xyz));
}

// How rudders, flaps and the like are turned around their hinges.
fn swing(corner: Corner, controls: vec4f) -> vec4f {
    let angle = dot(corner.moves * 127., controls) * PI / 360.;
    return vec4f(normalize(corner.axis.xyz + vec3f(0., 1e-9, 0.)) * sin(angle), cos(angle));
}

@vertex fn place(corner: Corner, thing: Thing) -> Skin {
    var out: Skin;
    let swung = swing(corner, thing.controls);
    let hinge = corner.hinge.xyz * thing.stretch;
    // Paint stays where it is on the part.
    out.own = corner.at.xyz * thing.stretch;
    out.near = turned(thing.turn, turned(swung, out.own - hinge) + hinge) + thing.near;
    out.own_normal = corner.normal.xyz;
    out.turn = turns(thing.turn, swung);
    out.stretch = thing.stretch;
    out.normal = turned(out.turn, corner.normal.xyz / thing.stretch);
    out.material = i32(round(corner.at.w * 32767.));
    out.paint = thing.paint;
    out.state = thing.state;
    out.uv = corner.hinge.xy * 4.;
    out.mark = corner.hinge * thing.stretch.x;
    // Hinges don't mark anything.
    if dot(corner.moves, corner.moves) > 0. { out.mark = vec4f(0.); }
    out.badge = vec2f(corner.normal.w, corner.axis.w) * thing.stretch.x;
    out.at = s.view * vec4f(out.near, 1.);
    return out;
}

@vertex fn shade(corner: Corner, thing: Thing) -> @builtin(position) vec4f {
    let hinge = corner.hinge.xyz * thing.stretch;
    let own = turned(swing(corner, thing.controls), corner.at.xyz * thing.stretch - hinge) + hinge;
    return s.shade * vec4f(turned(thing.turn, own) + thing.near, 1.);
}

@vertex fn shade_wide(corner: Corner, thing: Thing) -> @builtin(position) vec4f {
    let hinge = corner.hinge.xyz * thing.stretch;
    let own = turned(swing(corner, thing.controls), corner.at.xyz * thing.stretch - hinge) + hinge;
    return s.wide * vec4f(turned(thing.turn, own) + thing.near, 1.);
}

fn shadow(near: vec3f, n: vec3f) -> f32 {
    let q = s.shade * vec4f(near + n * 0.09, 1.);
    let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
    var sum = 0.;
    for (var i = 0; i < 4; i++) {
        let shift = (vec2f(f32(i & 1), f32(i >> 1u)) - 0.5) * 1.4 / 1536.;
        sum += textureSampleCompareLevel(shadows, compares, uv + shift, q.z - 0.0012);
    }
    let there = max(max(abs(q.x), abs(q.y)), abs(q.z * 2. - 1.)) < 0.98;
    return select(1., sum * 0.25, there);
}

const AIRCRAFT = 0;
const DECK = 1;

struct Plate {
    // Leans the surface over, in the model's own directions.
    tilt: vec3f,
    rough: f32,
    tone: f32,
}

// Nothing here has a place on a picture, so the metal is laid on from three sides. Backwards is
// always the same way, for the streaks.
fn plating(which: i32, p: vec3f, n: vec3f, dx: vec3f, dy: vec3f, size: f32) -> Plate {
    var w = pow(abs(n), vec3f(6.));
    w /= w.x + w.y + w.z;
    let k = 1. / size;
    var out = Plate(vec3f(0.), 0., 0.);
    if w.y > 0.03 {
        let t = textureSampleGrad(plates, tiles, p.xz * k, which, dx.xz * k, dy.xz * k) - 0.5;
        out.tilt += vec3f(t.x, 0., t.y) * w.y;
        out.rough += t.z * w.y;
        out.tone += t.w * w.y;
    }
    if w.x > 0.03 {
        let t = textureSampleGrad(plates, tiles, p.yz * k + 0.31, which, dx.yz * k, dy.yz * k) - 0.5;
        out.tilt += vec3f(0., t.x, t.y) * w.x;
        out.rough += t.z * w.x;
        out.tone += t.w * w.x;
    }
    if w.z > 0.03 {
        let t = textureSampleGrad(plates, tiles, p.xy * k + 0.62, which, dx.xy * k, dy.xy * k) - 0.5;
        out.tilt += vec3f(t.x, t.y, 0.) * w.z;
        out.rough += t.z * w.z;
        out.tone += t.w * w.z;
    }
    out.tilt *= 2.;
    return out;
}

// Light from one direction that bounces off the microscopic facets: Trowbridge and Reitz for how
// they lie, Smith for how they hide each other, Schlick for how much they mirror.
fn facets(n: vec3f, v: vec3f, l: vec3f, rough: f32, mirrors: vec3f) -> vec3f {
    let nl = dot(n, l);
    if nl <= 0. { return vec3f(0.); }
    let h = normalize(v + l);
    let nv = max(dot(n, v), 0.02);
    let nh = max(dot(n, h), 0.);
    let a = rough * rough;
    let k = nh * nh * (a * a - 1.) + 1.;
    let lie = a * a / (k * k);
    let hide = 0.5 / mix(2. * nl * nv, nl + nv, a);
    let fresnel = mirrors + (1. - mirrors) * pow(1. - max(dot(v, h), 0.), 5.);
    return min(lie * hide * fresnel, vec3f(22.)) * nl;
}

// Split-sum environment BRDF approximation (Karis / Lazarov): returns (scale, bias).
fn env_dfg(rough: f32, nv: f32) -> vec2f {
    let r = rough * vec4f(-1., -0.0275, -0.572, 0.022) + vec4f(1., 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    return vec2f(-1.04, 1.04) * a + r.zw;
}

// Disney / Burley roughness-aware diffuse response for authentic matte tactical paints.
fn burley_diffuse(nl: f32, nv: f32, lh: f32, rough: f32) -> f32 {
    let fd90 = 0.5 + 2. * rough * lh * lh;
    let fl = 1. + (fd90 - 1.) * pow(clamp(1. - nl, 0., 1.), 5.);
    let fv = 1. + (fd90 - 1.) * pow(clamp(1. - nv, 0., 1.), 5.);
    return clamp(fl * fv, 0.65, 1.35);
}

// Heat-blued / straw-gold unpainted titanium aft engine shroud (Su-35S, Su-57, F-14, MiG-29, MiG-31).
fn titanium_panel(p: vec3f, heat_band: f32) -> vec3f {
    let seam = step(0.5, fract(p.z * 2.4)) * 0.14;
    let grain = puff(vec3f(p.x * 1.4, p.y * 1.4, p.z * 0.35));
    let raw_ti = vec3f(0.42, 0.40, 0.38) * (0.86 + 0.24 * grain - seam);
    let straw = vec3f(0.54, 0.41, 0.25);
    let violet = vec3f(0.24, 0.27, 0.44);
    let hot_tint = mix(straw, violet, smoothstep(0.32, 0.72, heat_band + (grain - 0.5) * 0.25));
    return mix(raw_ti, hot_tint, smoothstep(0.15, 0.85, heat_band) * 0.62);
}

// Crisp anti-aliased 5-point star signed coverage.
fn star_fill(q: vec2f, soft: f32) -> f32 {
    let r = length(q);
    let turn = abs(fract(atan2(q.x, q.y) / (2. * PI) * 5. + 0.5) - 0.5) * 2. * PI / 5.;
    let k = r * vec2f(cos(turn), sin(turn));
    let inside = 0.78 - k.x - k.y * 2.35;
    return smoothstep(-soft, soft, inside);
}

// Authentic 1:1 national wing insignia per operator airframe (returns rgb + alpha coverage).
fn insignia(camo: i32, q: vec2f, soft: f32) -> vec4f {
    let r = length(q);
    if r > 1.75 { return vec4f(0.); }
    switch camo {
        // USAF / US Navy low-vis tactical Star-and-Bar (F-16C, F-14, F-35A, F-22).
        case 0, 1, 4, 8: {
            let s = star_fill(q / 0.74, soft * 1.3);
            let ring = smoothstep(soft, -soft, abs(r - 0.76) - 0.06);
            let bar_box = smoothstep(soft, -soft, abs(q.x) - 1.52) * smoothstep(soft, -soft, abs(q.y) - 0.26);
            let bar_mid = smoothstep(soft, -soft, abs(q.x) - 1.44) * smoothstep(soft, -soft, abs(q.y) - 0.07);
            let outer_bar = bar_box * step(0.68, abs(q.x));
            let mark = clamp(max(max(s, ring), outer_bar * (1. - bar_mid * 0.55)), 0., 1.);
            let ink = select(vec3f(0.11, 0.125, 0.145), vec3f(0.20, 0.215, 0.232), camo == 4);
            return vec4f(ink, mark * 0.78);
        }
        // RAF / NATO low-vis tactical roundel (Eurofighter Typhoon).
        case 2: {
            let outer = smoothstep(soft, -soft, r - 0.92);
            let inner = smoothstep(soft, -soft, r - 0.42);
            let col = mix(vec3f(0.085, 0.125, 0.195), vec3f(0.24, 0.068, 0.058), inner);
            return vec4f(col, outer * 0.82);
        }
        // French Armee de l'Air low-vis tricolore roundel (Dassault Rafale).
        case 3: {
            let outer = smoothstep(soft, -soft, r - 0.90);
            let mid = smoothstep(soft, -soft, r - 0.62);
            let core = smoothstep(soft, -soft, r - 0.32);
            var col = vec3f(0.24, 0.065, 0.058);
            col = mix(col, vec3f(0.32, 0.34, 0.36), mid);
            col = mix(col, vec3f(0.075, 0.12, 0.21), core);
            return vec4f(col, outer * 0.82);
        }
        // Swedish Flygvapnet low-vis Tre Kronor roundel (JAS 39 Gripen).
        case 6: {
            let disc = smoothstep(soft, -soft, r - 0.88);
            let c0 = smoothstep(soft, -soft, length(q - vec2f(-0.30, 0.24)) - 0.17);
            let c1 = smoothstep(soft, -soft, length(q - vec2f(0.30, 0.24)) - 0.17);
            let c2 = smoothstep(soft, -soft, length(q - vec2f(0.00, -0.30)) - 0.17);
            let crowns = clamp(c0 + c1 + c2, 0., 1.);
            let col = mix(vec3f(0.075, 0.105, 0.155), vec3f(0.45, 0.37, 0.12), crowns);
            return vec4f(col, disc * 0.82);
        }
        // PLAAF low-vis Winged Star-and-Bar (J-20 Mighty Dragon).
        case 7: {
            let s = star_fill(q / 0.72, soft * 1.3);
            let bar = smoothstep(soft, -soft, abs(q.x) - 1.48) * smoothstep(soft, -soft, abs(q.y) - 0.18) * step(0.62, abs(q.x));
            let mark = clamp(max(s, bar), 0., 1.);
            return vec4f(vec3f(0.18, 0.195, 0.215), mark * 0.72);
        }
        // Russian Aerospace Forces (RuAF) iconic Red Star with white & thin red/blue trim (MiG-29, MiG-31, Su-35S, Su-57).
        default: {
            let outer_red = star_fill(q / 1.00, soft * 1.2);
            let white_trim = star_fill(q / 0.90, soft * 1.2);
            let inner_red = star_fill(q / 0.74, soft * 1.2);
            var col = vec3f(0.36, 0.032, 0.028);
            col = mix(col, vec3f(0.66, 0.68, 0.70), white_trim);
            col = mix(col, vec3f(0.42, 0.035, 0.030), inner_red);
            return vec4f(col, outer_red * 0.92);
        }
    }
}

// The land or sea that is seen from the air in this direction, in few looks.
fn below(world: vec3f, d: vec3f) -> vec3f {
    let high = clamp(world.y - max(land_height(clamp(world.xz, vec2f(-s.field.w * 0.49), vec2f(s.field.w * 0.49))), 0.), 1., 3000.);
    let far = high / max(-d.y, 0.16);
    let p = world.xz + d.xz * far;
    var c = vec3f(0.012, 0.050, 0.072);
    var light = s.dim.rgb * 0.5 + s.sunlight.rgb / DAYLIGHT * 0.6;
    if max(abs(p.x), abs(p.y)) < s.field.w * 0.49 {
        let map = on_land(p);
        let baked = textureSampleLevel(relief, once, map, 2.);
        let there = land_height(p);
        let lit = textureSampleLevel(daylight, once, map, 0.);
        if there > 0.1 && !(valley() && baked.b < 0.2) {
            c = mix(vec3f(0.115, 0.125, 0.05), vec3f(0.24, 0.225, 0.20), smoothstep(0.35, 0.65, length(baked.xy * 2. - 1.)));
            if !valley() { c = mix(vec3f(0.42, 0.36, 0.26), c, smoothstep(1.5, 7., there)); }
            c = mix(c, vec3f(0.030, 0.056, 0.020), baked.a);
            if winter() { c = mix(vec3f(0.66, 0.71, 0.78), c, baked.a * 0.6); }
            light = sky_ambient(vec3f(0., 1., 0.)) * lit.g + s.sunlight.rgb * s.sun.y * lit.r;
        } else if !valley() {
            // Shallow water is bright.
            c = mix(vec3f(0.09, 0.27, 0.26), c, smoothstep(0., 9., -there));
        }
    }
    return mix(sky(normalize(vec3f(d.x, 0.03, d.z))) * 0.8, c * light, exp(-far / 7000.));
}

// How far a ray goes until it enters an egg.
fn egg(p: vec3f, d: vec3f, middle: vec3f, size: vec3f) -> f32 {
    let q = (p - middle) / size;
    let r = d / size;
    let a = dot(r, r);
    let b = dot(q, r);
    let c = b * b - a * (dot(q, q) - 1.);
    if c < 0. { return 1e9; }
    let t = (-b - sqrt(c)) / a;
    return select(1e9, t, t > 0.);
}

// What is under the canopy: pilots, their seats and the panel in front of them. `p` is on the
// glass, `d` goes in, and `sun` is in the model's own directions, too.
fn cabin(p: vec3f, d: vec3f, sun: vec3f, lit: f32, mark: vec4f, two: bool) -> vec3f {
    let long = mark.w - mark.z;
    var near = 1e8;
    var color = vec3f(0.020, 0.022, 0.024);
    var n = vec3f(0., 1., 0.);
    var glow = vec3f(0.);
    for (var i = 0; i < select(1, 2, two); i++) {
        let z = mark.z + long * select(0.44, select(0.27, 0.72, i == 1), two);
        let head = vec3f(0., mark.y - 0.31, z);
        let parts = array(
            vec4f(head, 0.),
            vec4f(head + vec3f(0., -0.42, 0.04), 1.),
            vec4f(head + vec3f(0., -0.16, 0.25), 2.),
            vec4f(head + vec3f(0., -0.42, -0.72), 3.),
        );
        var sizes = array(vec3f(0.135, 0.155, 0.165), vec3f(0.27, 0.30, 0.19), vec3f(0.21, 0.42, 0.085), vec3f(0.44, 0.24, 0.30));
        for (var k = 0; k < 4; k++) {
            let part = parts[k];
            let t = egg(p, d, part.xyz, sizes[k]);
            if t >= near { continue; }
            near = t;
            let q = p + d * t - part.xyz;
            n = normalize(q / (sizes[k] * sizes[k]));
            glow = vec3f(0.);
            switch k {
                // Helmet with a dark visor, and a stripe.
                case 0: {
                    let visor = smoothstep(-0.055, -0.065, q.z) * step(q.y, 0.075);
                    color = mix(mix(vec3f(0.50, 0.50, 0.48), vec3f(0.42, 0.07, 0.03), step(abs(q.x), 0.022)), vec3f(0.012, 0.010, 0.014), visor);
                    glow = sky(vec3f(0., 0.3, -0.95)) * visor * 0.18;
                }
                case 1: { color = mix(vec3f(0.075, 0.085, 0.045), vec3f(0.16, 0.13, 0.06), step(abs(abs(q.x) - 0.12), 0.028)); }
                // The handle on top of the seat.
                case 2: { color = mix(vec3f(0.028, 0.028, 0.03), mix(vec3f(0.02), vec3f(0.55, 0.38, 0.02), step(0.5, fract(q.x * 14. + q.y * 9.))), step(0.34, q.y)); }
                default: {
                    color = vec3f(0.022, 0.023, 0.025);
                    glow = vec3f(0.02, 0.22, 0.09) * step(0.55, puff(vec3f(q.xy * 1.9, 0.3))) * step(0., q.z) * (0.15 + 0.85 * s.sunlight.w);
                }
            }
        }
    }
    // Deep down it is dark.
    let depth = clamp((p.y + d.y * min(near, 1.2) - mark.y + 0.95) / 0.8, 0.12, 1.);
    return color * (s.sunlight.rgb * lit * max(dot(n, sun), 0.) + sky_ambient(vec3f(0., 1., 0.)) * depth * (0.55 + 0.45 * n.y)) + glow;
}

struct Pipe { color: vec3f, glow: vec3f }

// Into the nozzle, as deep as it really is: petals, rings that hold the flame, and the turbine.
fn nozzle(p: vec3f, d: vec3f, mark: vec4f, heat: f32) -> Pipe {
    const DEEP = 2.6;
    let q = (p.xy - mark.xy) / mark.w;
    let slope = d.xy;
    let a = max(dot(slope, slope), 1e-5);
    let b = dot(q, slope);
    let wall = (-b + sqrt(max(b * b - a * (dot(q, q) - 1.02), 0.))) / a;
    let back = DEEP / max(-d.z, 0.05);
    let t = min(wall, back);
    let at = q + slope * t;
    let turn = atan2(at.y, at.x) / (2. * PI);
    let deep = -d.z * t / DEEP;
    let hot = mix(vec3f(1.5, 0.20, 0.03), vec3f(11., 5.4, 2.4), heat) * heat;
    if t < back {
        let petal = abs(fract(turn * 18.) - 0.5) * 2.;
        let ring = smoothstep(0.12, 0.02, abs(fract(deep * 3.) - 0.5));
        let bright = 0.35 + 0.65 * smoothstep(0.02, 0.20, 1. - petal);
        return Pipe(vec3f(0.11, 0.10, 0.095) * bright * (1. - 0.7 * deep) * (1. - ring * 0.5), hot * (0.06 + 0.60 * deep * deep) * bright);
    }
    let r = length(at);
    let rings = max(smoothstep(0.075, 0.035, abs(r - 0.74)), smoothstep(0.075, 0.035, abs(r - 0.42)));
    let spokes = smoothstep(0.10, 0.05, abs(fract(turn * 12.) - 0.5)) * step(0.42, r) * step(r, 0.74);
    let hub = smoothstep(0.24, 0.20, r);
    let blades = 0.55 + 0.45 * smoothstep(0.2, 0.5, abs(fract(turn * 40. + r * 0.7) - 0.5));
    let holds = max(max(rings, spokes), hub);
    return Pipe(vec3f(0.035) * blades + 0.05 * holds, hot * mix(0.95 * blades * smoothstep(1.1, 0.5, r), 0.34, holds));
}

// A digit of three by five squares, for 0 to 1 across and down.
fn digit(which: i32, uv: vec2f) -> f32 {
    if min(uv.x, uv.y) < 0. || max(uv.x, uv.y) >= 1. { return 0.; }
    var shapes = array(31599u, 11415u, 29671u, 29647u, 23497u, 31183u, 31215u, 29257u, 31727u, 31695u);
    let cell = vec2u(uv * vec2f(3., 5.));
    return f32((shapes[which] >> (14u - cell.x - cell.y * 3u)) & 1u);
}

// The world as a rough or smooth mirror shows it.
fn surroundings(m: vec3f, rough: f32, world: vec3f, close: bool) -> vec3f {
    let high = normalize(vec3f(m.x, max(m.y, 0.) + 0.02, m.z));
    var up = sky(high);
    if rough < 0.4 && m.y > 0.02 {
        let over = world.xz + m.xz / max(m.y, 0.08) * 2000.;
        let there = cloud_cover(over) * smoothstep(0.03, 0.25, m.y) * step(world.y, CLOUD_LOW);
        up = mix(up, weathered(vec3f(1.05, 0.98, 0.92)), there * 0.6 * (1. - rough * 2.5));
    }
    var under = mix(vec3f(0.035, 0.085, 0.125) * s.dim.rgb, sky(vec3f(high.x, 0.03, high.z)) * 0.5, smoothstep(-0.5, 0., m.y));
    if close && m.y < 0.03 + rough * 0.8 { under = below(world, m); }
    let soft = 0.03 + rough * 0.8;
    return mix(mix(under, up, smoothstep(-soft, soft, m.y)), sky_ambient(m), rough * rough * 0.8);
}

@fragment fn skin(in: Skin, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let far = length(in.near);
    let d = in.near / far;
    var n = normalize(in.normal);
    if dot(n, d) > 0.15 { n = -n; }
    let p = in.own;
    let team = in.paint.rgb;
    let own_n = normalize(in.own_normal);
    let side = abs(own_n);
    let px = dpdx(p);
    let py = dpdy(p);
    let uv_x = dpdx(in.uv);
    let uv_y = dpdy(in.uv);
    let bend_x = dpdx(in.normal);
    let bend_y = dpdy(in.normal);

    var color = vec3f(0.5);
    var rough = 0.42;
    var metal = 0.;
    var coat = 0.;
    var coat_rough = 0.16;
    var iridescence = vec3f(0.);
    var glow = vec3f(0.);
    var open = 1.;
    var tilt = vec3f(0.);
    var plate = Plate(vec3f(0.), 0., 0.);
    if in.material <= 1 || in.material == 4 || in.material == 12 {
        plate = plating(AIRCRAFT, p, own_n, px, py, 7.);
        tilt = plate.tilt;
    } else if in.material >= 5 && in.material <= 10 && in.material != 7 {
        plate = plating(DECK, p, own_n, px, py, 13.);
        tilt = plate.tilt * 0.8;
    }
    switch in.material {
        case 0: {
            // 12 authentic 1:1 real-world military operator liveries in physically based linear RGB,
            // with accurate FS 595 / BS 381C / RuAF / PLAAF tones, dielectric radomes, sawtooth RAM
            // seam tapes, metallic RAM iridescence, bare titanium aft shrouds, and real national insignia.
            let camo = i32(in.state.z) % 16;
            let blot = puff(p / vec3f(13.5, 8.5, 16.5) + f32(camo) * 1.37) + (puff(p / 4.4) - 0.5) * 0.34;
            let blot_b = puff(p / vec3f(9.5, 6.5, 11.5) + f32(camo) * 2.13 + 3.7) + (puff(p / 3.8) - 0.5) * 0.28;
            let k = smoothstep(0.47, 0.53, blot);
            let k2 = smoothstep(0.50, 0.56, blot_b);
            // Sharp 45/60-deg geometric stealth splinter facets (J-20, Gripen).
            let sp_a = sin(p.x * 0.58 + p.z * 0.34 + f32(camo) * 1.1) + 0.52 * cos(p.z * 0.46 - abs(p.x) * 0.30);
            let sp_b = sin(p.x * 0.40 - p.z * 0.55 + 1.4) - 0.45 * cos(abs(p.x) * 0.64 + p.z * 0.26);
            let sp_c = sin(abs(p.x) * 0.72 + p.z * 0.52 - 0.9);
            let splinter_a = smoothstep(0.14, 0.20, sp_a);
            let splinter_b = smoothstep(0.36, 0.42, sp_b);
            // Quantized pixel/digital camouflage grid (operational RuAF Su-57 "Pixel Shark").
            let qpix = floor(p / 0.58);
            let pix_h = hash2(qpix.xz + vec2f(qpix.y * 3.1, 7.3)).x;
            let qpix_fine = floor(p / 0.29);
            let pix_f = hash2(qpix_fine.xz + vec2f(qpix_fine.y * 5.7, 2.1)).x;

            let upper = smoothstep(-0.14, 0.22, in.own_normal.y);
            let under_mask = smoothstep(-0.16, -0.68, in.own_normal.y);
            let le_edge = smoothstep(-0.52, -0.88, in.own_normal.z);
            let panel_var = 1. + (puff(floor(p / 1.45) * 0.37) - 0.5) * 0.08;

            var belly = vec3f(0.26, 0.285, 0.305);
            var belly_mix = 0.55;
            var base_metal = 0.;
            var radome_mask = 0.;
            var ti_shroud = 0.;
            var ram_tape_edge = 0.;

            switch camo {
                // 0: F-16C Viper — USAF Block 50/52 2-Tone Gunship Grey (FS 36118) over Compass Ghost Grey (FS 36270)
                case 0: {
                    let fs36118 = vec3f(0.105, 0.118, 0.134);
                    let fs36270 = vec3f(0.265, 0.284, 0.304);
                    // Signature Viper diagonal side demarcation: dark dorsal spine, upper wings & vertical tail.
                    let dorsal_cut = smoothstep(-0.08, 0.28, in.own_normal.y + smoothstep(-2.0, 2.5, p.z) * 0.22);
                    let spine = smoothstep(1.30, 0.65, abs(p.x)) * smoothstep(-4.9, -3.4, p.z) * upper;
                    let tail_dark = step(2.0, p.z) * smoothstep(0.55, 0.95, p.y);
                    color = mix(fs36270, fs36118, clamp(max(dorsal_cut * 0.92, max(spine, tail_dark)), 0., 1.));
                    // Medium-grey fiberglass radome (FS 36231) with crisp dielectric bulkhead ring.
                    radome_mask = smoothstep(-4.88, -5.06, p.z);
                    let rad_ring = smoothstep(0.06, 0.015, abs(p.z + 4.96));
                    color = mix(color, vec3f(0.175, 0.188, 0.204), radome_mask);
                    color = mix(color, vec3f(0.065, 0.072, 0.080), rad_ring * 0.75);
                    // Flat charcoal anti-glare strip ahead of canopy + bare gunmetal M61 Vulcan port on left strake.
                    let antiglare = step(abs(p.x), 0.34) * step(-5.15, p.z) * step(p.z, -4.45) * upper;
                    color = mix(color, vec3f(0.032, 0.035, 0.040), antiglare * 0.88);
                    let gun_port = smoothstep(0.32, 0.10, length(p.xz - vec2f(-0.92, -1.65))) * upper;
                    color = mix(color, vec3f(0.04, 0.04, 0.042), gun_port * 0.75);
                    belly = vec3f(0.285, 0.305, 0.325);
                    belly_mix = 0.70;
                    rough = 0.48 + plate.rough * 0.40 + antiglare * 0.30;
                    coat = 0.14 * (1. - antiglare);
                    coat_rough = 0.28;
                }
                // 1: F-14 Tomcat — US Navy 3-Tone TPS (FS 35237 Blue-Grey / FS 36320 Dark Ghost / FS 36375 Light Ghost)
                case 1: {
                    let fs35237 = vec3f(0.155, 0.186, 0.220);
                    let fs36320 = vec3f(0.242, 0.265, 0.288);
                    let fs36375 = vec3f(0.338, 0.356, 0.372);
                    color = mix(fs36320, fs35237, upper * (0.48 + 0.52 * k));
                    // Warm cream-tan fiberglass AWG-9 radome (FS 33613/36440) + iconic flat-black "raccoon" anti-glare mask.
                    radome_mask = smoothstep(-7.45, -7.75, p.z);
                    let rad_ring = smoothstep(0.08, 0.02, abs(p.z + 7.58));
                    color = mix(color, vec3f(0.415, 0.388, 0.336), radome_mask);
                    color = mix(color, vec3f(0.055, 0.058, 0.064), rad_ring * 0.7);
                    let mask = step(abs(p.x), 0.52) * step(-7.62, p.z) * step(p.z, -5.2) * upper;
                    color = mix(color, vec3f(0.025, 0.028, 0.032), mask * 0.90);
                    // Unpainted heat-tinted twin titanium engine shrouds & dark wing-glove sweep seals.
                    ti_shroud = smoothstep(6.75, 7.25, p.z) * step(abs(p.x), 2.35) * step(p.y, 0.85);
                    let glove_seal = smoothstep(0.45, 0.15, abs(abs(p.x) - 2.35)) * step(1.6, p.z) * step(p.z, 4.6) * upper;
                    color = mix(color, vec3f(0.045, 0.048, 0.052), glove_seal * 0.75);
                    belly = fs36375;
                    belly_mix = 0.78;
                    rough = 0.44 + 0.10 * k + plate.rough * 0.45 + mask * 0.32;
                    coat = 0.22 * (1. - mask);
                    coat_rough = 0.24;
                }
                // 2: Eurofighter Typhoon — RAF / Luftwaffe Camouflage Grey (BS 381C 626 Barley Grey / FS 36314)
                case 2: {
                    let barley = vec3f(0.242, 0.260, 0.276);
                    let barley_weathered = vec3f(0.212, 0.230, 0.248);
                    color = mix(barley_weathered, barley, 0.45 + 0.55 * k);
                    // Slightly paler warm dielectric radome (BS 381C 637) + crisp radome seam.
                    radome_mask = smoothstep(-5.28, -5.50, p.z);
                    color = mix(color, vec3f(0.298, 0.308, 0.316), radome_mask);
                    // Dark matte carbon-composite leading-edge strips on delta wing & canards.
                    let le_carbon = le_edge * step(1.1, abs(p.x));
                    color = mix(color, vec3f(0.072, 0.080, 0.092), le_carbon * 0.72);
                    // Dark titanium aft EJ200 engine shroud.
                    ti_shroud = smoothstep(5.35, 5.75, p.z) * step(abs(p.x), 1.35) * step(p.y, 0.85);
                    belly = vec3f(0.262, 0.278, 0.294);
                    belly_mix = 0.45;
                    rough = 0.50 + plate.rough * 0.42;
                    coat = 0.12;
                    coat_rough = 0.30;
                }
                // 3: Dassault Rafale — French Armee de l'Air Satin Blue-Grey (Celomer 1620 / FS 36320)
                case 3: {
                    let celomer = vec3f(0.184, 0.210, 0.240);
                    let celomer_dark = vec3f(0.156, 0.180, 0.208);
                    color = mix(celomer_dark, celomer, 0.5 + 0.5 * k);
                    // Darker low-observable charcoal-slate fiberglass radome + light dielectric collar ring.
                    radome_mask = smoothstep(-5.18, -5.42, p.z);
                    let collar = smoothstep(0.06, 0.015, abs(p.z + 5.26));
                    color = mix(color, vec3f(0.112, 0.128, 0.148), radome_mask);
                    color = mix(color, vec3f(0.26, 0.28, 0.30), collar * 0.65);
                    // Dark SPECTRA EW sensor pods on fin tip & intake shoulders + bare metallic M88 aft shroud.
                    let spectra = step(2.6, p.y) * step(3.5, p.z);
                    color = mix(color, vec3f(0.068, 0.076, 0.088), spectra * 0.75);
                    ti_shroud = smoothstep(5.15, 5.55, p.z) * step(abs(p.x), 1.40) * step(p.y, 0.75);
                    belly = vec3f(0.215, 0.240, 0.268);
                    belly_mix = 0.42;
                    // Real Rafales carry a signature smooth satin polyurethane topcoat.
                    rough = 0.34 + plate.rough * 0.38;
                    coat = 0.34;
                    coat_rough = 0.18;
                }
                // 4: F-35A Lightning II — USAF / NATO / Finnish Air Force Have Glass V Metallic Charcoal RAM
                case 4: {
                    let hg_base = mix(vec3f(0.062, 0.068, 0.078), vec3f(0.088, 0.096, 0.110), k * 0.65);
                    // Authentic lighter-grey matte dielectric sawtooth RAM panel tape borders (FS 36270).
                    let saw_a = abs(fract((p.x + p.z * 0.44) * 0.52) - 0.5);
                    let saw_b = abs(fract((abs(p.x) * 0.62 - p.z * 0.48) * 0.48) - 0.5);
                    let ram_tape = max(smoothstep(0.042, 0.014, saw_a), smoothstep(0.042, 0.014, saw_b)) * 0.78;
                    let le_ram = smoothstep(-0.42, -0.82, in.own_normal.z) * 0.85;
                    let tape_mask = clamp(max(ram_tape * 0.78, le_ram), 0., 0.90);
                    let tape_col = vec3f(0.212, 0.226, 0.242);
                    color = mix(hg_base, tape_col, tape_mask);
                    // Smooth dielectric radome nose cone (non-metallic, slightly lighter matte grey).
                    radome_mask = smoothstep(-5.35, -5.60, p.z);
                    color = mix(color, vec3f(0.145, 0.156, 0.172), radome_mask);
                    ram_tape_edge = tape_mask * (1. - radome_mask);
                    belly = vec3f(0.076, 0.084, 0.096);
                    belly_mix = 0.28;
                    // Have Glass V iron-ball metallic graphite RAM sheen, broken by matte dielectric tape!
                    base_metal = 0.36 * (1. - tape_mask * 0.92) * (1. - radome_mask);
                    iridescence = vec3f(0.18, 0.195, 0.225) * (1. - tape_mask) * (1. - radome_mask);
                    rough = mix(0.30 + 0.06 * k + plate.rough * 0.30, 0.60, max(tape_mask, radome_mask * 0.6));
                    coat = 0.18 * (1. - tape_mask);
                    coat_rough = 0.22;
                }
                // 5: MiG-29 Fulcrum — Classic RuAF 2-Tone Grey-Green (FS 34258) & Light Blue-Grey (FS 36375)
                case 5: {
                    let ru_green = vec3f(0.142, 0.186, 0.154);
                    let ru_grey = vec3f(0.268, 0.296, 0.312);
                    color = mix(ru_grey, ru_green, smoothstep(0.45, 0.51, blot) * upper);
                    // Dark olive-grey dielectric radome + matching dielectric fin tips.
                    radome_mask = smoothstep(-5.58, -5.85, p.z);
                    let fin_dielectric = step(2.65, p.y) * step(3.0, p.z);
                    color = mix(color, vec3f(0.105, 0.120, 0.108), clamp(radome_mask + fin_dielectric * 0.9, 0., 1.));
                    // Classic unpainted steel/titanium aft twin RD-33 engine shrouds.
                    ti_shroud = smoothstep(4.75, 5.25, p.z) * step(abs(p.x), 1.95) * step(p.y, 0.72);
                    belly = vec3f(0.285, 0.345, 0.398);
                    belly_mix = 0.76;
                    rough = 0.46 + 0.10 * k + plate.rough * 0.45;
                    coat = 0.16;
                    coat_rough = 0.26;
                }
                // 6: JAS 39 Gripen — Swedish Air Force (Flygvapnet) 2-Tone Nordic Grey + Crisp Angular Splinter
                case 6: {
                    let dark_nordic = vec3f(0.128, 0.148, 0.168);
                    let mid_nordic = vec3f(0.205, 0.228, 0.248);
                    let light_nordic = vec3f(0.292, 0.318, 0.340);
                    // Authentic Flygvapnet upper-dark / lower-light split with subtle angular splinter facets.
                    let s1 = smoothstep(0.02, 0.08, sin(p.x * 0.76 + p.z * 0.48) + 0.48 * cos(p.z * 0.60 - abs(p.x) * 0.42));
                    let s2 = smoothstep(0.28, 0.34, sin(p.z * 0.46 - p.x * 0.66 + 1.1));
                    let upper_camo = mix(mix(dark_nordic, mid_nordic, s1 * 0.75), light_nordic, s2 * (1. - s1) * 0.55);
                    color = mix(light_nordic, upper_camo, upper);
                    // Dark matte charcoal-slate fiberglass radome + light dielectric fin cap.
                    radome_mask = smoothstep(-4.78, -5.00, p.z);
                    color = mix(color, vec3f(0.088, 0.100, 0.114), radome_mask);
                    ti_shroud = smoothstep(5.45, 5.85, p.z) * step(abs(p.x), 0.95) * step(p.y, 0.65);
                    belly = light_nordic;
                    belly_mix = 0.80;
                    rough = 0.46 + plate.rough * 0.42;
                    coat = 0.16;
                    coat_rough = 0.26;
                }
                // 7: J-20 Mighty Dragon — PLAAF Low-Vis Metallic Silver-Slate Geometric Stealth Splinter
                case 7: {
                    let dark_g = vec3f(0.078, 0.088, 0.102);
                    let mid_g = vec3f(0.152, 0.168, 0.186);
                    let silver_g = vec3f(0.242, 0.260, 0.280);
                    let facet_mix = mix(mix(dark_g, mid_g, splinter_b), silver_g, splinter_a * (1. - 0.35 * smoothstep(0.2, 0.3, sp_c)));
                    color = facet_mix;
                    // Lighter dielectric radome + matte grey leading-edge RAM tape.
                    radome_mask = smoothstep(-7.55, -7.88, p.z);
                    let le_ram = smoothstep(-0.46, -0.82, in.own_normal.z) * 0.78;
                    color = mix(color, vec3f(0.185, 0.200, 0.218), clamp(max(radome_mask, le_ram * 0.65), 0., 1.));
                    belly = vec3f(0.195, 0.212, 0.230);
                    belly_mix = 0.48;
                    base_metal = 0.36 * (1. - radome_mask) * (1. - le_ram * 0.8);
                    iridescence = vec3f(0.20, 0.22, 0.25) * (1. - radome_mask);
                    rough = mix(0.29 + plate.rough * 0.32, 0.56, max(radome_mask * 0.65, le_ram));
                    coat = 0.22 * (1. - le_ram);
                    coat_rough = 0.20;
                }
                // 8: F-22 Raptor — USAF "Raptor Sheen" Metallic Mod Eagle (FS 36176 / FS 36251 + Pearlescent RAM)
                case 8: {
                    let mod_dark = vec3f(0.108, 0.120, 0.136);
                    let mod_light = vec3f(0.222, 0.238, 0.258);
                    // Wavy Mod Eagle air-superiority blotches.
                    let mod_mix = smoothstep(0.45, 0.55, blot);
                    color = mix(mod_dark, mod_light, mod_mix);
                    // Signature lighter matte dielectric RAM leading-edge tapes, weapon-bay sawtooth seams & radome.
                    let saw = abs(fract((p.x * 0.55 + p.z * 0.42)) - 0.5);
                    let saw_tape = smoothstep(0.032, 0.010, saw) * step(-4.0, p.z) * step(p.z, 4.5) * 0.52;
                    let le_ram = smoothstep(-0.40, -0.78, in.own_normal.z);
                    radome_mask = smoothstep(-6.85, -7.18, p.z);
                    let tape_mask = clamp(max(le_ram * 0.82, saw_tape), 0., 0.88);
                    let ram_light = vec3f(0.285, 0.300, 0.316);
                    color = mix(color, ram_light, clamp(max(tape_mask, radome_mask * 0.85), 0., 0.92));
                    ram_tape_edge = tape_mask * (1. - radome_mask);
                    belly = vec3f(0.195, 0.212, 0.230);
                    belly_mix = 0.42;
                    // Authentic F-22 Metallic Raptor Sheen: high metallic conductance + warm silver-champagne grazing iridescence!
                    base_metal = 0.48 * (1. - tape_mask * 0.92) * (1. - radome_mask);
                    iridescence = vec3f(0.32, 0.29, 0.24) * (1. - tape_mask) * (1. - radome_mask);
                    rough = mix(0.27 + 0.05 * k + plate.rough * 0.28, 0.58, max(tape_mask, radome_mask * 0.65));
                    coat = 0.26 * (1. - tape_mask);
                    coat_rough = 0.18;
                }
                // 9: MiG-31 Foxhound — RuAF High-Altitude Arctic Interceptor Steel-Grey + Jet-Black Radome
                case 9: {
                    let steel_a = vec3f(0.258, 0.280, 0.302);
                    let steel_b = vec3f(0.298, 0.318, 0.338);
                    color = mix(steel_a, steel_b, k * 0.55);
                    // High-temperature jet-black dielectric radome with crisp white dielectric nose tip & bulkhead ring.
                    radome_mask = smoothstep(-7.78, -8.10, p.z);
                    let nose_tip = smoothstep(-10.45, -10.70, p.z);
                    let rad_ring = smoothstep(0.08, 0.02, abs(p.z + 7.92));
                    color = mix(color, vec3f(0.042, 0.046, 0.052), radome_mask);
                    color = mix(color, vec3f(0.64, 0.66, 0.68), clamp(max(nose_tip, rad_ring * 0.75), 0., 1.));
                    let antiglare = step(abs(p.x), 0.46) * step(-8.05, p.z) * step(p.z, -6.9) * upper;
                    color = mix(color, vec3f(0.024, 0.027, 0.031), antiglare * 0.90);
                    // Huge unpainted heat-tinted titanium/nickel-steel twin D-30F6 engine nacelles.
                    ti_shroud = smoothstep(7.25, 7.80, p.z) * step(abs(p.x), 2.35) * step(p.y, 1.05);
                    belly = vec3f(0.295, 0.318, 0.340);
                    belly_mix = 0.45;
                    base_metal = 0.14 * (1. - radome_mask) * (1. - antiglare);
                    rough = 0.42 + plate.rough * 0.45 + antiglare * 0.35;
                    coat = 0.18 * (1. - antiglare);
                    coat_rough = 0.25;
                }
                // 10: Su-35S Flanker-E — Iconic RuAF 3-Tone Sky-Blue / Teal / Deep Navy + White Radome & Titanium Shrouds
                case 10: {
                    let sky_blue = vec3f(0.228, 0.368, 0.488);
                    let teal_blue = vec3f(0.102, 0.214, 0.318);
                    let navy_blue = vec3f(0.048, 0.088, 0.158);
                    color = mix(sky_blue, teal_blue, smoothstep(0.43, 0.49, blot));
                    color = mix(color, navy_blue, k2 * upper);
                    // Unmistakable bright off-white dielectric fiberglass radome & dielectric fin-tip caps.
                    radome_mask = smoothstep(-7.62, -7.90, p.z);
                    let fin_cap = step(3.12, p.y) * step(4.3, p.z);
                    let tail_sting = smoothstep(8.2, 8.7, p.z) * step(abs(p.x), 0.48);
                    color = mix(color, vec3f(0.66, 0.68, 0.70), clamp(radome_mask + fin_cap * 0.90 + tail_sting * 0.85, 0., 1.));
                    // Iconic unpainted heat-blued & straw-gold titanium twin AL-41F1S engine nacelles!
                    ti_shroud = smoothstep(5.95, 6.50, p.z) * step(0.42, abs(p.x)) * step(abs(p.x), 2.55) * step(p.y, 0.85);
                    belly = vec3f(0.305, 0.432, 0.542);
                    belly_mix = 0.82;
                    rough = 0.38 + 0.08 * k + plate.rough * 0.42;
                    coat = 0.28;
                    coat_rough = 0.20;
                }
                // 11: Su-57 Felon — Operational RuAF "Pixel Shark" (Bort 051 / Production T-50 Digital Livery)
                default: {
                    // Sharp quantized pixel "shark" inner silhouette along cockpit/spine/roots over pale ice-blue outer wings.
                    let shark_dist = abs(p.x) + max(0., -p.z - 5.2) * 0.65 - smoothstep(2.0, 6.0, p.z) * 0.45;
                    let shark_core = smoothstep(4.15, 2.05, shark_dist) * upper;
                    let pix_noise = (pix_h - 0.5) * 0.46 + (pix_f - 0.5) * 0.14;
                    let pixel_dark = step(0.49, shark_core + pix_noise);
                    let pixel_mid = step(0.31, shark_core + pix_noise * 0.85);
                    let ice_blue = vec3f(0.47, 0.535, 0.595);
                    let slate_blue = vec3f(0.142, 0.202, 0.272);
                    let shark_dark = vec3f(0.036, 0.048, 0.070);
                    color = mix(mix(ice_blue, slate_blue, pixel_mid), shark_dark, pixel_dark);
                    // Crisp white dielectric radome tip + subtle pale EW wingtip strips.
                    radome_mask = smoothstep(-7.68, -7.98, p.z);
                    let rad_ring = smoothstep(0.07, 0.018, abs(p.z + 7.82));
                    color = mix(color, vec3f(0.66, 0.69, 0.72), radome_mask);
                    color = mix(color, vec3f(0.18, 0.22, 0.26), rad_ring * 0.6);
                    // Exposed heat-tinted titanium aft nozzle fairings.
                    ti_shroud = smoothstep(6.45, 7.00, p.z) * step(0.45, abs(p.x)) * step(abs(p.x), 2.55) * step(p.y, 0.78);
                    belly = vec3f(0.46, 0.53, 0.60);
                    belly_mix = 0.84;
                    base_metal = (0.18 * pixel_dark + 0.08 * (1. - pixel_dark)) * (1. - radome_mask);
                    iridescence = vec3f(0.12, 0.16, 0.22) * pixel_dark * (1. - radome_mask);
                    rough = 0.36 + 0.06 * (1. - pixel_dark) + plate.rough * 0.36;
                    coat = 0.22;
                    coat_rough = 0.22;
                }
            }

            // Countershaded underside belly transition (respecting radome).
            color = mix(color, belly, under_mask * belly_mix * (1. - radome_mask));

            // Apply exposed heat-blued / straw-gold titanium aft engine shrouds on fixed fuselage nacelles!
            let shroud = ti_shroud * step(0.001, in.mark.w);
            if shroud > 0.01 {
                let heat_band = smoothstep(0.0, 2.2, p.z - (in.mark.z - 2.2)) + in.state.x * 0.25;
                let ti_col = titanium_panel(p, clamp(heat_band, 0., 1.));
                color = mix(color, ti_col, shroud);
                base_metal = mix(base_metal, 0.92, shroud);
                rough = mix(rough, 0.28 + plate.rough * 0.25, shroud);
                coat *= 1. - shroud;
                iridescence = mix(iridescence, vec3f(0.32, 0.28, 0.38), shroud * 0.45);
            }

            // Authentic subtle squadron identification flash on top fin tip & slim tactical wingtip band
            // (keeps 1:1 real-world camo intact while maintaining instant close-in squadron identity).
            let fin_tip = smoothstep(0.84, 0.87, p.y / in.paint.w) * step(0.45, side.x);
            let wing_band = smoothstep(0.92, 0.935, abs(p.x) / in.state.w) * step(abs(p.x) / in.state.w, 0.965);
            let sq_mask = clamp(fin_tip + wing_band, 0., 1.) * (1. - shroud);
            // Slightly desaturated realistic tactical squadron paint rather than neon gloss.
            let sq_paint = mix(team, vec3f(dot(team, vec3f(0.3, 0.59, 0.11))), 0.22);
            color = mix(color, sq_paint, sq_mask * 0.82);

            // Real-world weathering: maintenance panel variation, sun fade & micro-rivet tone.
            color *= panel_var;
            color *= 0.90 + 0.20 * puff(p / vec3f(6., 3., 1.7) + 0.3);
            color *= max(1. + plate.tone * 1.75, 0.14);

            // Subtle raised normal step on F-35A / F-22 dielectric RAM panel tape edges.
            if ram_tape_edge > 0.05 {
                tilt += vec3f(0., 0., (ram_tape_edge - 0.5) * 0.22);
            }

            // Exhaust soot & thermal grime behind engine nozzles.
            if in.mark.w > 0. {
                let near = length((p - in.mark.xyz) * vec3f(1., 1., 0.55));
                let soot = smoothstep(2.4, 0.5, near) * (0.45 + 0.8 * puff(vec3f(p.x * 0.35, p.y * 0.35, p.z * 0.08)));
                color = mix(color, vec3f(0.028, 0.025, 0.023), clamp(soot, 0., 0.72));
                rough = mix(rough, 0.68, clamp(soot, 0., 1.));
                coat *= 1. - clamp(soot, 0., 1.);
            }

            // Airflow erosion & subtle bare-metal wear along high-speed leading edges (non-stealth / non-radome).
            let worn = smoothstep(-0.55, -0.95, in.own_normal.z) * smoothstep(0.38, 0.68, puff(p / vec3f(0.9, 0.9, 1.4))) * (1. - radome_mask);
            color = mix(color, color * 1.24 + 0.022, worn * 0.55);

            // Authentic 1:1 national insignia on upper/lower wings, and tactical bort/tail number on vertical fins.
            if side.y > 0.72 && in.badge.x != 0. {
                let q_ins = vec2f(abs(p.x) - in.state.w * 0.58, in.badge.x - p.z) / 0.64;
                let soft = clamp((length(px) + length(py)) * 1.4, 0.015, 0.09);
                let mark = insignia(camo, q_ins, soft);
                color = mix(color, mark.rgb, mark.a);
                base_metal *= 1. - mark.a * 0.85;
                rough = mix(rough, 0.52, mark.a * 0.6);
            }
            if side.x > 0.6 && p.y > in.paint.w * 0.25 && in.badge.y != 0. {
                let text = vec2f((in.badge.y - p.z) * sign(in.own_normal.x) / 0.92 + 0.5, (in.paint.w * 0.42 - p.y) / 0.56 + 0.5) * vec2f(2.2, 1.);
                let number = i32(in.state.z) / 16;
                let ink = digit(number / 10, text) + digit(number % 10, text - vec2f(1.2, 0.));
                // Russian aircraft carry crisp red/white-outlined bort numbers; Western aircraft carry low-vis charcoal stencils.
                let is_ru = camo == 5 || camo == 9 || camo == 10 || camo == 11;
                let num_col = select(color * 0.20, vec3f(0.45, 0.045, 0.038), is_ru);
                color = mix(color, num_col, ink * 0.88);
            }

            // Electroluminescent slime-light formation strips (glow green at night for close formation flying).
            let along = p.z / in.stretch.x;
            let strip = step(0.72, side.x) * max(
                step(abs(along + 0.60), 0.050) * step(abs(p.y - 0.10), 0.055),
                step(abs(p.z - in.badge.y), 0.75) * step(abs(p.y - in.paint.w * 0.27), 0.05));
            color = mix(color, vec3f(0.32, 0.35, 0.22), strip);
            glow = vec3f(0.30, 0.95, 0.38) * strip * s.sunlight.w * 0.55;

            // Bare-aluminum/titanium panel edge scratches + RAM metallic conductivity.
            let scratch = smoothstep(0.31, 0.43, plate.tone) * (1. - radome_mask);
            metal = max(scratch * 0.92, base_metal);
            color = mix(color, vec3f(0.56, 0.57, 0.59), scratch * 0.88);
            rough = mix(rough, 0.24, scratch * 0.8);
            // Dielectric fiberglass radome always stays strictly non-metallic with smooth semi-gloss coat.
            if radome_mask > 0.5 {
                metal = 0.;
                coat = max(coat, 0.24);
                coat_rough = 0.22;
            }
        }
        case 1: {
            // Titanium rings, blue and golden from the heat.
            let ring = fract(p.z * 3.);
            let heat = puff(vec3f(p.z * 0.23, p.x * 0.05, p.y * 0.05));
            color = mix(vec3f(0.40, 0.37, 0.35), mix(vec3f(0.50, 0.34, 0.20), vec3f(0.24, 0.27, 0.42), smoothstep(0.4, 0.6, heat)), 0.55);
            color *= 0.75 + 0.25 * step(0.5, ring);
            tilt = tilt * 0.4 + vec3f(0., 0., 1.) * (smoothstep(0.0, 0.12, abs(ring - 0.5)) - 1.) * sign(ring - 0.5) * 0.45;
            metal = 1.;
            rough = 0.34 + plate.rough * 0.3;
            // Towards the back.
            glow = vec3f(5.5, 1.5, 0.28) * in.state.x * smoothstep(4.5, 9., p.z) * 0.14;
            let last = in.mark.z - p.z;
            if in.mark.w > 0. && last < 1.05 {
                // Petals that overlap, each with its own colour, sooty where the fire comes out.
                let to = p.xy - in.mark.xy;
                let turn = atan2(to.y, to.x) / (2. * PI) * 18.;
                let k = fract(turn);
                let gap = smoothstep(0.10, 0.02, min(k, 1. - k));
                let own = hash2(vec2f(floor(turn), 3.7)).x;
                color = mix(vec3f(0.27, 0.25, 0.24), vec3f(0.36, 0.27, 0.20), own) * (0.85 + 0.3 * own);
                color = mix(color, vec3f(0.035, 0.03, 0.03), max(gap * 0.85, smoothstep(0.45, 0., last) * 0.55));
                tilt = tilt * 0.3 + vec3f(-to.y, to.x, 0.) / max(length(to), 0.01) * ((k - 0.5) * 0.45);
                rough = 0.38 + 0.2 * own;
                glow *= smoothstep(1.05, 0., last);
            }
        }
        case 2: {
            color = vec3f(0.02);
            rough = 0.7;
            open = 0.6;
            // Embers when idle, white with the afterburner.
            glow = mix(vec3f(1.0, 0.13, 0.02), vec3f(9., 4.2, 1.6), in.state.x) * in.state.x * smoothstep(0.35, 1., in.own_normal.z) * step(3., p.z);
            if in.mark.w > 0. && in.own_normal.z > 0.35 && length(p.xy - in.mark.xy) < in.mark.w * 1.35 {
                let into = turned(vec4f(-in.turn.xyz, in.turn.w), d);
                if into.z < -0.05 {
                    let deep = nozzle(p, into, in.mark, in.state.x);
                    color = deep.color;
                    glow = deep.glow;
                    open = 0.5;
                }
            }
        }
        case 3: {
            color = vec3f(0.012, 0.014, 0.016);
            rough = 0.05;
            // Bows hold the glass in front of the pilot and behind.
            if in.mark.w > in.mark.z {
                let two = in.mark.x > 0.15 * in.stretch.x;
                let long = in.mark.w - in.mark.z;
                let bows = min(abs(p.z - in.mark.z - long * select(0.25, 0.14, two)), abs(p.z - in.mark.z - long * select(0.70, 0.50, two)));
                metal = smoothstep(0.045, 0.035, bows);
            }
        }
        case 4: { color = team * max(1. + plate.tone * 1.5, 0.1); rough = 0.34; }
        case 5: {
            color = vec3f(0.33, 0.36, 0.39) * (1. + plate.tone);
            rough = 0.52 + plate.rough * 0.3;
            // Rust runs down the hull.
            let rust = smoothstep(0.55, 0.78, puff(vec3f(p.x / 3., p.y / 31., p.z / 3.)) + 0.12 * (1. - p.y / 18.)) * step(side.y, 0.6);
            color = mix(color, vec3f(0.17, 0.075, 0.035), rust * 0.6);
            rough = mix(rough, 0.85, rust);
        }
        case 6: {
            color = vec3f(0.13, 0.135, 0.14) * (0.85 + 0.3 * puff(p / 23.)) * (1. + plate.tone * 1.7);
            rough = mix(0.66 + plate.rough * 0.6, 0.24, s.rim.w * 0.7);
            // Analytic night/dusk deck-edge flood pools so carriers illuminate their flight decks.
            if s.sunlight.w > 0.05 && side.y > 0.7 {
                let along = fract((p.z + 120.) / 34.) - 0.5;
                let edge_dist = min(abs(p.x - 19.), abs(p.x + 19.));
                let pool = exp(-(edge_dist * edge_dist * 0.035 + along * along * 4.5));
                let bow = exp(-dot(p.xz - vec2f(0., -118.), p.xz - vec2f(0., -118.)) * 0.004);
                glow = (vec3f(1.25, 0.90, 0.48) * pool * 0.65 + vec3f(0.35, 0.95, 0.55) * bow * 0.45) * s.sunlight.w;
            }
        }
        case 7: { color = vec3f(0.75); rough = 0.4; }
        case 8: { color = vec3f(0.16, 0.17, 0.18) * (1. + plate.tone); rough = 0.5 + plate.rough * 0.3; }
        case 9: { color = vec3f(0.24, 0.035, 0.03); rough = 0.6; }
        case 10: { color = vec3f(0.62, 0.45, 0.10); rough = 0.6; }
        case 11: {
            // High-definition Nordic timber/clapboard houses with white window frames, mullions, stone plinths & warm rooms.
            let wall = select(p.xy, p.zy, side.x > side.z);
            let fw = length(fwidth(wall));
            let soft = 1. - smoothstep(0.5, 1.6, fw);
            let fine_wood = 1. - smoothstep(0.08, 0.38, fw);
            let pane = fract(wall / vec2f(3.4, 3.3));
            let is_wall = step(side.y, 0.5);
            let has_win = step(0., in.state.w) * is_wall;
            let frame_box = has_win * step(0.17, pane.x) * step(pane.x, 0.83) * step(0.25, pane.y) * step(pane.y, 0.85);
            let window = has_win * step(0.22, pane.x) * step(pane.x, 0.78) * step(0.30, pane.y) * step(pane.y, 0.80);
            let mullion = window * max(
                step(abs(pane.x - 0.50), 0.025),
                step(abs(pane.y - 0.56), 0.028)
            ) * fine_wood;

            // Vertical Nordic timber clapboard planks + concrete stone foundation plinth + eaves shadow.
            let plank = fract(wall.x * 4.2);
            let groove = smoothstep(0.08, 0.01, min(plank, 1. - plank)) * fine_wood * is_wall;
            let plank_tone = 0.94 + 0.12 * hash2(vec2f(floor(wall.x * 4.2), in.state.w)).x;
            let plinth = is_wall * (1. - smoothstep(0.55, 0.95, p.y));
            var wall_col = in.paint.rgb * mix(1., plank_tone * (1. - groove * 0.28), fine_wood);
            wall_col = mix(wall_col, vec3f(0.24, 0.245, 0.24) * (0.85 + 0.3 * puff(p * 1.6)), plinth * 0.92);
            // White painted Nordic window trim frames & cross-mullions.
            wall_col = mix(wall_col, vec3f(0.76, 0.77, 0.75), max(frame_box - window, mullion) * soft * 0.92);

            let glass_mask = window * (1. - mullion);
            color = mix(wall_col, vec3f(0.045, 0.058, 0.078), glass_mask * mix(0.45, 1., soft) * 0.92);
            rough = mix(0.84, 0.06, glass_mask * soft);

            // Recessed window bevels + subtle timber siding normal ridges.
            let edge = smoothstep(vec2f(0.05), vec2f(0.), abs(abs(pane - vec2f(0.5, 0.55)) - vec2f(0.28, 0.25))) * sign(pane - vec2f(0.5, 0.55));
            let hangs = (hash2(floor(wall / vec2f(3.4, 3.3)) * 1.7 + in.state.w) - 0.5) * 0.05 * glass_mask;
            let plank_tilt = (plank - 0.5) * 0.28 * fine_wood * is_wall * (1. - frame_box) * (1. - plinth);
            let lean = (edge * 0.55 * has_win * step(0.16, pane.x) * step(pane.x, 0.84) * step(0.24, pane.y) * step(pane.y, 0.86) + hangs) * soft;
            tilt = select(vec3f(lean.x + plank_tilt, lean.y, 0.), vec3f(0., lean.y, lean.x + plank_tilt), side.x > side.z);

            let on = step(0.78 - 0.42 * s.sunlight.w, hash2(floor(wall / vec2f(3.4, 3.3)) + in.state.w).x);
            glow = vec3f(1.65, 0.96, 0.40) * glass_mask * on * mix(0.35, 1., soft) * 0.85;
        }
        case 12: { color = in.paint.rgb * max(1. + plate.tone * 1.5, 0.1); rough = 0.5 + plate.rough * 0.4; metal = smoothstep(0.3, 0.42, plate.tone); }
        case 13: {
            // Nordic standing-seam metal & corrugated roofs (charcoal steel, iron-red, slate zinc).
            let r_pick = fract(in.state.w);
            var roof_col = vec3f(0.046, 0.052, 0.060);
            if r_pick > 0.62 {
                roof_col = vec3f(0.23, 0.042, 0.024);
            } else if r_pick > 0.36 {
                roof_col = vec3f(0.11, 0.125, 0.138);
            }
            let seam_u = p.x * 2.1;
            let seam_soft = 1. - smoothstep(0.12, 0.55, fwidth(seam_u));
            let seam = smoothstep(0.12, 0.02, abs(fract(seam_u) - 0.5));
            color = roof_col * (0.90 + 0.18 * puff(p / 5.)) * (1. - seam * 0.22 * seam_soft);
            tilt = vec3f(sin(seam_u * 2. * PI) * 0.42 * seam_soft, 0., 0.);
            metal = 0.24;
            rough = 0.44 + 0.16 * puff(p / 3.5);
            coat = 0.18;
            coat_rough = 0.24;
        }
        case 21: {
            // Corrugated sheets with rust along the seams.
            let wave = p.x * 5.2;
            let soft = 1. - smoothstep(0.15, 0.7, fwidth(wave));
            tilt = vec3f(cos(wave * 2. * PI) * 0.55 * soft, 0., 0.);
            let seam = smoothstep(0.06, 0.02, abs(fract(p.x / 6.5) - 0.5) - 0.44 + 0.44 * step(0.1, soft));
            let rust = smoothstep(0.50, 0.75, puff(vec3f(p.x / 9., p.y / 40., p.z / 9.)) + 0.1 * seam);
            color = mix(in.paint.rgb * (0.85 + 0.3 * puff(p / 14.)), vec3f(0.19, 0.085, 0.04), rust * 0.55);
            rough = mix(0.46, 0.8, rust);
        }
        case 22: {
            // Doors that slide, with a stripe that warns.
            let leaf = fract(p.z / 6.2);
            let ribs = smoothstep(0.30, 0.42, abs(fract(p.y / 1.9) - 0.5));
            color = in.paint.rgb * vec3f(0.42, 0.47, 0.52) * (0.8 + 0.2 * ribs) * (0.25 + 0.75 * smoothstep(0.0, 0.02, min(leaf, 1. - leaf)));
            color = mix(color, mix(vec3f(0.03), vec3f(0.55, 0.38, 0.03), step(0.5, fract((p.z + p.y) / 1.6))), step(p.y, 1.1) * 0.8);
            rough = 0.5;
            let high = smoothstep(0.06, 0.03, abs(p.y / in.stretch.y - 0.70)) * step(0.2, fract(p.z / 3.1));
            color = mix(color, vec3f(0.05, 0.06, 0.07), high);
            glow = vec3f(1.5, 0.95, 0.45) * high * s.sunlight.w * 0.7;
        }
        // Wind turbine satin fiberglass / painted steel & pilot suit.
        case 14: { color = in.paint.rgb; rough = 0.36; metal = 0.08; glow = in.paint.rgb * in.state.x; }
        // Beak and dark feathers.
        case 15: { color = vec3f(1., 0.39, 0.035); rough = 0.32; glow = color * 0.16; }
        case 16: { color = vec3f(0.018, 0.012, 0.04); rough = 0.38; }
        case 17, 18, 19, 20: {
            color = textureSampleGrad(miku, tiles, in.uv, in.material - 17, uv_x, uv_y).rgb * 0.62;
            rough = 0.7;
            // The light is painted on already. Some of it stays in the shade and at night.
            glow = color * 0.2;
        }
        case 23: {
            // Cockpit MFDs, Up-Front Controller, HUD optics lens and master caution annunciators.
            color = vec3f(0.008, 0.014, 0.012);
            rough = 0.08;
            if p.y > -0.40 {
                // Recessed HUD projector optics lens glow.
                let lens_r = length((p.xz - vec2f(0., -1.42)) * vec2f(12., 10.));
                glow = vec3f(0.10, 0.92, 0.54) * exp(-lens_r * lens_r * 1.6) * 0.72;
            } else if p.y > -0.44 && abs(p.x) > 0.095 {
                // Master caution strip: pulses amber/red under missile/RWR/ground threat or heavy damage.
                let alert = max(in.state.x, smoothstep(0.45, 0.75, in.state.y));
                let blink = 0.40 + 0.60 * step(0.5, fract(s.eye.w * 4.2));
                glow = mix(vec3f(0.04, 0.24, 0.14), vec3f(2.6, 0.42, 0.05) * blink, alert);
            } else if abs(p.x) < 0.095 {
                // Center Up-Front Controller (UFC) keypad & frequency readout.
                let u = (p.x + 0.085) / 0.17;
                let v = (p.y + 0.60) / 0.165;
                let key = step(0.25, fract(u * 4.)) * step(0.25, fract(v * 4.)) * step(v, 0.72);
                let readout = step(0.78, v) * step(0.10, u) * step(u, 0.90);
                glow = vec3f(0.08, 0.55, 0.34) * (key * 0.18 + readout * 0.55);
            } else {
                // Crisp dark-glass fighter MFDs: left = tactical radar sweep, right = attitude/stores.
                let cell = vec2f((abs(p.x) - 0.15) / 0.27, (p.y + 0.645) / 0.17);
                let d_mid = cell - 0.5;
                let r = length(d_mid);
                let px_w = max(length(fwidth(cell)), 0.008);
                let border = smoothstep(0.46, 0.495, max(abs(d_mid.x), abs(d_mid.y)));
                var line = border * 0.45;
                if p.x < 0. {
                    // Left MFD: crisp radar scope rings + rotating sweep beam.
                    line += smoothstep(px_w * 1.4, 0., abs(r - 0.34)) * 0.85;
                    line += smoothstep(px_w * 1.2, 0., abs(r - 0.17)) * 0.45;
                    line += max(smoothstep(px_w, 0., abs(d_mid.x)), smoothstep(px_w, 0., abs(d_mid.y))) * step(r, 0.36) * 0.32;
                    let ang = fract((atan2(d_mid.y, d_mid.x) / (2. * PI) - s.eye.w * 0.45));
                    line += exp(-ang * 9.) * step(r, 0.34) * 0.42;
                } else {
                    // Right MFD: artificial horizon & engine/systems bars.
                    let horiz = smoothstep(px_w * 1.4, 0., abs(d_mid.y)) * step(abs(d_mid.x), 0.36);
                    let pitch = smoothstep(px_w * 1.2, 0., abs(abs(d_mid.y) - 0.18)) * step(abs(d_mid.x), 0.16);
                    let bar = step(0.12, cell.y) * step(cell.y, 0.22) * step(0.12, cell.x) * step(cell.x, 0.88 - in.state.y * 0.65);
                    line += horiz * 0.85 + pitch * 0.5 + bar * 0.55;
                }
                glow = vec3f(0.06, 0.72, 0.44) * (0.04 + line);
            }
        }
        case 24: {
            // Matte anti-glare dark carbon cockpit interior, canopy bow & HUD housing.
            let grain = puff(p * 14.);
            color = vec3f(0.022, 0.025, 0.028) * (0.85 + 0.30 * grain);
            rough = 0.72 + 0.12 * grain;
            metal = 0.15;
            open = 0.65;
        }
        default: { color = in.paint.rgb; rough = 0.9; glow = in.paint.rgb * in.state.x; }
    }
    // Snow settles on the upper faces of houses, hangars and wind turbines.
    if winter() && (in.material == 11 || in.material == 13 || in.material == 14 || in.material == 21) {
        color = mix(color, vec3f(0.74, 0.80, 0.86), smoothstep(0.35, 0.85, in.normal.y));
    }
    // Wet rain-film clearcoat on aircraft skin during storms.
    if s.rim.w > 0.05 && (in.material == 0 || in.material == 4) {
        coat = max(coat, s.rim.w * 0.85);
        coat_rough = mix(coat_rough, 0.08, s.rim.w * 0.75);
        rough = mix(rough, 0.22, s.rim.w * 0.40);
    }
    // Soot and bare metal where aircraft OR map buildings/hangars/radar were struck, with glowing embers on heavy damage.
    if in.state.y > 0.01 && in.material != 23 && in.material != 24 {
        let deep = puff(p / 6.3 + in.state.w) * 0.8 + puff(p / 1.7) * 0.28 + 0.14 + in.state.y * 0.42;
        let bare = smoothstep(1.00, 1.05, deep) * smoothstep(1.16, 1.08, deep);
        color = mix(color, vec3f(0.42, 0.41, 0.40), bare * 0.72);
        metal = max(metal, bare * select(0.8, 0.25, in.material == 11 || in.material == 13));
        let wound = smoothstep(1.05, 1.24, deep) * 0.88;
        color = mix(color, vec3f(0.015), wound);
        glow *= 1. - wound * 0.9;
        metal *= 1. - wound;
        coat *= 1. - wound;
        rough = mix(rough, 0.95, wound);
        tilt += vec3f(puff(p / 0.9) - 0.5, puff(p.zxy / 0.9) - 0.5, 0.) * wound * 1.4;
        if in.state.y > 0.50 {
            let hot_rim = smoothstep(1.03, 1.11, deep) * smoothstep(1.24, 1.13, deep);
            let pulse = 0.75 + 0.25 * sin(s.eye.w * 7. + p.z * 3.);
            glow += vec3f(4.8, 1.05, 0.12) * hot_rim * smoothstep(0.50, 0.90, in.state.y) * pulse;
        }
    }

    // Details further away than a pixel can show only make it rougher.
    let fades = smoothstep(420., 60., far);
    let bumpy = normalize(own_n + tilt * fades);
    let flipped = select(1., -1., dot(normalize(in.normal), d) > 0.15);
    n = normalize(turned(in.turn, bumpy / in.stretch)) * flipped;
    let curved = min((dot(bend_x, bend_x) + dot(bend_y, bend_y)) * 0.5, 0.16);
    rough = clamp(sqrt(clamp(rough, 0.045, 1.) * clamp(rough, 0.045, 1.) + curved), 0.045, 1.);

    // The bows of the canopy are painted.
    let glass = in.material == 3 && metal < 0.5;
    if in.material == 3 && !glass { color = vec3f(0.075, 0.08, 0.085); rough = 0.45; metal = 0.; }
    let world = in.near + s.eye.xyz;
    var sun = shadow(in.near, n) * cloud_shadow(world);
    // Ships and houses stand in each other's shadow, and in their own.
    if (in.material >= 5 && in.material <= 11 && in.material != 7) || in.material == 13 || in.material > 20 { sun *= wide_shadow(in.near, n); }
    if world.y < 1200. && max(abs(world.x), abs(world.z)) < s.field.w * 0.49 {
        let lit = textureSampleLevel(daylight, once, on_land(world.xz), 0.).r;
        sun *= mix(1., lit, smoothstep(320., 60., world.y - land_height(world.xz)));
    }
    let v = -d;
    let nv = max(dot(n, v), 0.02);
    let nl = max(dot(n, s.sun.xyz), 0.);
    let h_sun = normalize(v + s.sun.xyz);
    let lh = max(dot(s.sun.xyz, h_sun), 0.);
    let grazing = pow(1. - nv, 2.2);

    // Physically based F0 reflectance: dielectric (0.04) -> conductor (albedo) + grazing RAM iridescence.
    var mirrors = mix(vec3f(0.04), color, metal);
    mirrors = mix(mirrors, max(mirrors, iridescence), grazing * 0.75 * step(0.001, dot(iridescence, iridescence)));
    // Per-aircraft authentic canopy glass coating:
    // Gold/amber Indium Tin Oxide (ITO) stealth radar-reflective canopies on F-16C, F-35A, J-20, F-22;
    // crystal-clear polycarbonate on F-14, Typhoon, Rafale, MiG-29, Gripen, MiG-31, Su-35S, Su-57.
    if glass {
        let camo_glass = i32(in.state.z) % 16;
        if camo_glass == 8 || camo_glass == 4 {
            // Deep gold-amber ITO metallic stealth canopy (F-22 Raptor, F-35A Lightning II).
            mirrors = vec3f(0.24, 0.175, 0.058);
        } else if camo_glass == 0 || camo_glass == 7 {
            // Warm Have Glass gold-tinted canopy (F-16C Viper, J-20 Mighty Dragon).
            mirrors = vec3f(0.16, 0.125, 0.052);
        } else {
            // Crystal-clear polycarbonate fighter canopy.
            mirrors = vec3f(0.052, 0.058, 0.064);
        }
    }

    // Split-sum IBL Fresnel + Fdez-Aguera multi-scattering energy compensation for realistic metals.
    let dfg = env_dfg(rough, nv);
    let mirrors_all = mirrors * dfg.x + dfg.y;
    let ess = max(dfg.x + dfg.y, 0.05);
    let multi_comp = 1. + mirrors * (1. / ess - 1.);

    // Dual-lobe dielectric clearcoat (satin enamels, radomes, wet storm film).
    let f_coat = coat * (0.04 + 0.96 * pow(1. - nv, 5.));
    let base_att = 1. - f_coat;

    // Energy-conserving diffuse base with Burley roughness retro-reflection for matte tactical paints.
    let matte = color * (1. - metal) * (1. - mirrors_all) * base_att;
    // Planes that are not too far away see what is below them.
    let close = (in.material <= 4 || in.material == 7 || in.material == 8 || in.material == 12) && far < 260.;
    var around = sky_ambient(n);
    if close && n.y < 0.35 {
        let under = below(world, normalize(vec3f(n.x * 0.6, -1., n.z * 0.6)));
        around = mix(around, under, (0.5 - 0.5 * n.y) * 0.85);
    }
    let burley = burley_diffuse(nl, nv, lh, rough);
    var c = matte * (s.sunlight.rgb * sun * nl * burley + around * open * 0.95 + lamplight(in.near, n));
    // Grooves, seams and rivets occlude ambient specular environment light.
    let sees = open * clamp(1. + plate.tone * 1.6, 0.25, 1.);
    let refl = reflect(d, n);
    c += mirrors_all * multi_comp * base_att * surroundings(refl, rough, world, close) * sees;
    c += s.sunlight.rgb * sun * facets(n, v, s.sun.xyz, max(rough, 0.09), mirrors) * multi_comp * base_att;
    if coat > 0.01 {
        c += f_coat * surroundings(refl, coat_rough, world, close) * sees;
        c += s.sunlight.rgb * sun * facets(n, v, s.sun.xyz, max(coat_rough, 0.06), vec3f(0.04)) * coat;
    }
    for (var i = 0; i < i32(s.extra.y); i++) {
        let to = s.lamps[i * 2].xyz - in.near;
        let part = dot(to, to) / (s.lamps[i * 2].w * s.lamps[i * 2].w);
        if part >= 1. { continue; }
        let att = (1. - part) * (1. - part) / (1. + 60. * part);
        let l_dir = normalize(to);
        c += s.lamps[i * 2 + 1].rgb * att * facets(n, v, l_dir, max(rough, 0.2), mirrors) * multi_comp * base_att;
    }
    if glass {
        if far < 140. && in.mark.w > in.mark.z {
            let back = vec4f(-in.turn.xyz, in.turn.w);
            let camo_glass = i32(in.state.z) % 16;
            let tint = select(vec3f(0.86, 0.88, 0.90), vec3f(0.88, 0.78, 0.56), camo_glass == 0 || camo_glass == 4 || camo_glass == 7 || camo_glass == 8);
            c += cabin(p, turned(back, d), turned(back, s.sun.xyz), sun, in.mark, in.mark.x > 0.15 * in.stretch.x) * tint * (1. - mirrors_all);
        } else {
            c += vec3f(0.02, 0.026, 0.03) * s.dim.rgb;
        }
    }
    return vec4f(haze(c + glow, d, far), 1.);
}
