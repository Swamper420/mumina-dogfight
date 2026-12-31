struct Thing {
    @location(3) near: vec3f,
    @location(4) turn: vec4f,
    @location(5) stretch: vec3f,
    @location(6) paint: vec4f,   // colour of the team, and how much of it
    @location(7) state: vec4f,   // heat of the nozzles, damage, kind of camouflage, seed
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

// The world as a rough or smooth mirror shows it.
fn surroundings(m: vec3f, rough: f32, world: vec3f) -> vec3f {
    let high = normalize(vec3f(m.x, max(m.y, 0.) + 0.02, m.z));
    var up = sky(high);
    if rough < 0.4 && m.y > 0.02 {
        let over = world.xz + m.xz / max(m.y, 0.08) * 2000.;
        let there = cloud_cover(over) * smoothstep(0.03, 0.25, m.y) * step(world.y, CLOUD_LOW);
        up = mix(up, weathered(vec3f(1.05, 0.98, 0.92)), there * 0.6 * (1. - rough * 2.5));
    }
    let below = mix(vec3f(0.035, 0.085, 0.125) * s.dim.rgb, sky(vec3f(high.x, 0.03, high.z)) * 0.5, smoothstep(-0.5, 0., m.y));
    let soft = 0.03 + rough * 0.8;
    return mix(mix(below, up, smoothstep(-soft, soft, m.y)), sky_ambient(m), rough * rough * 0.8);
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
            switch i32(in.state.z) {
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
        }
        case 2: {
            color = vec3f(0.02);
            rough = 0.7;
            open = 0.6;
            // Embers when idle, white with the afterburner.
            glow = mix(vec3f(1.0, 0.13, 0.02), vec3f(9., 4.2, 1.6), in.state.x) * in.state.x * smoothstep(0.35, 1., in.own_normal.z) * step(3., p.z);
        }
        case 3: { color = vec3f(0.012, 0.014, 0.016); rough = 0.05; }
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
    if winter() && (in.material == 11 || in.material == 13) {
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

    let world = in.near + s.eye.xyz;
    var sun = shadow(in.near, n) * cloud_shadow(world);
    // Ships and houses stand in each other's shadow, and in their own.
    if (in.material >= 5 && in.material <= 11 && in.material != 7) || in.material == 13 { sun *= wide_shadow(in.near, n); }
    if world.y < 1200. && max(abs(world.x), abs(world.z)) < s.field.w * 0.49 {
        let lit = textureSampleLevel(daylight, once, on_land(world.xz), 0.).r;
        sun *= mix(1., lit, smoothstep(320., 60., world.y - land_height(world.xz)));
    }
    let v = -d;
    let nv = max(dot(n, v), 0.02);
    var mirrors = mix(vec3f(0.04), color, metal);
    // A breath of gold on the canopy.
    if in.material == 3 { mirrors = vec3f(0.11, 0.092, 0.055); }
    let mirrors_all = mirrored(mirrors, rough, nv);
    // What is mirrored doesn't get into the paint.
    let matte = color * (1. - metal) * (1. - mirrors_all);
    var c = matte * (s.sunlight.rgb * sun * max(dot(n, s.sun.xyz), 0.) + sky_ambient(n) * open * 0.95 + lamplight(in.near, n));
    // Grooves and holes see less of the sky.
    let sees = open * clamp(1. + plate.tone * 1.6, 0.25, 1.);
    c += mirrors_all * surroundings(reflect(d, n), rough, world) * sees;
    c += s.sunlight.rgb * sun * facets(n, v, s.sun.xyz, max(rough, 0.09), mirrors);
    for (var i = 0; i < i32(s.extra.y); i++) {
        let to = s.lamps[i * 2].xyz - in.near;
        let part = dot(to, to) / (s.lamps[i * 2].w * s.lamps[i * 2].w);
        if part >= 1. { continue; }
        c += s.lamps[i * 2 + 1].rgb * (1. - part) * (1. - part) / (1. + 60. * part) * facets(n, v, normalize(to), max(rough, 0.2), mirrors);
    }
    if in.material == 3 { c += vec3f(0.02, 0.026, 0.03) * s.dim.rgb; }
    return vec4f(haze(c + glow, d, far), 1.);
}
