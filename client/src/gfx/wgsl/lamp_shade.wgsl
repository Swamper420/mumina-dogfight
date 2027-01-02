// Depth-only pass for omnidirectional point-light (lamp) shadow map faces.
// Each face of a shadow-casting lamp renders into one tile of `lamp_shadows`.

@group(0) @binding(0) var<uniform> face: mat4x4f;

const PI = 3.14159265;

struct Thing {
    @location(3) near: vec3f,
    @location(4) turn: vec4f,
    @location(5) stretch: vec3f,
    @location(6) paint: vec4f,
    @location(7) state: vec4f,
    @location(8) controls: vec4f,
}

struct Corner {
    @location(0) at: vec4f,
    @location(1) normal: vec4f,
    @location(9) hinge: vec4f,
    @location(10) axis: vec4f,
    @location(11) moves: vec4f,
}

fn turned(q: vec4f, v: vec3f) -> vec3f {
    return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

fn swing(corner: Corner, controls: vec4f, heat: f32) -> vec4f {
    let has_axis = dot(corner.axis.xyz, corner.axis.xyz) > 0.25;
    let ctrl_deg = dot(corner.moves * 127., controls);
    let multi = step(0.001, abs(corner.moves.x)) + step(0.001, abs(corner.moves.y))
              + step(0.001, abs(corner.moves.z)) + step(0.001, abs(corner.moves.w));
    let safe_ctrl = select(ctrl_deg, clamp(ctrl_deg, -24., 24.), multi > 1.5);
    let nozzle_open = clamp((heat - 0.12) / 0.88, 0., 1.) * 2. - 1.;
    let nozzle_deg = select(0., corner.hinge.w * 127. * nozzle_open, has_axis && abs(corner.hinge.w) > 0.0001);
    let angle = select(0., safe_ctrl + nozzle_deg, has_axis) * PI / 360.;
    return vec4f(normalize(corner.axis.xyz + vec3f(0., 1e-9, 0.)) * sin(angle), cos(angle));
}

@vertex fn shade_lamp(corner: Corner, thing: Thing) -> @builtin(position) vec4f {
    let hinge = corner.hinge.xyz * thing.stretch;
    let own = turned(swing(corner, thing.controls, thing.state.x), corner.at.xyz * thing.stretch - hinge) + hinge;
    return face * vec4f(turned(thing.turn, own) + thing.near, 1.);
}
