struct Sea { @builtin(position) at: vec4f }

// Four triangles from right under the eye to the horizon, which is infinitely far away.
@vertex fn plain(@builtin(vertex_index) i: u32) -> Sea {
    let corner = i % 3u;
    if corner == 0u { return Sea(s.view * vec4f(0., -max(s.eye.y, 0.3), 0., 1.)); }
    let turn = f32(i / 3u + corner - 1u) * PI * 0.5;
    return Sea(s.view * vec4f(cos(turn), 0., sin(turn), 0.));
}

@fragment fn sea(in: Sea) -> @location(0) vec4f {
    return vec4f(water(ray(in.at.xy / s.size.xy)), 1.);
}
