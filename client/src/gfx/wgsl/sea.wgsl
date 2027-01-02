struct Sea {
    @builtin(position) at: vec4f,
    @location(0) near: vec3f,
}

// 3D Gerstner wave displacement on concentric ocean mesh around the eye.
fn gerstner(p: vec2f, t: f32, storm: f32) -> vec3f {
    let amp = (0.38 + 1.25 * storm);
    let d1 = vec2f(0.82, 0.57);
    let d2 = vec2f(-0.45, 0.89);
    let d3 = vec2f(0.28, -0.96);
    let p1 = dot(p, d1) * 0.055 + t * 1.65;
    let p2 = dot(p, d2) * 0.095 + t * 2.25;
    let p3 = dot(p, d3) * 0.165 + t * 2.95;
    let h = (sin(p1) * 0.55 + sin(p2) * 0.30 + sin(p3) * 0.15) * amp;
    let horiz = (d1 * cos(p1) * 0.32 + d2 * cos(p2) * 0.18 + d3 * cos(p3) * 0.08) * amp;
    return vec3f(horiz.x, h, horiz.y);
}

// Concentric radial ocean grid (grid.x = ring 0..1, grid.y = angle 0..1) reaching 38 km to horizon.
@vertex fn plain(@location(0) grid: vec2f) -> Sea {
    let r = pow(grid.x, 3.2) * 38000.;
    let a = grid.y * 2. * PI;
    let world_xz = s.eye.xz + vec2f(cos(a), sin(a)) * r;
    let near_fade = 1. - smoothstep(1400., 6500., r);
    let disp = gerstner(world_xz, s.eye.w, s.rim.w) * near_fade;
    let near = vec3f(world_xz.x + disp.x - s.eye.x, disp.y - s.eye.y, world_xz.y + disp.z - s.eye.z);
    return Sea(s.view * vec4f(near, 1.), near);
}

@fragment fn sea(in: Sea) -> @location(0) vec4f {
    return vec4f(water(normalize(in.near)), 1.);
}
