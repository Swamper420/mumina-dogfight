@vertex fn everywhere(@builtin(vertex_index) i: u32) -> Full { return whole(i, 0.); }

// Larger than the real one, as in films.
fn moon(d: vec3f) -> vec3f {
    let right = normalize(cross(s.sun.xyz, vec3f(0., 1., 0.)));
    let p = vec2f(dot(d, right), dot(d, cross(right, s.sun.xyz))) / 0.021;
    let r2 = dot(p, p);
    if r2 >= 1. || dot(d, s.sun.xyz) < 0. { return vec3f(0.); }
    let seas = smoothstep(0.40, 0.64, puff(vec3f(p * 0.17 + 0.3, 0.4)) * 0.75 + puff(vec3f(p * 0.55, 0.8)) * 0.25);
    return vec3f(2.9, 3.05, 3.3) * (1. - 0.55 * seas) * (0.55 + 0.45 * sqrt(1. - r2)) * smoothstep(1., 0.94, r2);
}

fn stars(d: vec3f) -> vec3f {
    if d.y < 0.01 { return vec3f(0.); }
    let p = d.xz / (1. + d.y) * 150.;
    let cell = floor(p);
    let r = hash2(cell + 13.);
    let q = hash2(cell + 87.);
    // Never smaller than a pixel, or they flicker.
    let size = max(0.045, s.lens.w * 95.);
    let there = smoothstep(1., 0.2, length(p - cell - 0.2 - r * 0.6) / size) * step(0.55, q.x);
    let blinks = 0.75 + 0.25 * sin(s.eye.w * (3. + r.x * 5.) + r.y * 40.);
    let bright = 0.05 + 1.5 * pow(q.y, 7.);
    let band = exp(-pow(dot(d, normalize(vec3f(0.55, 0.35, 0.75))) * 4.2, 2.));
    let milk = band * smoothstep(0.35, 0.8, puff(vec3f(p / 90., 0.3)) * 0.6 + puff(vec3f(p / 23., 0.7)) * 0.4);
    let tint = mix(vec3f(1.1, 0.85, 0.7), vec3f(0.75, 0.9, 1.25), r.x);
    return (tint * there * bright * blinks + vec3f(0.030, 0.036, 0.058) * milk) * smoothstep(0.01, 0.16, d.y);
}

// Layered northern lights curtains for Nordic nights (Aavasaksa sits on the Arctic Circle).
fn aurora(d: vec3f) -> vec3f {
    if d.y < 0.04 || s.zenith.w < 0.5 || s.quality.x < 20. { return vec3f(0.); }
    let north = smoothstep(-0.35, 0.55, -d.z) * smoothstep(0.04, 0.24, d.y) * (1. - smoothstep(0.55, 0.92, d.y));
    if north <= 0.001 { return vec3f(0.); }
    let t = s.eye.w * 0.018;
    var glow = vec3f(0.);
    for (var k = 0; k < 3; k++) {
        let fk = f32(k);
        let h = 11000. + fk * 4200.;
        let p = d.xz / max(d.y, 0.08) * h;
        let drift = puff(vec3f(p.x / 36000. + t * (0.4 + fk * 0.15), p.y / 36000. - t * 0.2, 0.25 + fk * 0.29));
        let wave = sin(p.x / 18000. + drift * 5.2 + fk * 1.9) * 9000.;
        let band = exp(-pow((p.y + 18000. + fk * 7500. + wave) / 5200., 2.));
        let rays = smoothstep(0.32, 0.78, puff(vec3f(p.x / 6800., p.y / 22000. + t * 0.7, 0.6 + fk * 0.17)));
        let shade = mix(vec3f(0.08, 0.95, 0.52), vec3f(0.45, 0.22, 0.92), smoothstep(0.18, 0.52, d.y + fk * 0.08));
        glow += shade * band * (0.35 + 0.65 * rays) * (1. - fk * 0.24);
    }
    let strength = select(0.16, 0.42, valley());
    return glow * north * s.zenith.w * strength;
}

@fragment fn above(in: Full) -> @location(0) vec4f {
    let d = ray(in.uv);
    var c = sky(d);
    if s.sun.w < 0.5 {
        c += s.sunlight.rgb * 13.8 * smoothstep(0.99990, 0.99996, dot(d, s.sun.xyz)) * (1. - s.rim.w);
    } else {
        c += moon(d) * smoothstep(0.05, 0.5, s.zenith.w);
    }
    let star_vis = max(s.zenith.w, smoothstep(3600., 6000., s.eye.y) * 0.42 * smoothstep(0.15, 0.65, d.y));
    if star_vis > 0. { c += stars(d) * star_vis; }
    c += aurora(d);
    // Thin clouds, far above.
    if d.y > 0.02 {
        let at = s.eye.xz + d.xz / d.y * 9000.;
        let a = puff(vec3f(at.x / 30000., at.y / 9000., 0.12));
        let b = puff(vec3f(at.x / 7000., at.y / 2600., 0.52));
        let veil = smoothstep(0.62, 1.05, a * 0.8 + b * 0.35) * smoothstep(0.02, 0.25, d.y);
        c = mix(c, weathered(vec3f(1.15, 1.02, 0.92)) * (0.75 + 0.6 * pow(max(dot(d, s.sun.xyz), 0.), 6.)), veil * 0.55);
    }
    return vec4f(c, 1.);
}
