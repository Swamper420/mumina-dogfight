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
}

fn turned(q: vec4f, v: vec3f) -> vec3f {
    return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v);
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
    out.normal = turned(thing.turn, turned(swung, corner.normal.xyz) / thing.stretch);
    out.material = i32(round(corner.at.w * 32767.));
    out.paint = thing.paint;
    out.state = thing.state;
    out.at = s.view * vec4f(out.near, 1.);
    return out;
}

@vertex fn shade(corner: Corner, thing: Thing) -> @builtin(position) vec4f {
    let hinge = corner.hinge.xyz * thing.stretch;
    let own = turned(swing(corner, thing.controls), corner.at.xyz * thing.stretch - hinge) + hinge;
    return s.shade * vec4f(turned(thing.turn, own) + thing.near, 1.);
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

fn grooves(p: vec2f, size: vec2f) -> f32 {
    let width = fwidth(p) * 0.8 + 0.012;
    let line = abs(fract(p / size) - 0.5) * size;
    let to_edge = size * 0.5 - line;
    let hit = 1. - smoothstep(vec2f(0.), width, to_edge);
    return max(hit.x, hit.y) * clamp(0.05 / max(width.x, width.y), 0., 1.);
}

@fragment fn skin(in: Skin, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let far = length(in.near);
    let d = in.near / far;
    var n = normalize(in.normal);
    if dot(n, d) > 0.15 { n = -n; }
    let p = in.own;
    let team = in.paint.rgb;
    let side = abs(normalize(in.own_normal));
    // Lines between panels, on the plane that faces this way most.
    var flat_p = p.xz;
    if side.x > side.y { flat_p = p.zy; }
    var line = grooves(flat_p + vec2f(0.4, 0.7), vec2f(1.9, 2.6));
    line = max(line, grooves(flat_p + vec2f(1.1, 0.2), vec2f(5.3, 0.9)) * 0.55);

    var color = vec3f(0.5);
    var rough = 0.42;
    var metal = 0.;
    var glow = vec3f(0.);
    var open = 1.;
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
            color *= 1. - line * 0.42;
            color *= 0.86 + 0.28 * puff(p / vec3f(6., 3., 1.7) + 0.3);
            rough = 0.36 + 0.2 * k;
            metal = 0.25;
        }
        case 1: {
            color = vec3f(0.17, 0.165, 0.16) * (0.7 + 0.3 * step(0.5, fract(p.z * 3.)));
            metal = 0.8;
            rough = 0.35;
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
        case 3: { color = vec3f(0.012, 0.014, 0.016); rough = 0.06; }
        case 4: { color = team; rough = 0.3; }
        case 5: { color = vec3f(0.33, 0.36, 0.39) * (1. - line * 0.25); rough = 0.6; }
        case 6: { color = vec3f(0.13, 0.135, 0.14) * (0.85 + 0.3 * puff(p / 23.)); rough = 0.8; }
        case 7: { color = vec3f(0.75); rough = 0.6; }
        case 8: { color = vec3f(0.16, 0.17, 0.18); rough = 0.6; }
        case 9: { color = vec3f(0.24, 0.035, 0.03); rough = 0.6; }
        case 10: { color = vec3f(0.62, 0.45, 0.10); rough = 0.6; }
        case 11: {
            // Houses with windows.
            let wall = select(p.xy, p.zy, side.x > side.z);
            let pane = fract(wall / vec2f(3.4, 3.3));
            let window = step(0.22, pane.x) * step(pane.x, 0.78) * step(0.3, pane.y) * step(pane.y, 0.8) * step(side.y, 0.5);
            let soft = 1. - smoothstep(0.5, 1.6, length(fwidth(wall)));
            color = mix(in.paint.rgb, vec3f(0.05, 0.06, 0.08), window * mix(0.45, 1., soft) * 0.9);
            rough = mix(0.8, 0.12, window * soft);
            let on = step(0.80, hash2(floor(wall / vec2f(3.4, 3.3)) + in.state.w).x);
            glow = vec3f(1.6, 0.95, 0.42) * window * on * soft * 0.8;
        }
        case 12: { color = in.paint.rgb; rough = 0.45; metal = 0.3; }
        default: { color = in.paint.rgb; rough = 0.9; glow = in.paint.rgb * in.state.x; }
    }
    // Soot and bare metal where it was hit.
    let wound = smoothstep(1.02 - in.state.y * 0.42, 1.30 - in.state.y * 0.42, puff(p / 6.3 + in.state.w) * 0.8 + puff(p / 1.7) * 0.28 + 0.14) * 0.85;
    color = mix(color, vec3f(0.015), wound * step(0.01, in.state.y));

    let world = in.near + s.eye.xyz;
    var sun = shadow(in.near, n) * cloud_shadow(world);
    if world.y < 1200. && max(abs(world.x), abs(world.z)) < LAND * 0.49 {
        let lit = textureSampleLevel(daylight, once, on_land(world.xz), 0.).r;
        sun *= mix(1., lit, smoothstep(320., 60., world.y - land_height(world.xz)));
    }
    let facing = max(dot(n, -d), 0.02);
    let shine = mix(vec3f(0.04), color, metal);
    let edge = shine + (max(vec3f(1. - rough), shine) - shine) * pow(1. - facing, 5.);
    let mirror = reflect(d, n);
    var around = sky(normalize(vec3f(mirror.x, abs(mirror.y) * 0.9 + 0.02, mirror.z)));
    around = mix(around * mix(0.35, 1., smoothstep(-0.35, 0.1, mirror.y)), sky_ambient(mirror), rough * rough);
    var c = color * (1. - metal * 0.7) * (SUNLIGHT * sun * max(dot(n, SUN), 0.) + sky_ambient(n) * open * 0.95 + lamplight(in.near, n));
    c += edge * around * open;
    c += SUNLIGHT * (edge + 0.02) * min(glint(n, -d, rough), 40.) * sun * max(dot(n, SUN), 0.);
    if in.material == 3 { c += vec3f(0.02, 0.026, 0.03); }
    return vec4f(haze(c + glow, d, far), 1.);
}
