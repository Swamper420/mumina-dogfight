@group(1) @binding(0) var env_map: texture_cube<f32>;
@group(1) @binding(1) var portal_tex: texture_2d<f32>;
@group(1) @binding(2) var<storage, read> decals: array<Decal>;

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
    @location(12) @interpolate(flat) controls: vec4f,
}

fn turned(q: vec4f, v: vec3f) -> vec3f {
    return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

// One turn after another.
fn turns(a: vec4f, b: vec4f) -> vec4f {
    return vec4f(a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz), a.w * b.w - dot(a.xyz, b.xyz));
}

// How rudders, flaps, airbrakes, swing-wings and variable-area engine nozzles turn around their hinges.
fn swing(corner: Corner, controls: vec4f, heat: f32) -> vec4f {
    let has_axis = dot(corner.axis.xyz, corner.axis.xyz) > 0.25;
    let ctrl_deg = dot(corner.moves * 127., controls);
    // Prevent combined pitch+roll or yaw+airbrake inputs from over-rotating into the airframe,
    // while keeping single-axis mechanisms (F-14 swing wings, dorsal airbrakes) at full travel.
    let multi = step(0.001, abs(corner.moves.x)) + step(0.001, abs(corner.moves.y))
              + step(0.001, abs(corner.moves.z)) + step(0.001, abs(corner.moves.w));
    let safe_ctrl = select(ctrl_deg, clamp(ctrl_deg, -24., 24.), multi > 1.5);
    // Variable-area nozzle petals: corner.hinge.w encodes max dilation degrees (scaled by 127),
    // driven by throttle/afterburner heat (thing.state.x).
    let nozzle_open = clamp((heat - 0.12) / 0.88, 0., 1.) * 2. - 1.;
    let nozzle_deg = select(0., corner.hinge.w * 127. * nozzle_open, has_axis && abs(corner.hinge.w) > 0.0001);
    let angle = select(0., safe_ctrl + nozzle_deg, has_axis) * PI / 360.;
    return vec4f(normalize(corner.axis.xyz + vec3f(0., 1e-9, 0.)) * sin(angle), cos(angle));
}

@vertex fn place(corner: Corner, thing: Thing) -> Skin {
    var out: Skin;
    let swung = swing(corner, thing.controls, thing.state.x);
    let hinge = corner.hinge.xyz * thing.stretch;
    out.material = i32(round(corner.at.w * 32767.));
    // Paint stays where it is on the part.
    out.own = corner.at.xyz * thing.stretch;
    var local = out.own;
    if out.material == 49 {
        let dist = clamp(local.z, 0., 6.);
        let wave_a = sin(s.eye.w * 7.5 + local.z * 3.5);
        let wave_b = sin(s.eye.w * 11.2 + local.z * 5.7 + 1.4);
        local.y += (wave_a * 0.060 + wave_b * 0.018) * dist;
        local.x += (sin(s.eye.w * 6.3 + local.z * 3.1 + 2.1) * 0.042 + wave_b * 0.012) * dist;
    }
    out.near = turned(thing.turn, turned(swung, local - hinge) + hinge) + thing.near;
    out.own_normal = corner.normal.xyz;
    out.turn = turns(thing.turn, swung);
    out.stretch = thing.stretch;
    out.normal = turned(out.turn, corner.normal.xyz / thing.stretch);
    out.paint = thing.paint;
    out.state = thing.state;
    out.controls = thing.controls;
    out.uv = corner.hinge.xy * 4.;
    out.mark = corner.hinge * thing.stretch.x;
    // Hinges and moving nozzle petals don't carry static mark metadata.
    if dot(corner.axis.xyz, corner.axis.xyz) > 0.25 { out.mark = vec4f(0.); }
    out.badge = vec2f(corner.normal.w, corner.axis.w) * thing.stretch.x;
    out.at = s.view * vec4f(out.near, 1.);
    return out;
}

@vertex fn shade(corner: Corner, thing: Thing) -> @builtin(position) vec4f {
    let hinge = corner.hinge.xyz * thing.stretch;
    let own = turned(swing(corner, thing.controls, thing.state.x), corner.at.xyz * thing.stretch - hinge) + hinge;
    return s.shade * vec4f(turned(thing.turn, own) + thing.near, 1.);
}

@vertex fn shade_wide(corner: Corner, thing: Thing) -> @builtin(position) vec4f {
    let hinge = corner.hinge.xyz * thing.stretch;
    let own = turned(swing(corner, thing.controls, thing.state.x), corner.at.xyz * thing.stretch - hinge) + hinge;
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

struct RoomView {
    color: vec3f,
    lit: f32,
    fx: vec3f,
}

// Single-pass ray-box 3D interior parallax mapping behind close-up architectural windows.
fn window_room(uv: vec2f, rd_in: vec3f, room: vec2f, broken: f32) -> RoomView {
    let depth = mix(0.75, 1.25, room.x);
    let wall_h = hash2(room * 13.7 + vec2f(1.9, 5.3));
    let rd = vec3f(rd_in.x, rd_in.y, max(rd_in.z, 0.06));
    let inv_x = 1. / select(min(rd.x, -1e-4), max(rd.x, 1e-4), rd.x >= 0.);
    let inv_y = 1. / select(min(rd.y, -1e-4), max(rd.y, 1e-4), rd.y >= 0.);
    let tx = select(-uv.x, 1. - uv.x, rd.x > 0.) * inv_x;
    let ty = select(-uv.y, 1. - uv.y, rd.y > 0.) * inv_y;
    let tz = depth / rd.z;
    let t_hit = min(min(tx, ty), tz);
    let hit = vec3f(uv, 0.) + rd * t_hit;
    let z_norm = clamp(hit.z / depth, 0., 1.);

    // Varied Nordic wallpaper and painted plaster tones per room.
    var wall_col = mix(vec3f(0.56, 0.52, 0.45), vec3f(0.42, 0.47, 0.44), smoothstep(0.20, 0.55, wall_h.x));
    wall_col = mix(wall_col, vec3f(0.36, 0.40, 0.46), smoothstep(0.55, 0.85, wall_h.x));
    wall_col = mix(wall_col, vec3f(0.58, 0.46, 0.34), smoothstep(0.85, 1.0, wall_h.x));
    let plaster = 0.92 + 0.14 * puff(hit * 4.2 + room.x * 7.);

    let on_back = tz <= min(tx, ty);
    let on_side = !on_back && tx < ty;
    let on_floor = !on_back && !on_side && rd.y < 0.;
    let on_ceil = !on_back && !on_side && !on_floor;

    var surf = wall_col * plaster;
    var lamp_emit = vec3f(0.);
    let trim_col = vec3f(0.72, 0.70, 0.65);

    if on_back {
        let stripe = 0.94 + 0.08 * sin(hit.x * 48.);
        surf *= select(1., stripe, wall_h.x > 0.46);
        surf = mix(surf, trim_col, max(step(hit.y, 0.08), step(0.92, hit.y)));
        if wall_h.y > 0.42 {
            // Subtle framed picture on the back wall.
            let pic_c = vec2f(0.48 + (room.x - 0.5) * 0.24, 0.56 + (room.y - 0.5) * 0.10);
            let p_rel = abs(hit.xy - pic_c);
            let outer = step(p_rel.x, 0.16) * step(p_rel.y, 0.19);
            let inner = step(p_rel.x, 0.125) * step(p_rel.y, 0.155);
            let art = mix(vec3f(0.14, 0.20, 0.26), vec3f(0.56, 0.44, 0.30), smoothstep(-0.1, 0.12, hit.y - pic_c.y));
            surf = mix(surf, vec3f(0.16, 0.12, 0.08), outer);
            surf = mix(surf, art, inner);
        } else {
            // Bookshelf silhouette with horizontal shelves and varied muted book spines.
            let bx = select(0.18, 0.82, room.x > 0.5);
            let in_shelf = step(abs(hit.x - bx), 0.16) * step(0.08, hit.y) * step(hit.y, 0.74);
            let shelf_bar = step(0.84, fract(hit.y * 6.5));
            let book_id = hash2(vec2f(floor(hit.x * 34.), floor(hit.y * 6.5) + room.x * 9.));
            let book_col = mix(vec3f(0.28, 0.14, 0.11), vec3f(0.16, 0.22, 0.26), book_id.x)
                         * (0.65 + 0.55 * book_id.y);
            let is_book = step(0.18, book_id.y) * step(fract(hit.y * 6.5), 0.74 + 0.10 * book_id.x);
            let shelf_col = mix(vec3f(0.10, 0.08, 0.06), book_col, is_book);
            surf = mix(surf, mix(shelf_col, vec3f(0.22, 0.16, 0.10), shelf_bar), in_shelf * 0.92);
        }
    } else if on_side {
        surf *= 0.86;
        let wainscot = step(hit.y, 0.27);
        surf = mix(surf, surf * 0.88, wainscot);
        surf = mix(surf, trim_col * 0.9, max(step(hit.y, 0.08), max(step(0.92, hit.y), step(abs(hit.y - 0.27), 0.015))));
    } else if on_floor {
        // Warm Nordic oak/pine floorboards running into the room.
        let plank_u = hit.x * 9.5;
        let seam = smoothstep(0.06, 0.0, min(fract(plank_u), 1. - fract(plank_u)));
        let p_tone = hash2(vec2f(floor(plank_u), floor(hit.z * 2.5 + room.x * 5.))).x;
        let oak = mix(vec3f(0.26, 0.17, 0.10), vec3f(0.39, 0.26, 0.15), p_tone);
        surf = oak * (0.90 + 0.14 * puff(hit * 8.)) * (1. - seam * 0.45);
    } else if on_ceil {
        // Ceiling with recessed warm lamp fixture.
        surf = vec3f(0.68, 0.66, 0.62) * (0.94 + 0.08 * plaster);
        let ld = length((hit.xz - vec2f(0.5, depth * 0.48)) * vec2f(1., 1. / max(depth, 0.5)));
        let trim_ring = smoothstep(0.16, 0.13, ld) * step(0.105, ld);
        let disc = smoothstep(0.115, 0.08, ld);
        surf = mix(surf, vec3f(0.24, 0.22, 0.20), trim_ring);
        surf = mix(surf, vec3f(0.92, 0.88, 0.78), disc);
        lamp_emit = vec3f(2.6, 1.55, 0.72) * disc;
    }

    // Corner AO inside the virtual room box.
    let ao_x = smoothstep(0., 0.12, min(hit.x, 1. - hit.x));
    let ao_y = smoothstep(0., 0.12, min(hit.y, 1. - hit.y));
    let ao_z = 1. - 0.32 * smoothstep(0.68, 1.0, z_norm);
    let corner_ao = (0.58 + 0.42 * ao_x * ao_y) * ao_z;

    // Warm tungsten/LED lamp at dusk/night, subtle daylight bounce by day.
    let lamp_on = step(0.48, room.x) * (1. - broken);
    let lamp_strength = lamp_on * (0.14 + 1.05 * s.sunlight.w);
    let lamp_col = mix(vec3f(1.90, 1.02, 0.42), vec3f(1.25, 1.12, 0.84), room.y);
    let lamp_d = length((hit - vec3f(0.5, 0.96, depth * 0.48)) * vec3f(1., 1.15, 0.85));
    let att = 1. / (1. + lamp_d * lamp_d * 2.6);
    let day_bounce = (1. - s.sunlight.w * 0.78) * (0.045 + 0.075 * clamp(s.dim.g, 0., 1.5)) * (1. - 0.58 * z_norm);
    let night_dim = 0.014 * (1. - lamp_on);

    // Animated warm fireplace / cool TV screen flicker in ~15% of lit evening/night rooms.
    let fx_h = hash2(room * 41.7 + vec2f(9.2, 2.7));
    let has_fx = step(0.85, fx_h.x) * lamp_on * smoothstep(0.05, 0.35, s.sunlight.w);
    let is_tv = fx_h.y > 0.45;
    let f_t = s.eye.w * 6.5 + room.x * 19.3;
    let fire_wave = 0.65 + 0.22 * sin(f_t) + 0.16 * sin(f_t * 2.37 + 1.1) + 0.10 * cos(f_t * 4.13);
    let fire_col = vec3f(2.15, 0.72, 0.16) * clamp(fire_wave, 0.35, 1.25);
    let tv_t = s.eye.w * 1.8 + room.y * 23.7;
    let tv_cut = 0.55 + 0.28 * sin(tv_t * 3.1) * cos(tv_t * 1.7 + 0.8) + 0.22 * sin(tv_t * 7.3);
    let tv_col = mix(vec3f(0.28, 0.58, 1.35), vec3f(0.55, 0.82, 1.18), 0.5 + 0.5 * sin(tv_t * 0.9)) * clamp(tv_cut, 0.25, 1.15);
    let fx_col = select(fire_col, tv_col, is_tv) * has_fx;
    let fx_falloff = select(smoothstep(0.75, 0.02, hit.y), smoothstep(0.95, 0.25, length(hit.xy - vec2f(0.5, 0.42))), is_tv);
    let fx_light = fx_col * (0.28 + 0.72 * fx_falloff) * (0.55 + 0.45 * (1. - z_norm));

    let shaded = surf * corner_ao * (lamp_col * lamp_strength * att * 0.72 + fx_light * 0.70 + vec3f(0.76, 0.84, 0.96) * day_bounce + vec3f(night_dim))
               + lamp_emit * lamp_strength * 1.35;
    return RoomView(shaded * (1. - broken * 0.92), lamp_on * s.sunlight.w, fx_col * (1. - broken));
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
            if in.mark.w > 0. && last < 1.05 && i32(in.state.z) % 16 != 8 {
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
            // The Raptor's rectangular exhaust opens onto a round hot section.
            let aspect = select(1., 1.86, i32(in.state.z) % 16 == 8);
            let section = vec3f(aspect, 1., 1.);
            let offset = (p - in.mark.xyz) / section;
            if in.mark.w > 0. && in.own_normal.z > 0.35 && length(offset.xy) < in.mark.w * 1.35 {
                let into = turned(vec4f(-in.turn.xyz, in.turn.w), d);
                if into.z < -0.05 {
                    let deep = nozzle(in.mark.xyz + offset, normalize(into / section), in.mark, in.state.x);
                    color = deep.color;
                    glow = deep.glow;
                    open = 0.5;
                }
            }
        }
        case 3: {
            color = vec3f(0.012, 0.014, 0.016);
            rough = 0.05;
        }
        // Physical canopy seals, slat recesses and the inside of intake lips.
        case 25: {
            color = vec3f(0.019, 0.024, 0.030);
            open = 0.48;
            rough = 0.61;
        }
        case 26: {
            color = vec3f(0.115, 0.135, 0.155);
            rough = 0.39;
            metal = 0.32;
        }
        case 27: {
            color = select(vec3f(0.76, 0.018, 0.006), vec3f(0.012, 0.62, 0.23), p.x > 0.);
            glow = color * (1.2 + 2.8 * s.sunlight.w);
            rough = 0.13;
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
        case 11, 28, 29, 40, 41: {
            let end = side.x > side.z;
            var wall = select(p.xy, p.zy, end);
            let width = select(in.stretch.x, in.stretch.z, end);
            let back_q = vec4f(-in.turn.xyz, in.turn.w);
            let v_loc = turned(back_q, -d);
            let vt = select(v_loc.xy / max(abs(v_loc.z), 0.3), v_loc.zy / max(abs(v_loc.x), 0.3), end);
            // Parallax Occlusion Mapping (POM) on close brick & siding walls for real 3D mortar/plank depth.
            if far < 90. && s.quality.y > 0.6 {
                let relief = puff(vec3f(wall * 1.4, in.state.w)) - 0.5;
                wall += vt * relief * 0.055 * smoothstep(90., 18., far);
            }
            let fw = max(length(fwidth(wall)) * .45, .004);
            let fine = 1. - smoothstep(.05, .16, fw);
            let seed = in.state.w;
            let height = p.y / max(in.stretch.y, 0.001);
            let upright = step(side.y, .5);
            let flats = in.state.z == 5.;
            let hall = in.material == 28;
            let brick = in.material == 29 || in.material == 41;
            let flat_pick = hash2(vec2f(seed, 7.13)).x;
            let precast = brick && flats && flat_pick < 0.55;
            // Authentic Finnish vertical board-and-batten siding (pystyrimavuoraus).
            let plank = wall.x * select(6.4, 3.3, hall);
            let fp = fract(plank) - .5;
            let gap = abs(fp);
            let batten = 1. - smoothstep(.11, .16, gap);
            let batten_shadow = (1. - smoothstep(.012, .055, abs(gap - .165))) * select(1., 0., hall);
            let board_seam = 1. - smoothstep(.0, .055, gap);
            let groove_ao = max(batten_shadow * 0.85, board_seam * select(0.35, 0.90, hall));
            let lumber = hash2(vec2f(floor(plank + .5), seed)).x;
            // Fine vertical wood-grain fibers along planks & subtle horizontal nail-row hints.
            let grain = puff(vec3f(wall.x * 28., wall.y * 1.8, seed * 3.1));
            let fiber = (grain - 0.5) * 0.14 * fine;
            let stud_row = abs(fract(wall.y * 0.85) - 0.5);
            let nail_hint = (1. - smoothstep(0.015, 0.045, stud_row)) * (1. - smoothstep(0.04, 0.09, abs(fract(plank + 0.5) - 0.5))) * 0.16 * fine;
            color = team * (1. + (.14 * lumber - .07 + fiber + batten * select(0.06, 0.0, hall) - groove_ao * .28 - nail_hint) * fine);
            var ridge = (sin(plank * 2. * PI) * .11 + batten_shadow * 0.34 * sign(fp) * select(1., 0., hall) + (grain - 0.5) * 0.045) * fine;
            var brick_rough = 0.80;
            if precast {
                // 1970s Finnish precast concrete panel facade (elementtikerrostalo).
                let p_var = hash2(vec2f(seed, 19.7)).x;
                var panel_base = mix(vec3f(0.62, 0.61, 0.57), vec3f(0.55, 0.53, 0.49), smoothstep(0.0, 0.38, p_var));
                panel_base = mix(panel_base, vec3f(0.54, 0.49, 0.41), smoothstep(0.38, 0.72, p_var));
                panel_base = mix(panel_base, vec3f(0.50, 0.51, 0.50), smoothstep(0.72, 1.0, p_var));
                let panel_uv = vec2f(wall.x / 3.0, wall.y / 2.85);
                let p_id = hash2(floor(panel_uv) + seed * 1.7);
                let p_joint = abs(fract(panel_uv) - 0.5);
                let seam_aa = clamp(fw * 0.16, 0.004, 0.025);
                let v_seam = smoothstep(0.490 - seam_aa, 0.498, p_joint.x);
                let h_seam = smoothstep(0.490 - seam_aa, 0.498, p_joint.y);
                let seam = max(v_seam, h_seam) * fine;
                let agg = puff(vec3f(wall * 7.5, seed + 1.3));
                let macro_w = puff(vec3f(wall * 0.65, seed + 3.9));
                // Subtle rain-drip weathering below horizontal expansion joints.
                let drip_n = puff(vec3f(wall.x * 3.8, wall.y * 0.35, seed + 4.3));
                let joint_drip = (1. - smoothstep(0.0, 0.34, 1. - fract(panel_uv.y))) * smoothstep(0.42, 0.85, drip_n) * fine;
                let panel_col = panel_base * (0.93 + 0.11 * p_id.x) * (0.92 + 0.10 * agg + 0.06 * macro_w) * (1. - joint_drip * 0.15);
                color = mix(panel_col, vec3f(0.15, 0.15, 0.145), seam * 0.82);
                color = mix(panel_base, color, fine);
                let bevel_x = -sign(fract(panel_uv.x) - 0.5) * smoothstep(0.478, 0.494, p_joint.x) * (1. - smoothstep(0.494, 0.500, p_joint.x));
                let bevel_y = -sign(fract(panel_uv.y) - 0.5) * smoothstep(0.478, 0.494, p_joint.y) * (1. - smoothstep(0.494, 0.500, p_joint.y));
                ridge = (bevel_x * 0.34 + (agg - 0.5) * 0.06) * fine;
                tilt.y += bevel_y * 0.34 * fine;
                brick_rough = mix(0.84, 0.94, seam);
            } else if brick {
                let row = wall.y * 11.;
                let bond = vec2f(wall.x * 3.65 + floor(row) * .5, row);
                let b_id = hash2(floor(bond) + seed);
                let b_id2 = hash2(floor(bond) * 1.7 + seed + 4.2);
                let joint = abs(fract(bond) - .5);
                let mortar = smoothstep(.395, .485, max(joint.x, joint.y));
                // Muted Nordic kiln brick: tone down orange saturation toward sand-lime / red-brown / warm buff.
                let luma_t = dot(team, vec3f(0.299, 0.587, 0.114));
                let muted_team = select(
                    mix(team, vec3f(luma_t), 0.22),
                    mix(team, vec3f(luma_t), 0.34) * mix(vec3f(0.94, 0.86, 0.80), vec3f(1.06, 0.99, 0.88), step(0.80, flat_pick)),
                    flats,
                );
                let kiln_shift = mix(vec3f(0.85, 0.80, 0.75), vec3f(1.13, 1.04, 0.96), b_id.x);
                let soot_b = 1. - 0.20 * smoothstep(0.74, 1.0, b_id2.x);
                let brick_col = muted_team * kiln_shift * soot_b * (0.90 + 0.16 * b_id2.y);
                let mortar_base = select(vec3f(.44, .40, .35), vec3f(.46, .44, .40), flats);
                let mortar_col = mortar_base * (0.88 + 0.22 * puff(vec3f(wall * 8., seed)));
                color = mix(brick_col, mortar_col, mortar * .76);
                // Subtle efflorescence & damp weathering near ground & parapet.
                let efflor = smoothstep(0.58, 0.86, puff(vec3f(wall * vec2f(0.8, 0.35), seed + 2.1)))
                           * max(1. - smoothstep(0.0, 0.20, height), smoothstep(0.84, 1.0, height));
                color = mix(color, vec3f(0.62, 0.60, 0.55), efflor * 0.24 * (1. - mortar * 0.4));
                color = mix(muted_team, color, fine);
                // Recessed mortar normal bevel.
                let along_x = -sign(fract(bond.x) - 0.5) * smoothstep(0.37, 0.47, joint.x) * (1. - smoothstep(0.47, 0.50, joint.x)) * step(joint.y, joint.x);
                let along_y = -sign(fract(bond.y) - 0.5) * smoothstep(0.37, 0.47, joint.y) * (1. - smoothstep(0.47, 0.50, joint.y)) * step(joint.x, joint.y);
                ridge = along_x * 0.38 * fine;
                tilt.y += along_y * 0.38 * fine;
                brick_rough = mix(mix(0.74, 0.88, b_id2.y), 0.94, mortar);
            }
            // Fit complete bays to each facade. Keep the gables and chimneys solid.
            let storeys = select(max(round(in.stretch.y / 3.45), 1.), 3., flats);
            let floor_h = select(min(3.64, in.stretch.y * .57), in.stretch.y * .259, flats);
            let row_h = select(floor_h, in.stretch.y / storeys, !brick && in.stretch.y > 9.);
            let design = hash2(vec2f(seed, 3.14));
            let count = max(1., round(width / mix(3.15, 4.65, design.x)));
            let bay = vec2f((wall.x / width + .5) * count, (wall.y - select(.18, in.stretch.y*.091, flats)) / row_h);
            let room = hash2(floor(bay) + vec2f(seed, select(0., 17., end)));
            let pane = (fract(bay) - vec2f(.5, .52)) * vec2f(width/count, row_h);
            let win_half = vec2f(min(width/count*(.205+.133*design.y), 1.2), min(row_h*(.187+.083*design.x), .91));
            let frame = abs(pane) - win_half;
            let edge = max(frame.x, frame.y);
            let limit = select(select(1., storeys, in.stretch.y > 9. && !brick), 3., flats);
            let windows = upright * step(0., seed) * step(0., bay.y) * (1.-step(limit,bay.y)) * select(1.,0.,hall || in.material >= 40);
            // Authentic Finnish ikkunanpielet (wider header/sill casing).
            let trim_edge = max(frame.x - 0.105, frame.y - 0.132);
            let casing = windows * (1. - smoothstep(-fw, fw, trim_edge));
            let casing_shadow = windows * smoothstep(-fw, fw, trim_edge) * (1. - smoothstep(0.0, 0.085, trim_edge)) * fine;
            let pane_mask = windows * (1. - smoothstep(-fw, fw, edge));
            // Classic Finnish T-bar & side-vent (tuuletusikkuna) mullion proportions.
            let vent_side = select(-1., 1., design.y > 0.5);
            let split_x = win_half.x * 0.34 * vent_side;
            let transom_y = win_half.y * 0.38;
            let is_tbar = design.x > 0.42;
            let v_mull = abs(pane.x - split_x);
            let h_mull = select(
                select(1., abs(pane.y - transom_y), (pane.x - split_x) * vent_side > 0.),
                abs(pane.y - transom_y),
                is_tbar,
            );
            let cross = min(
                select(v_mull, select(1., v_mull, pane.y < transom_y), is_tbar && design.y > 0.32),
                h_mull,
            );
            let bars = (1.-smoothstep(.032-fw,.032+fw,cross)) * (1.-smoothstep(.05,.20,fw));
            let glass_mask = pane_mask * (1.-bars);
            // Subtle interior depth parallax shift for distant procedural windows.
            let p_shift = clamp(vt * vec2f(0.16, 0.14), vec2f(-0.24), vec2f(0.24));
            let inner_uv = clamp(fract(bay) - p_shift, vec2f(0.02), vec2f(0.98));
            let blind = step(room.y*.95+.25, inner_uv.y);
            let room_depth_grad = 0.72 + 0.34 * smoothstep(0.2, 0.85, inner_uv.y);
            let back_frame = smoothstep(0.08, 0.24, min(min(inner_uv.x, 1. - inner_uv.x), min(inner_uv.y, 1. - inner_uv.y)));
            let pane_bevel = smoothstep(0., 0.16, -edge);
            let shattered = step(0.14, in.state.y) * step(room.x * 0.72 + 0.14, in.state.y);
            let base_glass = mix(vec3f(.022,.042,.064) * room_depth_grad * (0.65 + 0.35 * back_frame), vec3f(.13,.116,.088), blind*.68+room.x*.22);
            let tint = mix(base_glass * (0.62 + 0.38 * pane_bevel), vec3f(0.008, 0.007, 0.007), shattered);
            let win_trim_col = select(vec3f(.84, .83, .80), select(vec3f(.82, .81, .78), vec3f(.11, .12, .13), design.y > .78), flats || brick);
            color *= 1. - casing_shadow * 0.22;
            color = mix(color, win_trim_col, casing);
            color = mix(color, tint, glass_mask);
            // Subtle rain-streak runoff directly below procedural windowsills.
            let sill_run = windows * step(0.12, edge) * step(pane.y, 0.) * (1. - smoothstep(0., 0.35, -frame.x))
                         * (1. - smoothstep(0., 0.90, -pane.y - win_half.y));
            color *= 1. - sill_run * select(0.16, 0.22, precast) * (0.5 + 0.5 * puff(vec3f(wall.x * 6., wall.y * 0.6, seed)));
            // Smoke plumes streaking upward from shattered windows on damaged buildings.
            let streak_y = smoothstep(0.0, 0.45, fract(bay.y) - 0.55) * (1. - smoothstep(0.45, 0.95, fract(bay.y) - 0.55));
            let soot_plume = shattered * windows * (1. - smoothstep(0.15, 0.48, abs(fract(bay.x) - 0.5))) * streak_y;
            color = mix(color, vec3f(0.018, 0.016, 0.015), soot_plume * 0.65);
            // Stronger under-eave shadow darkening & weathered paint wear near foundation.
            let under_eave = smoothstep(.46, .72, height) * upright * select(1., 0., flats);
            let base_wear = (1. - smoothstep(0., .13, height)) * upright;
            let wear_patch = smoothstep(0.42, 0.72, puff(vec3f(wall * vec2f(2.2, 1.1), seed + 5.7)));
            color = mix(color, color * vec3f(0.76, 0.74, 0.70), base_wear * wear_patch * 0.35 * select(1., 0., brick));
            color *= (.72 + .28 * smoothstep(0., .11, height)) * (1. - .34 * under_eave);
            if valley() {
                let splash = 1. - smoothstep(.12, .72, wall.y + .26 * (lumber - .5));
                let rain = puff(vec3f(wall * vec2f(.36, .053), seed)) - .385;
                color *= (.82 + .46 * rain) * (1. - .33 * splash);
            }
            var hall_rust = 0.;
            if hall {
                // Subtle vertical rust-runoff streaks below roofline and horizontal fastener rows.
                let fast_u = floor(wall.x * 1.65 + 0.5);
                let fast_h = hash2(vec2f(fast_u, seed * 3.7 + 1.1));
                let streak_x = 1. - smoothstep(0.02, 0.095, abs(fract(wall.x * 1.65 + 0.5) - 0.5));
                let roof_drip = smoothstep(0.45 + fast_h.x * 0.35, 0.96, height) * smoothstep(0.32, 0.84, fast_h.y);
                let bolt_cell = wall.y * 0.38;
                let bolt_drip = smoothstep(0.42, 0.98, fract(bolt_cell)) * step(0.62, hash2(vec2f(fast_u, floor(bolt_cell) + seed)).x);
                hall_rust = upright * clamp(roof_drip * 0.9 + bolt_drip * 0.55, 0., 1.) * streak_x * fine;
                color = mix(color, vec3f(0.18, 0.075, 0.032), hall_rust * 0.58);
            }
            rough = mix(select(.76, brick_rough, brick), mix(.13, .94, shattered), glass_mask);
            rough = mix(rough, 0.48, casing * (1. - glass_mask));
            rough = mix(rough, 0.88, hall_rust * 0.5);
            let lean = ridge * (1.-casing) + (room.x-.5)*.043*glass_mask * (1. - shattered);
            tilt += select(vec3f(lean,0.,0.),vec3f(0.,0.,lean),end);
            let lamp = step(.58,room.x) * s.sunlight.w * (1.-blind*.72) * (1. - shattered) * (0.65 + 0.35 * back_frame);
            glow = mix(vec3f(1.78,.86,.29), vec3f(.98,.90,.71),room.y)*glass_mask*lamp;
        }
        case 42: {
            // Single-pass ray-box 3D interior parallax mapping for close-up building windows,
            // with clean fallback to dark tinted reflective automotive glass on slanted/car panes.
            let room = hash2(vec2f(in.mark.z, in.state.w));
            let broken = step(.14 + .72 * room.x, in.state.y);
            let n_obj = normalize(in.own_normal / max(in.stretch, vec3f(0.001)));
            let d_obj = turned(vec4f(-in.turn.xyz, in.turn.w), d);
            let up_ref = vec3f(0., 1., 0.);
            let raw_right = cross(up_ref, n_obj);
            let r_len = length(raw_right);
            let right = select(vec3f(1., 0., 0.), raw_right / max(r_len, 1e-4), r_len > 0.001);
            let up = normalize(cross(n_obj, right));
            let flat_pane = 1. - smoothstep(0.32, 0.50, abs(own_n.y));
            let uv_valid = step(-0.02, in.uv.x) * step(in.uv.x, 1.02) * step(-0.02, in.uv.y) * step(in.uv.y, 1.02)
                         * step(1e-5, length(uv_x) + length(uv_y));
            let room_w = flat_pane * uv_valid;
            let uv = clamp(in.uv, vec2f(0.001), vec2f(0.999));

            let rd_local = vec3f(dot(d_obj, right), dot(d_obj, up), dot(d_obj, -n_obj));
            let interior = window_room(uv, rd_local, room, broken);

            // Translucent curtains & venetian blinds directly behind the glass pane.
            let edge = min(uv, 1. - uv);
            let blind = step(.28 + .92 * room.y, uv.y);
            let slats = 0.72 + 0.28 * sin(uv.y * 125.);
            let fold = sin(91. * uv.x + room.y * 4.);
            let curtain = 1. - smoothstep(.07, .11, edge.x + room.x * .24 - .08 * uv.y);
            let fabric = max(blind * 0.88, curtain * 0.85) * room_w;

            // Muntin and outer-frame shadow cast slightly offset onto interior curtains/blinds.
            let s_obj = turned(vec4f(-in.turn.xyz, in.turn.w), s.sun.xyz);
            let sh_off = clamp(-vec2f(dot(s_obj, right), dot(s_obj, up)) * 0.065, vec2f(-0.08), vec2f(0.08));
            let suv = uv + sh_off;
            let s_edge = min(suv, 1. - suv);
            let frame_sh = 1. - smoothstep(0.025, 0.075, min(s_edge.x, s_edge.y));
            let muntin_v = 1. - smoothstep(0.012, 0.036, abs(suv.x - 0.5));
            let muntin_h = 1. - smoothstep(0.010, 0.030, abs(suv.y - 0.55));
            let muntin_sh = max(frame_sh, max(muntin_v, muntin_h)) * smoothstep(0.02, 0.25, max(dot(s_obj, n_obj), 0.));

            let cloth_col = vec3f(.22, .20, .17) * (.78 + .18 * fold * curtain + .34 * room.x) * mix(1., slats, blind * (1. - curtain));
            let cloth_shaded = cloth_col * (1. - muntin_sh * 0.42);
            let cloth_glow = cloth_col * (interior.lit * mix(0.45, 0.65, curtain) + dot(interior.fx, vec3f(0.25)) * 0.14) * (1. - broken)
                           + interior.fx * 0.16 * (1. - broken);

            // Windowsill silhouettes right behind the glass pane (~45% of residential windows).
            let prop_h = hash2(room * 29.3 + vec2f(4.1, 8.7));
            let has_prop = step(0.55, prop_h.x) * (1. - broken) * room_w;
            let prop_x = mix(0.24, 0.76, prop_h.y);
            let is_lamp = fract(prop_h.x * 7.31) >= 0.52;
            // Potted houseplant silhouette (terracotta pot + radiating leaf clusters).
            let pot_w = mix(0.055, 0.078, clamp(uv.y / 0.15, 0., 1.));
            let pot = step(abs(uv.x - prop_x), pot_w) * step(uv.y, 0.15);
            let dx_p = (uv.x - prop_x);
            let leaf_a = 1. - smoothstep(0.052, 0.068, length(vec2f(dx_p * 1.15, (uv.y - 0.22) * 0.95)));
            let leaf_b = 1. - smoothstep(0.044, 0.058, length(vec2f((dx_p - 0.055) * 1.0, (uv.y - 0.26) * 1.2)));
            let leaf_c = 1. - smoothstep(0.044, 0.058, length(vec2f((dx_p + 0.052) * 1.0, (uv.y - 0.25) * 1.2)));
            let leaf_d = 1. - smoothstep(0.036, 0.048, length(vec2f((dx_p - 0.015) * 1.1, (uv.y - 0.31) * 1.1)));
            let plant_sil = max(pot, max(max(leaf_a, leaf_b), max(leaf_c, leaf_d)));
            // Table lamp silhouette (weighted base, slender stem, flared lampshade).
            let l_base = step(abs(dx_p), 0.048) * step(uv.y, 0.042);
            let l_stem = step(abs(dx_p), 0.010) * step(0.04, uv.y) * step(uv.y, 0.22);
            let shade_t = clamp((uv.y - 0.20) / 0.15, 0., 1.);
            let shade_w = mix(0.095, 0.056, shade_t);
            let l_shade = step(abs(dx_p), shade_w) * step(0.20, uv.y) * step(uv.y, 0.35);
            let lamp_sil = max(max(l_base, l_stem), l_shade);
            let prop_sil = select(plant_sil, lamp_sil, is_lamp) * has_prop;
            let prop_col = select(vec3f(0.018, 0.024, 0.016), vec3f(0.024, 0.020, 0.018), is_lamp);
            let shade_glow = vec3f(1.35, 0.86, 0.36) * l_shade * select(0., 1., is_lamp) * has_prop * interior.lit * 0.65;

            // Subtle pane bevel AO near window frame & clean tint blend for car windows.
            let bevel_ao = 0.52 + 0.48 * smoothstep(.0, .085, min(edge.x, edge.y));
            let glass_tint = mix(vec3f(0.012, 0.020, 0.028), vec3f(0.016, 0.030, 0.042), room_w);
            color = mix(glass_tint, cloth_shaded * 0.55, fabric * 0.58 * (1. - broken)) * mix(1., bevel_ao, room_w);
            color = mix(color, prop_col, prop_sil * 0.82);
            color *= 1. - .86 * broken;

            rough = mix(mix(.065, .088, room_w), .88, broken);
            coat = .88 * (1. - broken);
            coat_rough = .065;
            // Two glazing units sit at slightly different angles in the frame.
            let lean = (room.y - .5 + step(.7, uv.x) * .35) * .040 * room_w;
            tilt = vec3f(0., lean, 0.);

            // Animated streaking storm raindrops running down exterior window glass.
            if s.rim.w > 0.1 && far < 70. && room_w > 0.01 && broken < 0.5 {
                let rain_fade = smoothstep(0.1, 0.45, s.rim.w) * smoothstep(70., 22., far) * room_w * (1. - broken);
                let col_u = uv.x * 18. + room.x * 13.;
                let col_id = floor(col_u);
                let rh = hash2(vec2f(col_id, room.y * 17. + 3.1));
                let cx = fract(col_u) - (0.25 + 0.5 * rh.x);
                let drop_phase = fract(uv.y + s.eye.w * (0.42 + 0.38 * rh.y) + rh.x * 7.3);
                let dy = drop_phase - 0.15;
                let bead = exp(-(cx * cx * 95. + dy * dy * 420.));
                let trail = smoothstep(0.08, 0.0, abs(cx)) * smoothstep(0.0, 0.06, dy) * (1. - smoothstep(0.06, 0.34, dy)) * 0.65;
                let drop_grad = vec2f(-cx * bead * 4.5, -dy * bead * 8.5 - trail * 0.18);
                tilt += (right * drop_grad.x + up * drop_grad.y) * rain_fade * 0.45;
                rough = mix(rough, 0.032, clamp(bead + trail, 0., 1.) * rain_fade * 0.8);
                coat = max(coat, clamp(bead * 1.1 + trail * 0.6, 0., 1.) * rain_fade);
                coat_rough = mix(coat_rough, 0.025, clamp(bead, 0., 1.) * rain_fade);
                color += vec3f(0.12, 0.15, 0.18) * bead * rain_fade * (0.35 + 0.65 * (1. - s.sunlight.w));
            }

            let room_behind = mix(interior.color * (1. - muntin_sh * 0.25), interior.color * 0.28 + cloth_glow, fabric);
            let behind = mix(room_behind, shade_glow, prop_sil * 0.90) * bevel_ao;
            glow = behind * room_w;
        }
        case 43: {
            // Brushed & weathered zinc patina for sills, gutters, flashing & hardware.
            let brush = puff(vec3f(p.x * 16., p.y * 2.1, p.z * 2.1));
            let patina = puff(p * 1.15);
            let streak = puff(vec3f(p.x * 1.8, p.y * 0.25, p.z * 1.8));
            color = mix(vec3f(.21, .235, .252), vec3f(.30, .318, .326), patina) * (.84 + .24 * brush) * (.88 + .18 * streak);
            rough = mix(.30, .48, patina * 0.7 + (1. - brush) * 0.3);
            metal = mix(.82, .62, patina * 0.55);
            tilt = vec3f(0., (brush - 0.5) * 0.06, 0.);
        }
        case 44: {
            let spray = textureSampleGrad(bumps, tiles, in.uv, 5, uv_x*.39, uv_y*.39);
            let density = select(spray.b,spray.a,winter());
            let tuft = puff(p*.87) + .62*puff(p.zxy*1.63) - .62;
            if density + tuft*.33 < select(.258,.08,winter()) { discard; }
            let height = smoothstep(.22,.96,p.y/in.stretch.y);
            let pigment = select(team, vec3f(.33,.145,.024), autumn());
            color = select(pigment,vec3f(.12,.094,.069),winter())*(.44+height*.84)*clamp(.52+.92*density+tuft*1.97,.28,1.87);
            n = normalize(.32*n + vec3f(0., .51, 0.) + turned(in.turn, p/in.stretch - vec3f(0.,.61,0.)));
            rough = .83;
        }
        case 30: {
            let wall = select(p.xy, p.zy, side.x > side.z);
            let fw_w = length(fwidth(wall));
            let back_q = vec4f(-in.turn.xyz, in.turn.w);
            let v_loc = turned(back_q, -d);
            let vt = select(v_loc.xy / max(abs(v_loc.z), 0.35), v_loc.zy / max(abs(v_loc.x), 0.35), side.x > side.z);
            let grid = abs(fract(wall / vec2f(1.51, 2.4)) - .5);
            let frame = smoothstep(.462, .492, max(grid.x, grid.y)) * (1. - smoothstep(.08, .38, fw_w));
            let mullion_ao = smoothstep(.36, .47, max(grid.x, grid.y));
            // Subtle interior slab / ceiling-band parallax depth behind curtain walls.
            let inner = wall - vt * vec2f(0.28, 0.22);
            let cell = floor(inner / vec2f(1.51, 2.4));
            let cell_h = hash2(cell + in.state.w);
            let cell_v = fract(inner.y / 2.4);
            let slab = smoothstep(0.14, 0.04, abs(cell_v - 0.02));
            let light_strip = smoothstep(0.12, 0.02, abs(cell_v - 0.84)) * step(0.45, cell_h.x);
            let office_col = mix(vec3f(.024, .048, .064), vec3f(.055, .072, .084), cell_h.y) * (1. - slab * 0.55) * (1. - mullion_ao * 0.28);
            color = mix(office_col, vec3f(.16, .18, .195), frame);
            rough = mix(.09, .48, frame);
            coat = 0.55 * (1. - frame);
            coat_rough = 0.08;
            let lit_tone = mix(vec3f(.86, .66, .38), vec3f(.68, .78, .86), step(0.65, cell_h.y));
            glow = lit_tone * s.sunlight.w * (1. - frame) * (.22 + .52 * light_strip + .26 * puff(p * .05));
        }
        case 31: {
            let slat = fract(p.y*6.);
            let fine = 1.-smoothstep(.04,.18,fwidth(p.y));
            color = mix(team,vec3f(.12,.133,.141),.68)*(1.-.42*step(.88,slat)*fine);
            tilt.y = (slat-.5)*.36*fine;
            rough = .49;
            metal = .23;
        }
        case 32: {
            // Authentic Finnish split granite fieldstone plinth (luonnonkivisokkeli) on traditional houses & barns;
            // formwork concrete on modern flats, works, shops, rivitalo, and bridge piers.
            let grit = puff(p * .74);
            let fine_grit = puff(p * 3.8);
            let fw_c = length(fwidth(p.y));
            let detail_c = 1. - smoothstep(.08, .28, fw_c);
            let fieldstone = in.state.z >= 0. && in.state.z < 3.5 && in.state.w > 0.01 && in.stretch.y < 14. && abs(in.own_normal.y) < 0.7;
            if fieldstone {
                let along_x = side.x > side.z;
                let su = select(p.x, p.z, along_x);
                let st = vec2f(su / 0.72, p.y / 0.40);
                let warp = vec2f(puff(p * 3.1 + in.state.w) - 0.5, puff(p.zxy * 3.1 + 4.7) - 0.5) * 0.22;
                let gp = st + warp;
                let cell = floor(gp);
                let f = fract(gp);
                var d1 = 9.;
                var d2 = 9.;
                var stone_id = vec2f(0.);
                var best_r = vec2f(0.);
                var second_r = vec2f(0.);
                for (var j = -1; j <= 1; j++) {
                    for (var i = -1; i <= 1; i++) {
                        let nb = vec2f(f32(i), f32(j));
                        let rnd = hash2(cell + nb + vec2f(in.state.w * 3.7, 1.9));
                        let r = nb + (0.14 + 0.72 * rnd) - f;
                        let dd = dot(r, r);
                        if dd < d1 {
                            d2 = d1;
                            second_r = best_r;
                            d1 = dd;
                            best_r = r;
                            stone_id = rnd;
                        } else if dd < d2 {
                            d2 = dd;
                            second_r = r;
                        }
                    }
                }
                let edge_vec = second_r - best_r;
                let edge_n = edge_vec / max(length(edge_vec), 1e-4);
                let edge_dist = dot(0.5 * (best_r + second_r), edge_n);
                let mortar = (1. - smoothstep(0.028, 0.088, edge_dist)) * detail_c;
                let bevel = smoothstep(0.032, 0.14, edge_dist) * (1. - smoothstep(0.14, 0.24, edge_dist));
                // Nordic granite palette: cool grey, pale pinkish-feldspar, warm light grey, dark biotite charcoal.
                var granite = mix(vec3f(0.32, 0.33, 0.34), vec3f(0.39, 0.33, 0.31), smoothstep(0.22, 0.48, stone_id.x));
                granite = mix(granite, vec3f(0.41, 0.39, 0.36), smoothstep(0.52, 0.78, stone_id.x));
                granite = mix(granite, vec3f(0.16, 0.165, 0.175), smoothstep(0.78, 0.96, stone_id.x));
                let speckle = puff(p * 14. + stone_id.y * 9.3);
                let mica = smoothstep(0.72, 0.88, puff(p.zxy * 21. + stone_id.x * 5.7));
                granite *= (0.86 + 0.24 * stone_id.y) * (0.84 + 0.30 * speckle + 0.14 * mica);
                let mortar_col = vec3f(0.44, 0.43, 0.39) * (0.86 + 0.24 * fine_grit);
                color = mix(granite, mortar_col, mortar * 0.88);
                // Subtle base moss/damp splash near ground contact.
                let damp_band = (1. - smoothstep(0.0, 0.48, p.y + (grit - 0.5) * 0.18));
                let moss_col = vec3f(0.10, 0.135, 0.07);
                color = mix(color, mix(color * 0.58, moss_col, 0.38 * grit), damp_band * 0.65);
                let bevel_xy = edge_n * bevel * 0.55;
                let rough_facet = (fine_grit - 0.5) * 0.20 + (speckle - 0.5) * 0.14;
                tilt = select(
                    vec3f(bevel_xy.x + rough_facet, bevel_xy.y + rough_facet, 0.),
                    vec3f(0., bevel_xy.y + rough_facet, bevel_xy.x + rough_facet),
                    along_x,
                ) * detail_c;
                rough = mix(mix(0.76, 0.90, stone_id.y) - mica * 0.10, 0.94, mortar);
                rough = mix(rough, 0.64, damp_band * 0.30 * (1. - mortar));
            } else {
                // Concrete foundations & bridge piers: formwork seams, tie-rod dimples, aggregate grit & waterline tide/algae.
                let water = puff(p * vec3f(.18, .014, .18));
                let world_y = in.near.y + s.eye.y;
                let tide = smoothstep(-.1, 1.3, world_y);
                let seam_y = abs(fract(p.y * 2.4) - .5);
                let form_seam = (1. - smoothstep(.01, .035, seam_y)) * step(side.y, .55) * detail_c;
                // Subtle tie-rod dimples in a staggered grid on vertical formwork faces.
                let wall_u = select(p.x, p.z, side.x > side.z);
                let tie_cell = fract(vec2f(wall_u * 0.85, p.y * 1.2)) - 0.5;
                let tie_dimple = (1. - smoothstep(0.025, 0.06, length(tie_cell))) * step(side.y, .55) * detail_c;
                // Dark damp/moss ground-contact splash band near the base (p.y < 0.6).
                let damp_band = (1. - smoothstep(0.0, 0.6, p.y + (grit - 0.5) * 0.22)) * step(side.y, .75);
                let moss_col = vec3f(0.11, 0.14, 0.08);
                color = vec3f(.307, .299, .277) * (.66 + .24 * grit + .12 * fine_grit + .26 * water) * (.56 + .44 * tide);
                color *= 1. - form_seam * 0.22 - tie_dimple * 0.34;
                color = mix(color, mix(color * 0.52, moss_col, 0.32 * grit), damp_band * 0.72);
                // Waterline dark olive-green/charcoal algae & moss band (0.0..0.95 m) + glossy wet band (0.0..0.45 m).
                let algae_top = 0.95 + (grit - 0.5) * 0.26 + (fine_grit - 0.5) * 0.10;
                let algae_band = (1. - smoothstep(0.42, algae_top, world_y)) * smoothstep(-0.35, 0.0, world_y + 0.15) * step(side.y, 0.80);
                let algae_col = mix(vec3f(0.045, 0.055, 0.032), vec3f(0.095, 0.115, 0.048), grit);
                color = mix(color, algae_col, algae_band * 0.82);
                let wet_wl = (1. - smoothstep(0.18, 0.45 + (grit - 0.5) * 0.10, world_y)) * step(-0.2, world_y) * step(side.y, 0.80);
                color *= 1. - wet_wl * 0.26;
                // Pale winter ice-scour abrasion marks near the waterline.
                var scour_scrape = 0.;
                if winter() {
                    let scour_band = smoothstep(0.0, 0.16, world_y) * (1. - smoothstep(0.55, 0.92, world_y)) * step(side.y, 0.72);
                    scour_scrape = smoothstep(0.52, 0.82, puff(vec3f(wall_u * 1.4, world_y * 9.5, p.z * 1.4))) * scour_band;
                    color = mix(color, vec3f(0.46, 0.47, 0.45), scour_scrape * 0.58);
                }
                let seam_slope = sign(fract(p.y * 2.4) - .5) * form_seam * 0.22;
                tilt = vec3f((fine_grit - 0.5) * 0.12, seam_slope + (fine_grit - 0.5) * 0.10, (puff(p.zxy * 3.8) - 0.5) * 0.12) * detail_c;
                rough = mix(.86, .58, damp_band * 0.45);
                rough = mix(rough, 0.18, wet_wl * 0.85);
                rough = mix(rough, 0.92, scour_scrape * 0.45);
                coat = max(coat, wet_wl * 0.65);
                coat_rough = mix(coat_rough, 0.10, wet_wl * 0.80);
            }
        }
        case 33: {
            // Bridge surfacing. The phase advances across expansion joints.
            let along = p.x + in.state.w;
            let across = abs(p.z);
            let radius = in.stretch.z * .21375;
            let aa = max(.022, fwidth(p.z) * .55);
            let aa_x = max(.022, fwidth(along) * .55);
            let wear = 1. - smoothstep(.17, .43, abs(abs(across - radius * .5) - .72));
            let stripe = 1. - smoothstep(.095 - aa, .095 + aa, abs(across - radius + .29));
            let dash = (1. - smoothstep(.091 - aa, .091 + aa, across)) * step(abs(fract(along / 12.) - .5), .157);
            let grain = puff(vec3f(along * .6, .2, p.z * .6));
            let agg = puff(vec3f(along * 4.5, .4, p.z * 4.5));
            // Steel expansion joint strips across bridge deck.
            let j_dist = abs(fract(along / 24.) - .5) * 24.;
            let exp_steel = (1. - smoothstep(.12 - aa_x, .12 + aa_x, j_dist)) * (1. - smoothstep(.18, .65, aa_x));
            let exp_gap = (1. - smoothstep(.025 - aa_x, .025 + aa_x, j_dist)) * exp_steel;
            color = vec3f(.081, .083, .086) * (.82 + .30 * grain + .14 * agg - .16 * wear);
            color = mix(color, vec3f(.71, .69, .61), max(stripe, dash) * (.64 + .3 * grain) * (1. - smoothstep(.12, .64, aa)));
            color = mix(color, vec3f(.24, .25, .26) * (1. - exp_gap * 0.85), exp_steel);
            if winter() { color = mix(color, vec3f(.52, .56, .63), (.49 - .38 * wear) * (1. - exp_steel * 0.6)); }
            metal = exp_steel * 0.72 * (1. - exp_gap);
            rough = mix(mix(.78, .60, wear), .36, exp_steel * (1. - exp_gap));
            tilt = vec3f((agg - 0.5) * 0.14 - exp_gap * 0.25, 0., (puff(vec3f(along * 4.5, 1.3, p.z * 4.5)) - 0.5) * 0.14) * (1. - smoothstep(.14, .55, aa));
        }
        case 34: {
            color = vec3f(.32,.355,.37)*(.87+.22*puff(p*.3));
            rough = .4;
            metal = .64;
            if p.y > .9 && abs(p.x) < .14 { color = vec3f(.93,.51,.08); }
        }
        case 36: {
            color = vec3f(.131,.091,.061)*(.58+.84*puff(p*vec3f(.85,.09,.85)));
            rough = .93;
        }
        case 37: {
            let clumps = puff(p*.24)*.67+puff(p*.81)*.33;
            let sunward = max(dot(n,s.sun.xyz),0.);
            let height = smoothstep(.16,.88,p.y/in.stretch.y);
            color = team * (.44+height*.81) * (.44+clumps*1.12+sunward*.24);
            if valley() {
                let leaf = puff(p * 1.27) - .385;
                let group = clumps - .385;
                if (group + leaf * .62) * (1. - smoothstep(100., 480., far)) < -.118 { discard; }
                color *= clamp(.68 + 1.9 * group + 1.2 * leaf, .23, 1.2);
            }
            if autumn() {
                color = mix(color, vec3f(0.32, 0.14, 0.025) * (.55 + clumps * 0.9), 0.78);
            }
            if winter() {
                let frost = smoothstep(.24,.76,n.y+clumps-.46);
                color = mix(vec3f(.086,.076,.064),vec3f(.64,.69,.76),frost);
            }
            rough = .98;
            tilt = (vec3f(clumps,puff(p.yzx*.37),puff(p.zxy*.4))-.5)*1.3;
        }
        case 38: {
            // Live planar render-to-texture portal interior view!
            let uv_loc = in.own.xy / max(in.stretch.x, 1.);
            let r = length(uv_loc);
            let swirl_a = (1. - smoothstep(0.15, 0.88, r)) * 0.25 + smoothstep(0.55, 0.88, r) * 0.95;
            let ang = swirl_a * sin(s.eye.w * 3.5 + r * 6.);
            let rot = mat2x2f(cos(ang), -sin(ang), sin(ang), cos(ang));
            let uv = clamp((rot * uv_loc) * 0.54 + 0.5, vec2f(0.01), vec2f(0.99));
            let dest = textureSampleLevel(portal_tex, once, vec2f(uv.x, 1. - uv.y), 0.).rgb;
            let rim = smoothstep(0.62, 0.88, r);
            let ring_col = in.paint.rgb * (2.6 + 0.8 * sin(s.eye.w * 7. + atan2(uv_loc.y, uv_loc.x) * 4.));
            return vec4f(haze(mix(dest * 1.15, ring_col, rim * 0.82), d, far), 1.);
        }
        case 39: {
            // Glowing animated portal energy rim.
            let pulse = 0.78 + 0.22 * sin(s.eye.w * 8. + atan2(in.own.y, in.own.x) * 5.);
            return vec4f(haze(in.paint.rgb * (4.2 * pulse), d, far), 1.);
        }
        case 35: {
            // Crisp authentic Finnish painted-white trim (ikkunanpielet, nurkkalaudat, otsalaudat).
            let along_x = side.x > side.z;
            let g_u = select(p.x, p.z, along_x);
            let g_w = select(p.z, p.x, along_x);
            let brush_v = puff(vec3f(g_u * 20., p.y * 2.6, g_w * 20.));
            let brush_h = puff(vec3f(g_u * 2.6, p.y * 20., g_w * 20.));
            let wood_g = mix(brush_v, brush_h, smoothstep(0.45, 0.75, side.y));
            let bevel = puff(p * 3.1);
            let splash = (1. - smoothstep(0.0, 0.40, p.y)) * (0.60 + 0.40 * bevel);
            color = vec3f(.84, .83, .80) * (.94 + .10 * wood_g + .04 * (bevel - .5));
            color = mix(color, vec3f(.48, .45, .39), splash * 0.28);
            rough = .46 + .12 * wood_g + splash * 0.26;
            tilt = vec3f((wood_g - 0.5) * 0.045, 0., (wood_g - 0.5) * 0.045);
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
            if valley() {
                // Weathered sheet metal, with fewer red roofs on large halls.
                let oxide = select(vec3f(.133,.042,.024), vec3f(.071,.064,.053), in.state.z >= 4.);
                roof_col = select(roof_col, oxide, r_pick > .62);
                roof_col *= .66 + .47 * hash2(vec2f(in.state.w, 6.)).x;
            }
            let clay = r_pick > .78 && in.state.z < 3.;
            let along_x = side.x > side.z;
            let seam_u = select(p.x, p.z, along_x) * select(2.1, 4.4, clay);
            let lap_v = select(p.z, p.x, along_x) * 0.46;
            let seam_soft = 1. - smoothstep(0.12, 0.55, fwidth(seam_u));
            let seam_d = abs(fract(seam_u) - 0.5);
            // Sharper standing-seam specular ribs + per-panel oxidation/sheen variation.
            let seam_rib = smoothstep(0.075, 0.015, seam_d);
            let seam_edge = sign(fract(seam_u) - 0.5) * smoothstep(0.12, 0.03, seam_d) * (1. - smoothstep(0.03, 0.0, seam_d));
            let panel_h = hash2(vec2f(floor(seam_u), in.state.w * 2.3));
            let lap_seam = smoothstep(0.03, 0.0, abs(fract(lap_v) - 0.5)) * (1. - select(0., 1., clay)) * seam_soft;
            color = roof_col * (0.90 + 0.18 * puff(p / 5.)) * (0.90 + 0.20 * panel_h.x) * (1. - seam_rib * 0.16 * seam_soft - lap_seam * 0.22);
            let rib_tilt = (sin(seam_u * 2. * PI) * 0.28 + seam_edge * 0.48) * seam_soft;
            tilt = select(vec3f(rib_tilt, lap_seam * 0.18, 0.), vec3f(0., lap_seam * 0.18, rib_tilt), along_x);
            let rows = fract(p.y * 6.4);
            let rain = puff(p * vec3f(.24, .027, .025));
            color *= .81 + .34 * rain;
            if clay {
                color *= 1. - smoothstep(.78, .97, rows) * .41 * seam_soft;
                tilt.y = (rows - .5) * .39 * seam_soft;
            }
            // Subtle ridge/valley moss in summer.
            if !winter() && !autumn() {
                let moss_n = smoothstep(0.56, 0.84, puff(p * 1.1 + 3.2)) * smoothstep(0.42, 0.72, rain);
                let ridge_zone = max(smoothstep(0.82, 1.0, p.y / max(in.stretch.y, 0.001)), seam_rib * 0.55);
                color = mix(color, vec3f(0.11, 0.145, 0.065), moss_n * ridge_zone * 0.34);
            }
            var roof_cover = 0.;
            if winter() {
                roof_cover = smoothstep(.44, .8, n.y) * (.76 + .23 * rain);
                color = mix(color, vec3f(.66, .72, .81), roof_cover);
                tilt *= 1. - roof_cover;
            }
            metal = select(mix(.28, .48, seam_rib * seam_soft), .01, clay || winter());
            rough = mix(0.38 + 0.18 * puff(p / 3.5) + 0.08 * (panel_h.y - 0.5), 0.24, seam_rib * seam_soft * select(1., 0., clay));
            rough = mix(rough, 0.72, roof_cover);
            coat = 0.20 * (1. - roof_cover);
            coat_rough = 0.22;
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
            // Subtle vertical rust-runoff streaks below roofline and fastener rows.
            let h_norm = p.y / max(in.stretch.y, 0.001);
            let rib_u = floor(wave * 0.25 + 0.5);
            let rib_h = hash2(vec2f(rib_u, in.state.w * 2.1 + 5.3));
            let rib_line = 1. - smoothstep(0.08, 0.28, abs(fract(wave * 0.25 + 0.5) - 0.5));
            let top_run = smoothstep(0.40 + rib_h.x * 0.42, 0.98, h_norm) * smoothstep(0.30, 0.82, rib_h.y);
            let purlin_y = p.y * 0.42;
            let purlin_run = smoothstep(0.35, 0.96, fract(purlin_y)) * step(0.60, hash2(vec2f(rib_u, floor(purlin_y) + in.state.w)).x);
            let rust_streak = clamp(top_run * 0.95 + purlin_run * 0.6, 0., 1.) * rib_line * soft;
            color = mix(color, vec3f(0.16, 0.068, 0.030), rust_streak * 0.62);
            rough = mix(rough, 0.88, rust_streak * 0.5);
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
            // Live cockpit displays: Left MFD (tactical radar/lock/threat), Center UFC (keypad + AoA/G indexer),
            // Right MFD (live rolling & pitching ADI + Throttle/AB + Airframe Health), Master Caution & HUD optics.
            color = vec3f(0.006, 0.011, 0.010);
            rough = 0.07;
            let bank = in.controls.x;
            let pitch = in.controls.y;
            let throttle = in.controls.z;
            let g_norm = in.controls.w;
            let caution = in.state.x;
            let damage = in.state.y;
            let lock_sig = in.state.w;
            let emerald = vec3f(0.06, 0.86, 0.50);
            let amber = vec3f(1.85, 0.82, 0.08);
            let red_hot = vec3f(2.60, 0.24, 0.06);
            let blink = 0.42 + 0.58 * step(0.5, fract(s.eye.w * 4.5));

            if p.y > -0.448 {
                if abs(p.x) < 0.12 {
                    // Recessed HUD projector optics lens glow.
                    let lens_r = length((p.xz - vec2f(0., -1.41)) * vec2f(11., 9.5));
                    let ring = smoothstep(0.08, 0.0, abs(lens_r - 0.68)) * 0.35;
                    glow = vec3f(0.08, 0.96, 0.56) * (exp(-lens_r * lens_r * 1.8) * 0.72 + ring);
                } else {
                    // Edge-lit emerald optical HUD combiner glass bevels.
                    color = vec3f(0.015, 0.055, 0.040);
                    rough = 0.05;
                    glow = vec3f(0.06, 0.88, 0.50) * 0.44;
                }
            } else if p.y > -0.482 && abs(p.x) > 0.11 {
                // Master caution strip: crisp dim green when nominal, bright pulsing amber/red on threat or damage.
                let alert = max(caution, smoothstep(0.40, 0.75, damage));
                glow = mix(vec3f(0.03, 0.22, 0.13), mix(amber, red_hot, step(0.5, caution)) * blink, alert);
            } else if abs(p.x) < 0.11 {
                // Center Up-Front Controller (UFC): backlit keypad grid, digital readout bar & AoA/G indexer chevrons.
                let u = clamp((p.x + 0.105) / 0.21, 0., 1.);
                let v = clamp((p.y + 0.650) / 0.175, 0., 1.);
                let px_w = max(length(fwidth(vec2f(u, v))), 0.010);
                let border = smoothstep(0.46, 0.495, max(abs(u - 0.5), abs(v - 0.5)));
                let key = step(0.22, fract(u * 4.)) * step(0.24, fract(v * 5.)) * step(0.08, v) * step(v, 0.56);
                let readout = step(0.61, v) * step(v, 0.75) * step(0.09, u) * step(u, 0.91);
                let segs = 0.65 + 0.35 * step(0.25, fract(u * 10.));
                var ufc = emerald * (0.04 + border * 0.35 + key * 0.22 + readout * segs * 0.55);
                // Top AoA/G indexer chevrons (v = 0.79..0.95).
                if v > 0.78 && v < 0.96 {
                    let cx = abs(u - 0.5);
                    let cy = (v - 0.87) * 5.5;
                    let chev = smoothstep(px_w * 2.2, 0., abs(abs(cx * 2.4 - 0.22) - abs(cy) * 0.35)) * step(cx, 0.36);
                    let center_dot = smoothstep(0.08, 0.03, length(vec2f(u - 0.5, (v - 0.87) * 1.2)));
                    let g_col = select(select(emerald, amber, g_norm > 0.55), red_hot * blink, g_norm > 0.90);
                    ufc += g_col * (chev * 0.75 + center_dot * 0.85);
                }
                glow = ufc;
            } else {
                // Crisp dark-glass fighter MFDs: Left = Tactical Radar/Lock/Threat, Right = Live ADI + Throttle + Health.
                let mfd_u = clamp((abs(p.x) - 0.16) / 0.31, 0., 1.);
                let u = select(mfd_u, 1. - mfd_u, p.x < 0.);
                let v = clamp((p.y + 0.690) / 0.195, 0., 1.);
                let cell = vec2f(u, v);
                let px_w = max(length(fwidth(cell)), 0.008);
                let aspect = 0.31 / 0.195;
                let border = smoothstep(0.47, 0.496, max(abs(u - 0.5), abs(v - 0.5)));

                if p.x < 0. {
                    // Left MFD: tactical radar scope with range rings, heading ticks, rotating sweep & threat/lock ring.
                    let d_r = vec2f((u - 0.5) * aspect, v - 0.5);
                    let r = length(d_r);
                    var line = border * 0.42;
                    line += smoothstep(px_w * 1.4, 0., abs(r - 0.30)) * 0.70;
                    line += smoothstep(px_w * 1.2, 0., abs(r - 0.15)) * 0.45;
                    line += max(smoothstep(px_w, 0., abs(d_r.x)), smoothstep(px_w, 0., abs(d_r.y))) * step(r, 0.42) * 0.28;
                    let ang_rad = atan2(d_r.y, d_r.x);
                    let ticks = smoothstep(0.08, 0.02, abs(fract(ang_rad / (2. * PI) * 12. + 0.5) - 0.5))
                              * step(0.38, r) * step(r, 0.43);
                    line += ticks * 0.75;
                    let sweep = fract(ang_rad / (2. * PI) - s.eye.w * 0.48);
                    line += exp(-sweep * 8.5) * step(r, 0.42) * 0.48;
                    var col = emerald * (0.04 + line);
                    // Outer lock / threat warning ring (r = 0.43).
                    let outer_ring = smoothstep(px_w * 1.9, 0., abs(r - 0.43));
                    let threat_col = red_hot * blink;
                    let lock_col = mix(amber, red_hot, smoothstep(0.75, 0.98, lock_sig));
                    let ring_col = select(
                        mix(emerald, lock_col, smoothstep(0.10, 0.85, lock_sig)),
                        threat_col,
                        caution > 0.5
                    );
                    let ring_gain = select(0.75 + 0.70 * lock_sig, 1.35, caution > 0.5);
                    col += ring_col * outer_ring * ring_gain;
                    glow = col;
                } else {
                    // Right MFD: Live rolling & pitching Artificial Horizon (ADI) + Throttle/AB + Airframe Health bars.
                    var col = emerald * (0.03 + border * 0.42);
                    // Left vertical bar (u = 0.05..0.14): Throttle / Afterburner.
                    if u > 0.04 && u < 0.15 && v > 0.08 && v < 0.92 {
                        let fill = clamp(throttle / 1.35, 0., 1.);
                        let bar_v = (v - 0.10) / 0.80;
                        let frame = smoothstep(0.035, 0.048, abs(u - 0.095)) + smoothstep(0.38, 0.405, abs(v - 0.50));
                        let lit = step(0., bar_v) * step(bar_v, fill) * step(0.06, u) * step(u, 0.13);
                        let ab_col = mix(vec3f(0.10, 0.88, 0.62), amber, smoothstep(0.70, 0.76, bar_v));
                        col += emerald * min(frame, 1.) * 0.35 + ab_col * lit * 0.92;
                    }
                    // Right vertical bar (u = 0.85..0.96): Airframe Health.
                    if u > 0.85 && u < 0.96 && v > 0.08 && v < 0.92 {
                        let hp = clamp(1. - damage, 0., 1.);
                        let bar_v = (v - 0.10) / 0.80;
                        let frame = smoothstep(0.035, 0.048, abs(u - 0.905)) + smoothstep(0.38, 0.405, abs(v - 0.50));
                        let lit = step(0., bar_v) * step(bar_v, hp) * step(0.87, u) * step(u, 0.94);
                        let hp_col = select(select(emerald, amber, hp < 0.60), red_hot * blink, hp < 0.30);
                        col += emerald * min(frame, 1.) * 0.35 + hp_col * lit * 0.92;
                    }
                    // Center ADI sphere (radius 0.41 in aspect-corrected space).
                    let adi = vec2f((u - 0.5) * aspect, v - 0.5);
                    let adi_r = length(adi);
                    if adi_r < 0.425 {
                        let cb = cos(bank);
                        let sb = sin(bank);
                        let rot = vec2f(adi.x * cb - adi.y * sb, adi.x * sb + adi.y * cb);
                        let h_y = rot.y + clamp(pitch * 0.42, -0.38, 0.38);
                        let inside_adi = smoothstep(0.415, 0.405, adi_r);
                        let sky_col = vec3f(0.03, 0.18, 0.30);
                        let gnd_col = vec3f(0.16, 0.075, 0.03);
                        col = mix(col, mix(gnd_col, sky_col, smoothstep(-0.008, 0.008, h_y)), inside_adi);
                        // Crisp horizon line & pitch ladder ticks.
                        let horiz = smoothstep(px_w * 1.5, 0., abs(h_y)) * inside_adi;
                        let ladder = (smoothstep(px_w * 1.2, 0., abs(abs(h_y) - 0.12))
                                    + smoothstep(px_w * 1.2, 0., abs(abs(h_y) - 0.24)))
                                   * step(0.04, abs(rot.x)) * step(abs(rot.x), 0.15) * inside_adi;
                        col += vec3f(0.75, 1.0, 0.88) * horiz * 0.95 + emerald * ladder * 0.65;
                        // Fixed center aircraft waterline chevron.
                        let wings = smoothstep(px_w * 1.5, 0., abs(adi.y)) * step(0.04, abs(adi.x)) * step(abs(adi.x), 0.14);
                        let center_pip = smoothstep(0.026, 0.012, adi_r);
                        col += amber * (wings + center_pip) * 0.95;
                        // ADI outer bezel ring.
                        let adi_ring = smoothstep(px_w * 1.6, 0., abs(adi_r - 0.41));
                        col += emerald * adi_ring * 0.78;
                    }
                    glow = col;
                }
            }
        }
        case 24: {
            // Matte anti-glare dark carbon cockpit interior, stealth canopy arch & HUD housing.
            let grain = puff(p * 16.);
            color = vec3f(0.020, 0.023, 0.026) * (0.86 + 0.28 * grain);
            rough = 0.76 + 0.10 * grain;
            metal = 0.14;
            open = 0.65;
        }
        case 45: {
            // Parked vehicle body: automotive metallic clearcoat paint, dark rubber lower trim & dusk lamps.
            let trim_mask = 1. - smoothstep(0.24 * in.stretch.y, 0.30 * in.stretch.y, p.y);
            let flake = 0.94 + 0.12 * puff(p * 18.);
            color = mix(team * flake, vec3f(0.045, 0.047, 0.050), trim_mask * 0.90);
            rough = mix(0.28, 0.82, trim_mask);
            metal = mix(0.35, 0.0, trim_mask);
            coat = 0.85 * (1. - trim_mask);
            coat_rough = 0.12;
            // Subtle headlight / taillight glow at dusk and night on front/rear faces.
            let lamp_y = step(0.28 * in.stretch.y, p.y) * step(p.y, 0.56 * in.stretch.y);
            let lamp_x = step(0.26 * in.stretch.x, abs(p.x)) * step(abs(p.x), 0.46 * in.stretch.x);
            let head_mask = step(own_n.z, -0.65) * lamp_y * lamp_x;
            let tail_mask = step(0.65, own_n.z) * lamp_y * lamp_x;
            let lamp_col = vec3f(2.4, 2.1, 1.55) * head_mask + vec3f(1.9, 0.14, 0.06) * tail_mask;
            glow = lamp_col * s.sunlight.w * 0.85;
        }
        case 46: {
            // Streetlamp / porch lantern luminaire glass housing.
            color = vec3f(0.85, 0.82, 0.72);
            rough = 0.18;
            glow = vec3f(3.2, 2.05, 0.95) * (0.15 + 2.4 * s.sunlight.w);
        }
        case 47: {
            // Silage / hay bale: wrapped matte-satin agricultural film or golden straw with spiral wrap creases.
            let bale_n = puff(p * 3.5);
            let wrap = sin((p.x * 13. + p.y * 8.5 + p.z * 5.) * 1.45);
            color = team * (0.86 + 0.28 * bale_n) * (0.95 + 0.06 * wrap);
            rough = 0.52;
            tilt = vec3f(wrap * 0.14, (bale_n - 0.5) * 0.18, wrap * 0.10);
        }
        case 48: {
            // Weathered dock / fence / firewood timber: silvered Nordic pine planks/logs & end-grain variation.
            let grain = puff(p * vec3f(4., 1.2, 4.));
            let fine_g = puff(vec3f(p.x * 14., p.y * 3.2, p.z * 14.));
            let plank_seam = smoothstep(0.05, 0.0, min(fract(p.z * 5.2), 1. - fract(p.z * 5.2)));
            let end_grain = step(0.75, max(side.x, side.z));
            let rings = 0.82 + 0.22 * sin(length(p.yz) * 28. + grain * 4.);
            color = team * (0.72 + 0.52 * grain) * mix(1. - plank_seam * 0.22, rings * 0.78, end_grain * 0.45);
            rough = 0.88;
            tilt = vec3f((fine_g - 0.5) * 0.18, (grain - 0.5) * 0.14, (fine_g - 0.5) * 0.18);
        }
        case 49: {
            // Airfield windsock fabric: alternating high-vis international orange & white bands with woven grain.
            let band_z = max(p.z, 0.) * 0.85;
            let aa_b = max(fwidth(band_z) * 0.8, 0.015);
            let is_orange = 1. - smoothstep(0.52 - aa_b, 0.52 + aa_b, fract(band_z));
            let orange = vec3f(0.88, 0.24, 0.03);
            let white = vec3f(0.82, 0.80, 0.76);
            let weave_soft = 1. - smoothstep(0.15, 0.6, fwidth(p.z * 28.));
            let weave = (sin(p.z * 110.) * sin((p.x + p.y) * 110.)) * 0.06 * weave_soft;
            let grain = 0.92 + 0.16 * puff(p * 12.);
            color = mix(white, orange, is_orange) * grain * (1. + weave);
            rough = 0.82;
            tilt = vec3f(weave * 0.35, weave * 0.35, 0.);
            // Subtle backlit sun translucency through thin nylon cloth.
            let back_sun = pow(clamp(dot(d, s.sun.xyz), 0., 1.), 3.) * clamp(s.sun.y * 4., 0., 1.);
            glow = color * s.sunlight.rgb * back_sun * 0.28;
        }
        case 50: {
            // Painted marine boat hull / exterior painted wood with crisp waterline boot-stripe & salt darkening.
            let h_rel = p.y / max(in.stretch.y, 0.001);
            let aa_h = max(fwidth(h_rel) * 0.8, 0.008);
            let plank = puff(vec3f(p.x * 1.4, p.y * 14., p.z * 1.4));
            let spray = puff(vec3f(p.x * 2.5, p.y * 6.0, p.z * 2.5));
            let stripe_white = 1. - smoothstep(0.022 - aa_h, 0.022 + aa_h, abs(h_rel - 0.30));
            let stripe_navy = 1. - smoothstep(0.026 - aa_h, 0.026 + aa_h, abs(h_rel - 0.25));
            let below_stripe = 1. - smoothstep(0.22 - aa_h, 0.22 + aa_h, h_rel);
            let salt_fade = smoothstep(0.22, 0.42, h_rel) * (1. - smoothstep(0.42, 0.65, h_rel)) * smoothstep(0.55, 0.85, spray);
            var hull = team * (0.92 + 0.14 * plank);
            hull = mix(hull, vec3f(0.06, 0.09, 0.14), stripe_navy);
            hull = mix(hull, vec3f(0.76, 0.75, 0.72), stripe_white);
            hull = mix(hull, hull * (0.48 + 0.22 * spray) * vec3f(0.86, 0.94, 0.88), below_stripe * 0.85);
            hull = mix(hull, vec3f(0.68, 0.70, 0.71), salt_fade * 0.22);
            color = hull;
            rough = mix(0.34, 0.24, below_stripe * 0.5);
            coat = mix(0.55, 0.78, below_stripe * 0.45);
            coat_rough = mix(0.18, 0.10, below_stripe * 0.5);
            tilt = vec3f(0., (plank - 0.5) * 0.06, 0.);
        }
        default: { color = in.paint.rgb; rough = 0.9; glow = in.paint.rgb * in.state.x; }
    }
    let world_n = normalize(turned(in.turn, own_n / max(in.stretch, vec3f(0.001))) + vec3f(0., 1e-6, 0.));
    // North-facing moss and lichen patina on roofs, concrete, and weathered timber outside winter.
    if !winter() && world_n.z < -0.25 && (in.material == 13 || in.material == 32 || in.material == 48) {
        let north_mask = smoothstep(-0.25, -0.78, world_n.z);
        let lichen_n = smoothstep(0.36, 0.78, puff(p * 1.35 + 7.1)) * (0.55 + 0.45 * puff(p * 4.2));
        let lichen_col = mix(vec3f(0.10, 0.135, 0.058), vec3f(0.16, 0.19, 0.095), puff(p * 3.1));
        color = mix(color, lichen_col, north_mask * lichen_n * 0.42);
        rough = mix(rough, 0.92, north_mask * lichen_n * 0.35);
    }
    // Snow settles on the upper faces of houses, hangars, wind turbines, bales, weathered timber and boat hulls.
    var snow_cap = 0.;
    if winter() && (in.material == 11 || in.material == 13 || in.material == 14 || in.material == 21 || in.material == 47 || in.material == 48 || in.material == 50) {
        snow_cap = smoothstep(0.35, 0.85, in.normal.y);
        color = mix(color, vec3f(0.74, 0.80, 0.86), snow_cap);
        rough = mix(rough, 0.76, snow_cap * 0.65);
    }
    // Wet rain-film clearcoat on aircraft skin and exposed world surfaces during storms.
    if s.rim.w > 0.05 {
        if in.material == 0 || in.material == 4 {
            coat = max(coat, s.rim.w * 0.85);
            coat_rough = mix(coat_rough, 0.08, s.rim.w * 0.75);
            rough = mix(rough, 0.22, s.rim.w * 0.40);
        } else if in.material == 13 || in.material == 32 || in.material == 33 || in.material == 45 || in.material == 48 || in.material == 50 {
            let wet = clamp(s.rim.w, 0., 1.);
            let rain_hit = mix(0.32, 1.0, smoothstep(-0.1, 0.55, world_n.y)) * (1. - snow_cap * 0.85);
            let wet_amt = wet * rain_hit;
            if in.material != 45 {
                color *= 1. - wet_amt * 0.16;
            }
            rough = mix(rough, select(0.24, 0.14, in.material == 45), wet_amt * 0.65);
            coat = max(coat, wet_amt * select(0.62, 0.92, in.material == 45));
            coat_rough = mix(coat_rough, 0.08, wet_amt * 0.75);
        }
    }
    // Directional rising soot plumes, charred timber/masonry & recessed smoldering fissures on damaged structures and aircraft.
    if in.state.y > 0.01 && in.material != 23 && in.material != 24 {
        let arch = in.material == 11 || in.material == 13 || in.material == 28 || in.material == 29 || in.material == 30 || in.material == 31 || in.material == 32 || in.material == 35 || in.material == 36 || (in.material >= 40 && in.material != 45);
        let dmg = in.state.y;
        // Vertically stretched rising smoke/soot plumes on buildings; aft-trailing streaks on aircraft.
        let plume_p = select(
            p * vec3f(0.42, 0.42, 0.14) + vec3f(in.state.w, 0., in.state.w * 0.7),
            p * vec3f(0.45, 0.18, 0.45) + vec3f(in.state.w, 0., in.state.w * 0.7),
            arch,
        );
        let plume = puff(plume_p);
        let breakup = puff(p * vec3f(0.75, 0.42, 0.75) + in.state.w * 1.3 + 2.3);
        let fine_d = puff(p * 2.4 + in.state.w * 0.9);
        let rise_bias = select(
            smoothstep(-0.4, 0.8, p.z / max(in.stretch.x, 1.)) * 0.14,
            smoothstep(-0.1, 0.85, p.y / max(in.stretch.y, 1.)) * 0.20,
            arch,
        );
        let soot_field = plume * 0.62 + breakup * 0.28 + fine_d * 0.10 + rise_bias + dmg * 0.52;
        let soot = smoothstep(0.88, 1.18, soot_field) * 0.86;
        color = mix(color, vec3f(0.024, 0.022, 0.021), soot);
        metal *= 1. - soot * 0.85;
        coat *= 1. - soot;
        rough = mix(rough, 0.96, soot);

        let char_field = plume * 0.44 + breakup * 0.36 + fine_d * 0.20 + dmg * 0.46;
        let is_timber = in.material == 11 || in.material == 28 || in.material == 35 || in.material == 36 || in.material == 40;
        let is_roof = in.material == 13;
        let bare = smoothstep(0.96, 1.04, char_field) * smoothstep(1.18, 1.07, char_field);
        let arch_expose = select(select(vec3f(0.26, 0.25, 0.23), vec3f(0.14, 0.13, 0.12), is_roof), vec3f(0.11, 0.082, 0.060), is_timber);
        let expose_col = select(vec3f(0.18, 0.175, 0.17), arch_expose, arch);
        color = mix(color, expose_col, bare * 0.80);
        metal = max(metal, bare * select(0.65, select(0.08, 0.35, is_roof), arch));
        rough = mix(rough, select(0.58, 0.90, arch), bare * 0.65);

        let wound = smoothstep(1.03, 1.18, char_field) * 0.92;
        color = mix(color, vec3f(0.014, 0.013, 0.012), wound);
        glow *= 1. - wound * 0.92;
        metal *= 1. - wound;
        coat *= 1. - wound;
        rough = mix(rough, 0.96, wound);
        let splinter = vec3f(
            puff(p * vec3f(2.2, 0.8, 2.2)) - 0.5,
            puff(p.zxy * 1.4) - 0.5,
            puff(p * vec3f(0.9, 1.6, 0.9)) - 0.5,
        );
        tilt += splinter * (wound * 1.35 + bare * select(0.25, 0.85, arch));

        // Subtle deep-recessed smoldering ember fissures ONLY inside the darkest ~8% of charred cracks.
        if dmg > 0.55 {
            let crack_a = abs(puff(p * vec3f(2.8, 1.5, 2.8) + in.state.w * 1.7) - 0.5);
            let crack_b = puff(p * 4.9 + in.state.w * 2.3 + 5.1);
            let fissure = (1. - smoothstep(0.0, 0.048, crack_a)) * smoothstep(0.62, 0.88, crack_b);
            let deep_char = smoothstep(1.10, 1.24, char_field);
            let flicker = 0.55 + 0.45 * sin(s.eye.w * 3.8 + p.x * 2.1 + p.y * 1.7 + p.z * 1.9) * (0.7 + 0.3 * sin(s.eye.w * 7.3 + p.y * 4.2));
            glow += vec3f(2.0, 0.30, 0.03) * fissure * deep_char * smoothstep(0.55, 0.92, dmg) * flicker;
        }
    }

    // Details further away than a pixel can show only make it rougher.
    let fades = smoothstep(420., 60., far);
    let bumpy = normalize(own_n + tilt * fades);
    let flipped = select(1., -1., dot(normalize(in.normal), d) > 0.15);
    n = normalize(turned(in.turn, bumpy / in.stretch)) * flipped;
    let curved = min((dot(bend_x, bend_x) + dot(bend_y, bend_y)) * 0.5, 0.16);
    rough = clamp(sqrt(clamp(rough, 0.045, 1.) * clamp(rough, 0.045, 1.) + curved), 0.045, 1.);

    let glass = in.material == 3;
    let world = in.near + s.eye.xyz;
    // 256-slot world-space deferred decals projected onto buildings, bridges, hangars & carriers.
    if in.material >= 5 && in.material != 23 && in.material != 24 && in.material != 46 {
        let n_decals = i32(s.cam_vel.x);
        for (var i = 0; i < n_decals; i++) {
            let dec = decals[i];
            let rad = dec.pos_radius.w;
            if rad <= 0. { continue; }
            let delta = world - dec.pos_radius.xyz;
            let d2 = dot(delta, delta);
            if d2 >= rad * rad * 1.44 { continue; }
            let r = sqrt(d2) / rad;
            let n_d = puff(world / max(rad * 0.5, 1.2) + dec.extra.z);
            let mask = (1. - smoothstep(0.25, 1.05, r + (n_d - 0.5) * 0.45)) * 0.84;
            color = mix(color, vec3f(0.015, 0.014, 0.013), mask);
            rough = mix(rough, 0.96, mask);
            let decal_crack = (1. - smoothstep(0.0, 0.06, abs(n_d - 0.5))) * smoothstep(0.48, 0.08, r);
            glow += vec3f(1.8, 0.28, 0.03) * dec.extra.y * decal_crack;
        }
    }
    var sun = shadow(in.near, n) * cloud_shadow(world);
    // Ships and houses stand in each other's shadow, and in their own.
    if (in.material >= 5 && in.material <= 11 && in.material != 7) || in.material == 13 || (in.material > 20 && in.material <= 24) || in.material >= 28 { sun *= wide_shadow(in.near, n); }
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
    let close = (in.material <= 4 || in.material == 7 || in.material == 8 || in.material == 12 || in.material == 42 || (in.material >= 25 && in.material <= 27)) && far < 260.;
    let ibl_irrad = textureSampleLevel(env_map, tiles, n, 5.).rgb;
    var around = mix(sky_ambient(n), ibl_irrad, 0.52) + gi_bounce(world, n, in.near);
    if close && n.y < 0.35 {
        let under = below(world, normalize(vec3f(n.x * 0.6, -1., n.z * 0.6)));
        around = mix(around, under, (0.5 - 0.5 * n.y) * 0.85);
    }
    let burley = burley_diffuse(nl, nv, lh, rough);
    var c = matte * (s.sunlight.rgb * sun * nl * burley + around * open * 0.95 + lamplight(in.near, n));
    // Grooves, seams and rivets occlude ambient specular environment light.
    let sees = open * clamp(1. + plate.tone * 1.6, 0.25, 1.);
    let refl = reflect(d, n);
    let ibl_spec = textureSampleLevel(env_map, tiles, refl, clamp(rough * 5., 0., 5.)).rgb;
    let env_spec = mix(surroundings(refl, rough, world, close), ibl_spec, select(0.75, 0.45, close && refl.y < 0.));
    c += mirrors_all * multi_comp * base_att * env_spec * sees;
    if in.material == 42 {
        c += surroundings(refl, rough, world, close) * (.09 + .14 * grazing) * (1. - rough);
    }
    c += s.sunlight.rgb * sun * facets(n, v, s.sun.xyz, max(rough, 0.09), mirrors) * multi_comp * base_att;
    if coat > 0.01 {
        let ibl_coat = textureSampleLevel(env_map, tiles, refl, clamp(coat_rough * 5., 0., 5.)).rgb;
        c += f_coat * mix(surroundings(refl, coat_rough, world, close), ibl_coat, 0.65) * sees;
        c += s.sunlight.rgb * sun * facets(n, v, s.sun.xyz, max(coat_rough, 0.06), vec3f(0.04)) * coat;
    }
    for (var i = 0; i < i32(s.extra.y); i++) {
        let to = s.lamps[i * 2].xyz - in.near;
        let part = dot(to, to) / (s.lamps[i * 2].w * s.lamps[i * 2].w);
        if part >= 1. { continue; }
        let vis = lamp_visibility(i, in.near, n);
        if vis <= 0.005 { continue; }
        let att = (1. - part) * (1. - part) / (1. + 22. * part);
        let l_dir = normalize(to);
        c += s.lamps[i * 2 + 1].rgb * att * vis * facets(n, v, l_dir, max(rough, 0.2), mirrors) * multi_comp * base_att;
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
