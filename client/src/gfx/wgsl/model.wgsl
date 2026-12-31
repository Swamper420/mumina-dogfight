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
    return s.wide * vec4f(turned(thing.turn, corner.at.xyz * thing.stretch) + thing.near, 1.);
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

// How much of its surroundings a surface mirrors, after Karis.
fn mirrored(mirrors: vec3f, rough: f32, nv: f32) -> vec3f {
    let r = rough * vec4f(-1., -0.0275, -0.572, 0.022) + vec4f(1., 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    return mirrors * (-1.04 * a + r.z) + 1.04 * a + r.w;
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

// How much of a star in a ring is here: ring, then star.
fn star(q: vec2f) -> vec2f {
    let r = length(q);
    let turn = abs(fract(atan2(q.x, q.y) / (2. * PI) * 5. + 0.5) - 0.5) * 2. * PI / 5.;
    let k = r * vec2f(cos(turn), sin(turn));
    // The edge from a point of the star to the notch beside it.
    let inside = 0.78 - k.x - k.y * 2.35;
    let soft = max(fwidth(r), 0.01);
    return vec2f(smoothstep(soft, -soft, abs(r - 0.93) - 0.07), smoothstep(-soft, soft, inside));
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
            let blot = puff(p / vec3f(17., 9., 21.) + in.state.w) + (puff(p / 5.1) - 0.5) * 0.35;
            let k = smoothstep(0.50, 0.53, blot);
            switch i32(in.state.z) % 8 {
                case 0: { color = mix(vec3f(0.115, 0.135, 0.16), vec3f(0.185, 0.21, 0.235), k); }
                case 1: { color = mix(vec3f(0.055, 0.10, 0.165), vec3f(0.15, 0.225, 0.30), k); }
                case 2: { color = mix(vec3f(0.065, 0.085, 0.04), vec3f(0.20, 0.155, 0.085), k); }
                default: { color = mix(vec3f(0.032, 0.036, 0.042), vec3f(0.055, 0.061, 0.068), k); }
            }
            // Light bellies.
            color = mix(color, vec3f(0.25, 0.275, 0.30), smoothstep(-0.2, -0.75, in.own_normal.y) * 0.5);
            // The team's colour on fins and wing tips.
            let fin = smoothstep(0.52, 0.56, p.y / in.paint.w) * step(0.4, side.x);
            let tip = smoothstep(0.80, 0.82, abs(p.x) / in.state.w);
            let stripe = step(0.86, abs(p.x) / in.state.w) * step(abs(p.x) / in.state.w, 0.90);
            color = mix(color, team, clamp(fin + tip, 0., 1.) * 0.92);
            color = mix(color, vec3f(0.8), stripe * 0.8);
            color *= 0.86 + 0.28 * puff(p / vec3f(6., 3., 1.7) + 0.3);
            color *= max(1. + plate.tone * 1.9, 0.1);
            rough = 0.33 + 0.09 * k + plate.rough * 0.55;
            // Soot settles around the nozzles, more of it behind the plates.
            if in.mark.w > 0. {
                let near = length((p - in.mark.xyz) * vec3f(1., 1., 0.55));
                let soot = smoothstep(2.4, 0.5, near) * (0.45 + 0.8 * puff(vec3f(p.x * 0.35, p.y * 0.35, p.z * 0.08)));
                color = mix(color, vec3f(0.030, 0.027, 0.025), clamp(soot, 0., 0.72));
                rough = mix(rough, 0.6, clamp(soot, 0., 1.));
            }
            // Wind and rain wear down the paint where they hit it first.
            let worn = smoothstep(-0.55, -0.95, in.own_normal.z) * smoothstep(0.35, 0.65, puff(p / vec3f(0.9, 0.9, 1.4)));
            color = mix(color, color * 1.35 + 0.03, worn * 0.7);
            // A star on the wings, and the number on the fins.
            if side.y > 0.75 && in.badge.x != 0. {
                let mine = star(vec2f(abs(p.x) - in.state.w * 0.60, in.badge.x - p.z) / 0.62);
                color = mix(mix(color, color * 0.35, mine.x), mix(team, vec3f(0.62), 0.35), mine.y * 0.85);
            }
            if side.x > 0.6 && p.y > in.paint.w * 0.25 && in.badge.y != 0. {
                let text = vec2f((in.badge.y - p.z) * sign(in.own_normal.x) / 0.92 + 0.5, (in.paint.w * 0.42 - p.y) / 0.56 + 0.5) * vec2f(2.2, 1.);
                let number = i32(in.state.z) / 8;
                let ink = digit(number / 10, text) + digit(number % 10, text - vec2f(1.2, 0.));
                color = mix(color, color * 0.22, ink * 0.85);
            }
            // Strips that shine at night, so that others can fly close by.
            let along = p.z / in.stretch.x;
            let strip = step(0.72, side.x) * max(
                step(abs(along + 0.60), 0.050) * step(abs(p.y - 0.10), 0.055),
                step(abs(p.z - in.badge.y), 0.75) * step(abs(p.y - in.paint.w * 0.27), 0.05));
            color = mix(color, vec3f(0.30, 0.33, 0.22), strip);
            glow = vec3f(0.30, 0.95, 0.38) * strip * s.sunlight.w * 0.55;
            // Scratches down to the metal.
            metal = smoothstep(0.30, 0.42, plate.tone);
            color = mix(color, vec3f(0.56, 0.57, 0.58), metal);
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
        case 6: { color = vec3f(0.13, 0.135, 0.14) * (0.85 + 0.3 * puff(p / 23.)) * (1. + plate.tone * 1.7); rough = 0.66 + plate.rough * 0.6; }
        case 7: { color = vec3f(0.75); rough = 0.4; }
        case 8: { color = vec3f(0.16, 0.17, 0.18) * (1. + plate.tone); rough = 0.5 + plate.rough * 0.3; }
        case 9: { color = vec3f(0.24, 0.035, 0.03); rough = 0.6; }
        case 10: { color = vec3f(0.62, 0.45, 0.10); rough = 0.6; }
        case 11: {
            // Houses with windows.
            let wall = select(p.xy, p.zy, side.x > side.z);
            let pane = fract(wall / vec2f(3.4, 3.3));
            let window = step(0., in.state.w) * step(0.22, pane.x) * step(pane.x, 0.78) * step(0.3, pane.y) * step(pane.y, 0.8) * step(side.y, 0.5);
            let soft = 1. - smoothstep(0.5, 1.6, length(fwidth(wall)));
            color = mix(in.paint.rgb, vec3f(0.05, 0.06, 0.08), window * mix(0.45, 1., soft) * 0.9);
            rough = mix(0.85, 0.07, window * soft);
            // Panes sit deep in the wall, and none of them hangs quite straight.
            let edge = smoothstep(vec2f(0.05), vec2f(0.), abs(abs(pane - vec2f(0.5, 0.55)) - vec2f(0.28, 0.25))) * sign(pane - vec2f(0.5, 0.55));
            let hangs = (hash2(floor(wall / vec2f(3.4, 3.3)) * 1.7 + in.state.w) - 0.5) * 0.05 * window;
            let lean = (edge * 0.55 * step(side.y, 0.5) * step(0.16, pane.x) * step(pane.x, 0.84) * step(0.24, pane.y) * step(pane.y, 0.86) + hangs) * soft;
            tilt = select(vec3f(lean.x, lean.y, 0.), vec3f(0., lean.y, lean.x), side.x > side.z);
            let on = step(0.80 - 0.38 * s.sunlight.w, hash2(floor(wall / vec2f(3.4, 3.3)) + in.state.w).x);
            glow = vec3f(1.6, 0.95, 0.42) * window * on * mix(0.35, 1., soft) * 0.8;
        }
        case 12: { color = in.paint.rgb * max(1. + plate.tone * 1.5, 0.1); rough = 0.5 + plate.rough * 0.4; metal = smoothstep(0.3, 0.42, plate.tone); }
        case 13: {
            // Painted roofs, from dark slate to iron red.
            color = mix(vec3f(0.048, 0.054, 0.06), vec3f(0.23, 0.043, 0.024), step(0.66, fract(in.state.w)));
            rough = 0.76;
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
        // Beak and dark feathers.
        case 15: { color = vec3f(1., 0.39, 0.035); rough = 0.32; glow = color * 0.16; }
        case 16: { color = vec3f(0.018, 0.012, 0.04); rough = 0.38; }
        case 17, 18, 19, 20: {
            color = textureSampleGrad(miku, tiles, in.uv, in.material - 17, uv_x, uv_y).rgb * 0.62;
            rough = 0.7;
            // The light is painted on already. Some of it stays in the shade and at night.
            glow = color * 0.2;
        }
        default: { color = in.paint.rgb; rough = 0.9; glow = in.paint.rgb * in.state.x; }
    }
    // Snow settles on the upper faces of houses and hangars.
    if winter() && (in.material == 11 || in.material == 13 || in.material == 21) {
        color = mix(color, vec3f(0.74, 0.80, 0.86), smoothstep(0.35, 0.85, in.normal.y));
    }
    // Soot and bare metal where it was hit.
    if in.state.y > 0.01 && in.material != 11 {
        let deep = puff(p / 6.3 + in.state.w) * 0.8 + puff(p / 1.7) * 0.28 + 0.14 + in.state.y * 0.42;
        let bare = smoothstep(1.00, 1.05, deep) * smoothstep(1.16, 1.08, deep);
        color = mix(color, vec3f(0.42, 0.41, 0.40), bare * 0.8);
        metal = max(metal, bare * 0.8);
        let wound = smoothstep(1.05, 1.24, deep) * 0.88;
        color = mix(color, vec3f(0.015), wound);
        metal *= 1. - wound;
        rough = mix(rough, 0.95, wound);
        tilt += vec3f(puff(p / 0.9) - 0.5, puff(p.zxy / 0.9) - 0.5, 0.) * wound * 1.4;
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
    var mirrors = mix(vec3f(0.04), color, metal);
    // A breath of gold on the canopy.
    if glass { mirrors = vec3f(0.11, 0.092, 0.055); }
    let mirrors_all = mirrored(mirrors, rough, nv);
    // What is mirrored doesn't get into the paint.
    let matte = color * (1. - metal) * (1. - mirrors_all);
    // Planes that are not too far away see what is below them.
    let close = (in.material <= 4 || in.material == 7 || in.material == 8 || in.material == 12) && far < 260.;
    var around = sky_ambient(n);
    if close && n.y < 0.35 {
        let under = below(world, normalize(vec3f(n.x * 0.6, -1., n.z * 0.6)));
        around = mix(around, under, (0.5 - 0.5 * n.y) * 0.85);
    }
    var c = matte * (s.sunlight.rgb * sun * max(dot(n, s.sun.xyz), 0.) + around * open * 0.95 + lamplight(in.near, n));
    // Grooves and holes see less of the sky.
    let sees = open * clamp(1. + plate.tone * 1.6, 0.25, 1.);
    c += mirrors_all * surroundings(reflect(d, n), rough, world, close) * sees;
    c += s.sunlight.rgb * sun * facets(n, v, s.sun.xyz, max(rough, 0.09), mirrors);
    for (var i = 0; i < i32(s.extra.y); i++) {
        let to = s.lamps[i * 2].xyz - in.near;
        let part = dot(to, to) / (s.lamps[i * 2].w * s.lamps[i * 2].w);
        if part >= 1. { continue; }
        c += s.lamps[i * 2 + 1].rgb * (1. - part) * (1. - part) / (1. + 60. * part) * facets(n, v, normalize(to), max(rough, 0.2), mirrors);
    }
    if glass {
        if far < 140. && in.mark.w > in.mark.z {
            let back = vec4f(-in.turn.xyz, in.turn.w);
            c += cabin(p, turned(back, d), turned(back, s.sun.xyz), sun, in.mark, in.mark.x > 0.15 * in.stretch.x) * vec3f(0.80, 0.78, 0.68) * (1. - mirrors_all);
        } else {
            c += vec3f(0.02, 0.026, 0.03) * s.dim.rgb;
        }
    }
    return vec4f(haze(c + glow, d, far), 1.);
}
