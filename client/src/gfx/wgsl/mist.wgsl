// What everything that has to do with mist looks things up in, see mist.rs.
@group(1) @binding(1) var flow: texture_2d<f32>;   // air around the eye: speed, pressure, mist
@group(1) @binding(2) var pools: texture_2d<f32>;  // where cold air lies

const CELLS = 512.;
const CALM = vec4f(0., 0., 1., 1.);
const WIND = vec2f(4., 2.);
const ASKEW = mat3x3f(0.7446, 0.5196, 0.4190, -0.5773, 0.8165, 0.0135, -0.3351, -0.2519, 0.9079);

// How high the mist reaches here, and how much there is.
fn pool(p: vec2f) -> vec2f {
    let c = textureSampleLevel(pools, once, p / s.field.w + 0.5, 0.);
    return vec2f((c.r * 65280. + c.g * 255.) / 20. - 200. + s.mist.y, c.b);
}

// What planes did to it.
fn stirred(p: vec2f) -> vec4f {
    let uv = (p - s.drift.xy) / (s.drift.z * CELLS);
    let edge = max(abs(uv.x - 0.5), abs(uv.y - 0.5));
    if edge > 0.495 { return CALM; }
    return mix(textureSampleLevel(flow, once, uv, 0.), CALM, smoothstep(0.42, 0.495, edge));
}

struct Bit {
    thick: f32,   // from 0 to 1 and a little more
    under: f32,   // metres below the top
}

fn mist_at(p: vec3f, fine: bool) -> Bit {
    let bed = pool(p.xz);
    if bed.y < 0.01 || p.y > bed.x + 34. { return Bit(0., 0.); }
    let stir = stirred(p.xz);
    // Billows drift with the wind, and with the wakes of planes.
    let t = s.eye.w;
    // Cut askew through the volume of noise, or it would repeat itself in rows.
    let q = ASKEW * (vec3f(p.x - WIND.x * t, p.y * 1.7 - t * 0.5, p.z - WIND.y * t) - vec3f(stir.x, 0., stir.y) * 1.6);
    // And bent by larger waves, which hides the rest.
    let bent = puff(q / 3100.) * 1.7;
    let big = puff(q / 610. + vec3f(bent, bent * 0.7, -bent)) - 0.5;
    var small_ = 0.;
    if fine { small_ = puff(q / 137. + 0.37) - 0.5 + (puff(q / 43.) - 0.5) * 0.45; }
    let top = bed.x + big * 60. * s.mist.z + (stir.w - 1.) * 10.;
    let under = top - p.y;
    let body = smoothstep(-2., 26., under + small_ * 30.);
    let holes = mix(1., smoothstep(-0.16, 0.10, big + small_ * 0.35), s.mist.z);
    return Bit(body * holes * bed.y * max(stir.w, 0.), max(under, 0.));
}

// How much light gets through the mist from something this near. Rough, for smoke and flares.
fn clear_view(near: vec3f) -> f32 {
    if s.mist.x <= 0. || min(s.eye.y, s.eye.y + near.y) > s.drift.w { return 1.; }
    var sum = 0.;
    for (var i = 0; i < 4; i++) {
        let p = s.eye.xyz + near * (f32(i) + 0.5) * 0.25;
        let bed = pool(p.xz);
        sum += bed.y * smoothstep(-2., 26., bed.x - p.y);
    }
    return exp(-sum * 0.25 * length(near) * s.mist.x * 0.75);
}
