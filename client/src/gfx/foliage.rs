//! One bough per channel in the last linear texture layer. Downsampling the
//! silhouettes gives coverage for the many subpixel needles in a flyby.
use super::assets::Picture;
use dogfight_rules::Random;
use glam::{Vec2, vec2};

const SIDE: usize = 1024;

struct Brush {
    pixels: Vec<u8>,
    channel: usize,
}

impl Brush {
    fn stroke(&mut self, a: Vec2, b: Vec2, radius: i32, tone: u8) {
        let steps = (b - a).abs().max_element().ceil().max(1.) as i32;
        let delta = (b - a) / steps as f32;
        for i in 0..=steps {
            let at = (a + i as f32 * delta).as_ivec2();
            for y in -radius..=radius {
                for x in -radius..=radius {
                    let (u, v) = ((at.x + x) as usize, (at.y + y) as usize);
                    if u >= SIDE || v >= SIDE || x * x + y * y > radius * radius {
                        continue;
                    }
                    self.pixels[(v * SIDE + u) * 4 + self.channel] = tone;
                }
            }
        }
    }
}

pub fn branches() -> Picture {
    let mut brush = Brush { pixels: vec![0; SIDE * SIDE * 4], channel: 0 };
    for kind in 0..4 {
        brush.channel = kind;
        let mut dice = Random(541 + kind.min(2) as u64);
        let mut stem = vec2(0., 512.);
        let count = [23, 19, 17, 17][kind];
        for i in 0..count {
            let f = (i + 1) as f32 / count as f32;
            let base = vec2(978. * f, 512. + (f * 7.).sin() * 23. + dice.both() * 8.);
            brush.stroke(stem, base, (9. - 6. * f) as i32, 174);
            stem = base;
            let hand = if i % 2 == 0 { 1. } else { -1. };
            let spread = (1. - f).sqrt() * (0.53 + 0.47 * dice.roll());
            let tip = base + vec2((1. - f) * (135. + 165. * dice.roll()), hand * 408. * spread);
            brush.stroke(base, tip, 4, 162);
            let light = dice.roll();
            for j in 0..12 {
                let t = (j as f32 + dice.roll()) / 12.;
                let start = base.lerp(tip, t);
                let side = if j % 2 == 0 { 1. } else { -1. };
                let length = (29. + dice.roll() * 58.) * (1. - 0.42 * t);
                let end = start + vec2(side * 0.68, hand * 0.62) * length;
                brush.stroke(start, end, 2, 188);
                for _ in 0..19 {
                    let p = start.lerp(end, dice.roll());
                    let angle = dice.both() * 2.2;
                    let dir = Vec2::from_angle(angle) * vec2(side, hand);
                    let tone = (94. + 72. * light + 89. * dice.roll()) as u8;
                    match kind {
                        0 => brush.stroke(p, p + dir * 21., 2, tone),
                        1 if t > 0.19 => brush.stroke(p, p + dir * 31., 2, tone),
                        2 => brush.stroke(p + dir * 12., p + dir * 23., 6, tone),
                        _ => (),
                    }
                }
            }
        }
    }
    Picture::new(SIDE as u32, brush.pixels)
}
