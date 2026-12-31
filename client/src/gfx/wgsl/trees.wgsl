struct Tree {
    @builtin(position) at: vec4f,
    @location(0) color: vec3f,
    @location(1) near: vec3f,
}

const SIDE = 13.;

// Each instance is a block of 16 by 16 cells, which have a tree or not. Trees in far blocks are
// made of one cone, the others of three.
@vertex fn grow(@builtin(vertex_index) all: u32, @location(0) block: vec4f) -> Tree {
    let simple = block.w > 0.5;
    let corners = select(45u, 15u, simple);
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
    if wood < q.x * 0.95 + 0.04 || far > s.quality.z || dot(near, s.forward.xyz) < -20. {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }
    let grown = (0.7 + q.y * 0.9) * (1. - smoothstep(0.82, 1., far / s.quality.z));
    // Three cones on top of each other, of five sides each.
    let cone = v / 15u;
    let side = (v % 15u) / 3u;
    let corner = v % 3u;
    let low = f32(cone) * 3.4 + 1.3;
    let wide = 3.1 - f32(cone) * 0.8;
    let turn = (f32(side) + f32(corner)) * 2. * PI / 5. + r.x * 6.;
    var p = vec3f(cos(turn) * wide, low, sin(turn) * wide);
    if corner == 2u { p = vec3f(0., select(low + 5.6 - f32(cone) * 0.3, 12.6, simple), 0.); }
    let lean = sin(s.eye.w * 1.3 + r.x * 9.) * 0.03 * p.y;
    p = p * grown + vec3f(lean, 0., lean);
    let middle_turn = (f32(side) + 0.5) * 2. * PI / 5. + r.x * 6.;
    let n = normalize(vec3f(cos(middle_turn), 0.55, sin(middle_turn)));
    let lit = textureSampleLevel(daylight, once, map, 0.);
    let sun = lit.r * deep_shadow(near + p, 1) * cloud_shadow(near + s.eye.xyz) * (max(dot(n, s.sun.xyz), 0.) * 0.85 + 0.10);
    let inner = select(0.45, 1., corner == 2u) * (0.75 + 0.18 * f32(cone));
    var tint = mix(vec3f(0.030, 0.062, 0.022), vec3f(0.075, 0.095, 0.022), q.y * r.y);
    if winter() {
        let frost = select(0.09, 0.60, corner == 2u) * (0.6 + r.y * 0.6);
        tint = mix(tint, vec3f(0.70, 0.79, 0.86), frost);
    }
    out.near = near + p;
    out.color = tint * (s.sunlight.rgb * sun + sky_ambient(n) * lit.g) * inner * 1.25;
    out.at = s.view * vec4f(out.near, 1.);
    return out;
}

@fragment fn leaves(in: Tree) -> @location(0) vec4f {
    let far = length(in.near);
    return vec4f(haze(in.color, in.near / far, far), 1.);
}
