// Shade from other trees and houses. Starts outside of the own crown.
fn neighbours(near: vec3f, n: vec3f) -> f32 {
    let q = s.wide * vec4f(near + n * 1.2 + s.sun.xyz * 4.5, 1.);
    if max(abs(q.x), abs(q.y)) > 0.97 || q.z >= 1. { return 1.; }
    return mix(0.25, 1., textureSampleCompareLevel(wide_shadows, compares, q.xy * vec2f(0.5, -0.5) + 0.5, q.z));
}

struct Tree {
    @builtin(position) at: vec4f,
    @location(0) color: vec3f,
    @location(1) near: vec3f,
    @location(2) own: vec3f,                      // where on the tree, for needles and bark
    @location(3) @interpolate(flat) kind: vec4f,  // sort, 1 for bark, how near, burnt
}

const SIDE = 13.;
const SPRUCE = 0;
const PINE = 1;
const BIRCH = 2;

// Skirts of branches on top of each other: how many there are, and corners around each.
const TIERS = array<u32, 3>(6u, 3u, 1u);
const SIDES = array<u32, 3>(8u, 5u, 5u);

// Each skirt from the lowest at 0 to the highest at 1: where it starts, how wide and how tall it is.
fn skirt(sort: i32, f: f32) -> vec3f {
    switch sort {
        case SPRUCE: { return vec3f(mix(1.1, 10.4, f), mix(3.1, 0.75, f), mix(4.6, 3.4, f)); }
        case PINE: { return vec3f(mix(6.6, 10.8, f), 2.9 * sqrt(1. - 0.72 * f * f) * (0.78 + 0.5 * f * (1. - f)), 2.5); }
        default: { return vec3f(mix(4.4, 9.6, f), 2.9 * sqrt(1. - 0.80 * pow(1.55 * f - 0.55, 2.)), mix(3.2, 1.5, f)); }
    }
}

// A cone for each tree, as the sun sees it.
@vertex fn shade(@builtin(vertex_index) all: u32, @location(0) block: vec4f) -> @builtin(position) vec4f {
    let i = all / 12u;
    let v = all % 12u;
    let cell = block.xy + vec2f(f32(i % 16u), f32(i / 16u));
    let r = hash2(cell);
    let q = hash2(cell + 71.3);
    let at = (cell + r) * SIDE;
    if textureSampleLevel(relief, once, on_land(at), 0.).a < q.x * 0.95 + 0.04 { return vec4f(0., 0., -1., 1.); }
    let sort = sort_of(cell, r, q);
    let wide = select(2.5, 2.9, sort == SPRUCE);
    let low = select(4.6, 1.3, sort == SPRUCE);
    let turn = f32(v / 3u + v % 3u) * 2. * PI / 4. + r.x * 6.;
    let p = select(vec3f(cos(turn) * wide, low, sin(turn) * wide), vec3f(0., 13.8, 0.), v % 3u == 2u);
    return s.wide * vec4f(vec3f(at.x, land_height(at), at.y) - s.eye.xyz + p * (0.7 + q.y * 0.9), 1.);
}

// Like stands with like, with a few strangers in between.
fn sort_of(cell: vec2f, r: vec2f, q: vec2f) -> i32 {
    let stand = hash2(floor(cell / 7. + r * 0.6) + 13.7).x * 0.75 + q.x * 0.25;
    return select(select(BIRCH, PINE, stand < 0.72), SPRUCE, stand < 0.46);
}

// Each instance is a block of 16 by 16 cells, which have a tree or not. The nearest blocks have
// trees of many skirts, those further away of three, and the far ones are a single cone.
@vertex fn grow(@builtin(vertex_index) all: u32, @location(0) block: vec4f) -> Tree {
    let level = u32(block.w + 0.5);
    let tiers = TIERS[level];
    let sides = SIDES[level];
    let leaves = tiers * sides * 3u;
    let corners = leaves + select(9u, 0u, level == 2u);
    let i = all / corners;
    let v = all % corners;
    let cell = block.xy + vec2f(f32(i % 16u), f32(i / 16u));
    let r = hash2(cell);
    let q = hash2(cell + 71.3);
    let at = (cell + r) * SIDE;
    let map = on_land(at);
    let wood = textureSampleLevel(relief, once, map, 0.).a;
    var out: Tree;
    let h = land_height(at);
    let near = vec3f(at.x, h, at.y) - s.eye.xyz;
    let far = length(near);
    // Where no tree grows there may be a bush, and on slopes a boulder.
    let empty = wood < q.x * 0.95 + 0.04;
    var small = 0;
    if empty && level < 2u && far < 420. {
        if wood > 0.03 { small = 1; }
        let slope = length(textureSampleLevel(relief, once, map, 0.).xy * 2. - 1.);
        if h > 4. && q.y < smoothstep(0.30, 0.75, slope) * 0.8 { small = 2; }
    }
    if (empty && small == 0) || far > s.quality.z || dot(near, s.forward.xyz) < -20. {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }
    let sort = select(sort_of(cell, r, q), BIRCH, small > 0);
    // Next to a crash only black poles are left.
    var burnt = 0.;
    for (var k = 0; k < 8; k++) {
        let mark = s.scorch[k];
        burnt = max(burnt, (1. - smoothstep(mark.z * 0.9, mark.z * 1.5 + 0.01, distance(near.xz, mark.xy))) * step(1., mark.z));
    }
    burnt = step(0.35 + q.x * 0.3, burnt);
    let grown = (0.7 + q.y * 0.9) * (1. - smoothstep(0.82, 1., far / s.quality.z));

    var p: vec3f;
    var n: vec3f;
    var inner = 1.;
    var tip = 0.;
    let bark = v >= leaves;
    if bark {
        // A pointed pole of three sides.
        let k = v - leaves;
        let turn = f32(k / 3u + k % 3u) * 2. * PI / 3. + r.y * 6.;
        let wide = select(0.24, 0.30, sort == PINE);
        p = select(vec3f(cos(turn) * wide, -0.6, sin(turn) * wide), vec3f(0., 11.2, 0.), k % 3u == 2u);
        let middle = (f32(k / 3u) + 0.5) * 2. * PI / 3. + r.y * 6.;
        n = vec3f(cos(middle), 0.1, sin(middle));
        inner = 0.8;
        tip = f32(k % 3u == 2u);
    } else {
        let tier = v / (sides * 3u);
        let side = (v % (sides * 3u)) / 3u;
        let corner = v % 3u;
        let f = select(f32(tier) / f32(max(tiers, 2u) - 1u), 0., level == 2u);
        var shape = skirt(sort, f);
        if small > 0 {
            // Three round skirts from the ground up, or a few rough ones.
            let k = min(f, 0.45);
            shape = vec3f(mix(0.1, 1.7, k * 2.), mix(1.75, 0.95, k * 2.), 1.5);
            if small == 2 { shape = vec3f(shape.x * 0.8, 2.6 - 2.6 * k, 1.3); }
        }
        if level == 2u {
            // One cone as large as the whole crown.
            shape = select(vec3f(shape.x, 2.9, 14.2 - shape.x), vec3f(1.6, 3.0, 12.2), sort == SPRUCE);
        }
        let around = f32(side) + f32(corner);
        // The same for both sides that meet there. Branches are of different lengths and hang.
        let ragged = hash2(vec2f(f32((side + corner) % sides) + f32(tier) * 9.1, r.x * 57.)) - 0.5;
        let turn = around * 2. * PI / f32(sides) + r.x * 6. + f32(tier) * 0.7;
        let wide = shape.y * (1. + ragged.x * select(0.55, 0., level == 2u)) * mix(1., 0.16, burnt);
        p = vec3f(cos(turn) * wide, shape.x + ragged.y * select(1.1, 0., level == 2u), sin(turn) * wide);
        if corner == 2u { p = vec3f(0., shape.x + shape.z, 0.); tip = 1.; }
        // The lowest leaves of the round ones close the crown from below.
        let under = tier == 0u && level != 2u && sort != SPRUCE;
        if under && corner == 2u { p.y = shape.x - select(1.0, 2.0, sort == BIRCH); tip = 0.; }
        let middle = (f32(side) + 0.5) * 2. * PI / f32(sides) + r.x * 6. + f32(tier) * 0.7;
        n = normalize(vec3f(cos(middle), select(select(0.8, 0.5, sort == SPRUCE), -0.5, under), sin(middle)));
        inner = mix(0.46, 1., tip) * (0.70 + 0.34 * f);
    }
    // Bushes and boulders have no trunk, and only so many skirts.
    if small > 0 && (bark || v / (sides * 3u) > 2u) {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }
    // The wind, and the directional jet wash of low-flying aircraft right above the treetops.
    var wash = 0.;
    var push = vec2f(0.);
    let world_tree = vec3f(at.x, h, at.y);
    for (var k = 0; k < 8; k++) {
        let st = s.stirs[k * 2];
        let vel = s.stirs[k * 2 + 1];
        if st.w <= 0. || vel.w == 0. { continue; }
        let dist = length(world_tree - st.xyz);
        let hit = smoothstep(140., 28., dist);
        if hit > 0. {
            wash = max(wash, hit);
            push += normalize(world_tree.xz - st.xz + vec2f(0.01)) * hit * 0.14;
        }
    }
    let sway = sin(s.eye.w * 1.3 + r.x * 9.) * 0.03 + sin(s.eye.w * 13. + r.y * 40.) * 0.045 * wash;
    let own = p;
    p = p * grown + vec3f((sway + push.x) * p.y, 0., (sway + push.y) * p.y);

    let lit = textureSampleLevel(daylight, once, map, 0.);
    let open = lit.r * deep_shadow(near + p, 1) * cloud_shadow(near + s.eye.xyz) * neighbours(near + p, n);
    let facing = dot(n, s.sun.xyz);
    // Thin leaves glow when the sun is behind them.
    let through = max(-facing, 0.) * select(0.10, 0.34, sort == BIRCH);
    let sun = open * (max(facing, 0.) * 0.85 + 0.10 + through);
    var tint: vec3f;
    switch sort {
        case SPRUCE: { tint = mix(vec3f(0.018, 0.052, 0.024), vec3f(0.045, 0.086, 0.030), q.y * r.y); }
        case PINE: { tint = mix(vec3f(0.038, 0.078, 0.030), vec3f(0.076, 0.112, 0.038), r.y); }
        default: { tint = mix(vec3f(0.078, 0.125, 0.022), vec3f(0.155, 0.162, 0.032), r.y); }
    }
    if small == 1 { tint = mix(vec3f(0.055, 0.075, 0.022), vec3f(0.105, 0.110, 0.034), r.y); }
    if small == 2 { tint = mix(vec3f(0.19, 0.185, 0.175), vec3f(0.30, 0.285, 0.265), r.y); }
    if winter() && small != 2 {
        // Birches have only twigs left.
        if sort == BIRCH { tint = vec3f(0.115, 0.095, 0.085); }
        let frost = mix(0.24, select(0.62, 0.42, level == 2u), tip) * (0.6 + r.y * 0.6);
        tint = mix(tint, vec3f(0.70, 0.79, 0.86), frost);
    }
    if bark {
        switch sort {
            case SPRUCE: { tint = vec3f(0.060, 0.042, 0.030); }
            case PINE: { tint = mix(vec3f(0.085, 0.060, 0.045), vec3f(0.27, 0.115, 0.045), tip); }
            default: { tint = vec3f(0.33, 0.32, 0.30); }
        }
    }
    tint = mix(tint, vec3f(0.008, 0.0075, 0.007), burnt);
    out.near = near + p;
    out.own = own + vec3f(r.x * 31., 0., r.y * 31.);
    out.kind = vec4f(f32(sort), f32(u32(bark)), smoothstep(520., 90., far), burnt);
    out.color = tint * (s.sunlight.rgb * sun + sky_ambient(n) * lit.g) * inner * 1.25;
    out.at = s.view * vec4f(out.near, 1.);
    return out;
}

@fragment fn leaves(in: Tree) -> @location(0) vec4f {
    let far = length(in.near);
    var c = in.color;
    if in.kind.z > 0.01 {
        var spots = 1.;
        if in.kind.y > 0.5 {
            // Black bands on birches, scales on the others.
            let band = puff(vec3f(in.own.x * 0.02, in.own.y * 0.16, in.own.z * 0.02));
            spots = select(0.7 + 0.6 * band, mix(0.12, 1.1, smoothstep(0.36, 0.46, band)), in.kind.x > 1.5);
        } else {
            // Clumps of needles or leaves with dark gaps between them.
            let fine = puff(in.own * 0.19) * 0.6 + puff(in.own.zxy * 0.47) * 0.4;
            spots = mix(0.30, 1.62, smoothstep(0.30, 0.66, fine));
        }
        c *= mix(1., spots, in.kind.z * (1. - in.kind.w * 0.5));
    }
    return vec4f(haze(c, in.near / far, far), 1.);
}
