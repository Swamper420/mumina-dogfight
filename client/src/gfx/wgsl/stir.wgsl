// The air near the ground moves: pressure pushes it, it carries itself along, and mist goes with it.
// All in one pass, after Guay, Colin and Egli, "Simple and Fast Fluids".

@vertex fn everywhere(@builtin(vertex_index) i: u32) -> Full { return whole(i, 0.); }

// The air in a square, as it was. Calm outside of what we know.
fn was(q: vec2i) -> vec4f {
    if min(q.x, q.y) < 0 || max(q.x, q.y) >= i32(CELLS) { return CALM; }
    return textureLoad(flow, q, 0);
}

@fragment fn stir(in: Full) -> @location(0) vec4f {
    let cell = s.drift.z;
    let step_ = s.shift.z;
    let q = vec2i(in.at.xy) + vec2i(s.shift.xy);
    if min(q.x, q.y) < 0 || max(q.x, q.y) >= i32(CELLS) { return CALM; }
    let c = was(q);
    let l = was(q - vec2i(1, 0));
    let r = was(q + vec2i(1, 0));
    let u = was(q - vec2i(0, 1));
    let d = was(q + vec2i(0, 1));
    let dx = (r - l) * 0.5 / cell;
    let dz = (d - u) * 0.5 / cell;
    let spreads = dx.x + dz.y;
    let round_ = l + r + u + d - 4. * c;

    // Air is carried along from where it was.
    let uv = (vec2f(q) + 0.5 - c.xy * step_ / cell) / CELLS;
    var now = textureSampleLevel(flow, once, uv, 0.);
    now.z = c.z - step_ * (dot(vec2f(dx.z, dz.z), c.xy) + c.z * spreads) + round_.z * 0.06;
    now.z = clamp(1. + (now.z - 1.) * 0.995, 0.5, 2.);
    // It moves from high to low pressure, as quickly as these squares and steps allow.
    let stiff = 0.03 * cell * cell / (step_ * step_);
    now.x += round_.x * 0.015 - stiff * dx.z * step_;
    now.y += round_.y * 0.015 - stiff * dz.z * step_;
    // Mist gets thinner where air spreads, and more of it forms slowly.
    now.w *= clamp(1. - spreads * step_, 0.7, 1.4);
    now.w += (1. - now.w) * step_ / 40.;

    let here = s.drift.xy + (floor(in.at.xy) + 0.5) * cell;
    let top = pool(here).x;
    for (var i = 0; i < 8; i++) {
        let a = s.stirs[i * 2];
        let b = s.stirs[i * 2 + 1];
        if b.z == 0. { continue; }
        // Less and less reaches down from high above.
        let room = max(a.y - max(top, 0.), 0.);
        let wide = a.w + room * 0.3;
        let force = b.z * exp(-room / 32.);
        // From where it was at the last step to where it is.
        let trail = -b.xy * step_ * 1.15;
        let off = here - a.xz;
        let part = clamp(dot(off, trail) / max(dot(trail, trail), 1e-3), 0., 1.);
        let aside = off - trail * part;
        let far = length(aside);
        let near = exp(-far * far / (wide * wide));
        let out_ = aside / max(far, 0.5) * min(far / wide, 1.) * 2.;
        if force > 0. {
            // The wings press air down, which then has to go to both sides, and drag some along.
            now.x += (out_.x * 13. + b.x * 0.022) * near * force;
            now.y += (out_.y * 13. + b.y * 0.022) * near * force;
            now.w *= 1. - min(near * force * 0.7, 0.95);
        } else {
            now.x -= out_.x * 5. * near * force;
            now.y -= out_.y * 5. * near * force;
            now.w *= 1. + max(near * force * 0.30, -0.9);
        }
    }
    // Air that moves breaks up into eddies smaller than these squares show.
    let speed = length(now.xy);
    if speed > 0.2 {
        let at = vec3f((here - WIND * s.eye.w) / 175., s.eye.w * 0.03);
        let eddy = vec2f(puff(at), puff(at.yxz + 0.43)) - 0.5;
        let turned = vec2f(-now.y, now.x) * eddy.x + now.xy * eddy.y * 0.5;
        now.x += turned.x * step_ * 5.;
        now.y += turned.y * step_ * 5.;
    }
    let slower = exp(-step_ / 7.) * min(1., 45. / max(speed, 1.));
    return vec4f(now.xy * slower, now.z, clamp(now.w, 0., 2.2));
}
