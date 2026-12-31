@vertex fn everywhere(@builtin(vertex_index) i: u32) -> Full { return whole(i, 0.); }

@fragment fn above(in: Full) -> @location(0) vec4f {
    let d = ray(in.uv);
    var c = sky(d);
    c += vec3f(60., 46., 30.) * smoothstep(0.99990, 0.99996, dot(d, SUN));
    // Thin clouds, far above.
    if d.y > 0.02 {
        let at = s.eye.xz + d.xz / d.y * 9000.;
        let a = puff(vec3f(at.x / 30000., at.y / 9000., 0.12));
        let b = puff(vec3f(at.x / 7000., at.y / 2600., 0.52));
        let veil = smoothstep(0.62, 1.05, a * 0.8 + b * 0.35) * smoothstep(0.02, 0.25, d.y);
        c = mix(c, vec3f(1.15, 1.02, 0.92) * (0.75 + 0.6 * pow(max(dot(d, SUN), 0.), 6.)), veil * 0.55);
    }
    return vec4f(c, 1.);
}
