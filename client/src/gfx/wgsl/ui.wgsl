// Size, how badly the screens are disturbed, and a number that changes.
struct Page { size: vec4f }
@group(0) @binding(0) var<uniform> page: Page;
@group(0) @binding(1) var letters: texture_2d<f32>;
@group(0) @binding(2) var once: sampler;

struct Ink {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) more: vec2f,
}

@vertex fn put(@location(0) place: vec2f, @location(1) uv: vec2f, @location(2) color: vec4f, @location(3) more: vec2f) -> Ink {
    var at = place;
    if page.size.z > 0. {
        // Rows of the picture jump to the side.
        let row = fract(sin(floor(at.y / 23.) * 12.9898 + page.size.w * 78.233) * 43758.5453);
        at.x += (row - 0.5) * step(0.55, fract(row * 7.7)) * page.size.z * 90.;
    }
    let p = at / page.size.xy * vec2f(2., -2.) + vec2f(-1., 1.);
    // Colours are given as on the screen.
    return Ink(vec4f(p, 0., 1.), uv, vec4f(pow(color.rgb, vec3f(2.2)), color.a), more);
}

@fragment fn ink(in: Ink) -> @location(0) vec4f {
    var a = in.color.a;
    if in.more.x > 1.5 {
        // A line: distance from its middle and half its width, with crisp AA edge + subtle collimated glow.
        let dist = abs(in.uv.x) - in.uv.y;
        a *= clamp(0.5 - dist, 0., 1.);
        let halo = clamp(1. - max(dist, 0.) * 0.45, 0., 1.) * in.color.a * 0.16;
        return vec4f(in.color.rgb * (a + halo * 0.5), max(a, halo));
    } else if in.more.x > 0.5 {
        // A letter: `more.y` pixels on the screen for one of the atlas.
        let letter = textureSampleLevel(letters, once, in.uv / vec2f(textureDimensions(letters)), 0.).r;
        let far = (letter - 0.502) * 10.08 * in.more.y;
        a *= clamp(far + 0.5, 0., 1.);
        // A dark rim keeps it readable over snow.
        let rim = clamp(far + 0.5 + min(1.6, 2.6 * in.more.y), 0., 1.) * in.color.a * 0.55;
        let all = a + rim * (1. - a);
        return vec4f(in.color.rgb * a, all);
    }
    return vec4f(in.color.rgb * a, a);
}
