//! Lines, letters and boxes on the screen, in points: [`Page::scale`] turns them into pixels.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, vec2};

use super::text::{EM, Font, Fonts};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Ink {
    at: Vec2,
    uv: Vec2,
    color: [u8; 4],
    more: Vec2,
}

/// Red, green, blue and how solid, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

impl Color {
    pub const WHITE: Self = Self(0.93, 0.97, 1., 1.);
    pub const DIM: Self = Self(0.62, 0.72, 0.80, 0.9);
    pub const HUD: Self = Self(0.52, 1., 0.80, 0.95);
    pub const RED: Self = Self(1., 0.27, 0.20, 1.);
    pub const ORANGE: Self = Self(1., 0.62, 0.18, 1.);
    pub const BLUE: Self = Self(0.33, 0.72, 1., 1.);
    pub const GLASS: Self = Self(0.02, 0.05, 0.075, 0.62);

    pub fn fade(self, by: f32) -> Self {
        Self(self.0, self.1, self.2, self.3 * by.clamp(0., 1.))
    }

    fn bytes(self) -> [u8; 4] {
        [self.0, self.1, self.2, self.3].map(|v| (v.clamp(0., 1.) * 255.) as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Middle,
    Right,
}

pub struct Page {
    pub ink: Vec<Ink>,
    pub fonts: Fonts,
    /// Pixels in a point.
    pub scale: f32,
    /// In points.
    pub size: Vec2,
}

impl Page {
    pub fn new() -> Self {
        Self { ink: Vec::new(), fonts: Fonts::read(), scale: 1., size: vec2(1280., 720.) }
    }

    /// Start over for a screen this large, in pixels.
    pub fn clear(&mut self, pixels: Vec2, scale: f32) {
        self.ink.clear();
        self.scale = scale;
        self.size = pixels / scale;
    }

    fn corners(&mut self, at: [Vec2; 4], uv: [Vec2; 4], color: Color, more: Vec2) {
        let color = color.bytes();
        for i in [0, 1, 2, 2, 1, 3] {
            self.ink.push(Ink { at: at[i] * self.scale, uv: uv[i], color, more });
        }
    }

    /// Any four corners: two above, two below.
    pub fn shape(&mut self, at: [Vec2; 4], color: Color) {
        self.corners(at, [Vec2::ZERO; 4], color, Vec2::ZERO);
    }

    pub fn fill(&mut self, at: Vec2, size: Vec2, color: Color) {
        let end = at + size;
        self.shape([at, vec2(end.x, at.y), vec2(at.x, end.y), end], color);
    }

    /// A box with two corners cut off.
    pub fn panel(&mut self, at: Vec2, size: Vec2, color: Color) {
        let cut = 9_f32.min(size.min_element() / 4.);
        let end = at + size;
        let rows = [(at.y, cut, 0.), (at.y + cut, 0., 0.), (end.y - cut, 0., 0.), (end.y, 0., cut)];
        for pair in rows.windows(2) {
            let ((y0, l0, r0), (y1, l1, r1)) = (pair[0], pair[1]);
            let row = [vec2(at.x + l0, y0), vec2(end.x - r0, y0), vec2(at.x + l1, y1), vec2(end.x - r1, y1)];
            self.shape(row, color);
        }
    }

    pub fn frame(&mut self, at: Vec2, size: Vec2, width: f32, color: Color) {
        let cut = 9_f32.min(size.min_element() / 4.);
        let end = at + size;
        let around = [
            vec2(at.x + cut, at.y),
            vec2(end.x, at.y),
            vec2(end.x, end.y - cut),
            vec2(end.x - cut, end.y),
            vec2(at.x, end.y),
            vec2(at.x, at.y + cut),
        ];
        for i in 0..6 {
            self.line(around[i], around[(i + 1) % 6], width, color);
        }
    }

    pub fn line(&mut self, a: Vec2, b: Vec2, width: f32, color: Color) {
        let along = (b - a).normalize_or(Vec2::X);
        let half = (width * self.scale / 2.).max(0.5);
        let wide = half + 1.;
        let side = along.perp() * wide / self.scale;
        let uv = |across| vec2(across, half);
        self.corners(
            [a - side, b - side, a + side, b + side],
            [uv(-wide), uv(-wide), uv(wide), uv(wide)],
            color,
            vec2(2., 0.),
        );
    }

    /// Part of a circle, from one angle to another. Zero points to the right, and it goes on
    /// clockwise.
    pub fn arc(&mut self, middle: Vec2, radius: f32, from: f32, to: f32, width: f32, color: Color) {
        let steps = ((to - from).abs() * (radius * self.scale).sqrt() * 0.9).ceil().max(3.) as u32;
        let at = |k: u32| {
            let angle = from + (to - from) * k as f32 / steps as f32;
            middle + Vec2::from_angle(angle) * radius
        };
        for k in 0..steps {
            self.line(at(k), at(k + 1), width, color);
        }
    }

    pub fn circle(&mut self, middle: Vec2, radius: f32, width: f32, color: Color) {
        self.arc(middle, radius, 0., std::f32::consts::TAU, width, color);
    }

    pub fn disc(&mut self, middle: Vec2, radius: f32, color: Color) {
        let steps = 28;
        let at = |k: u32| middle + Vec2::from_angle(k as f32 / steps as f32 * std::f32::consts::TAU) * radius;
        for k in (0..steps).step_by(2) {
            self.shape([middle, at(k), at(k + 2), at(k + 1)], color);
        }
        // With a smooth edge.
        self.circle(middle, radius, 1., color.fade(0.5));
    }

    /// Write one line and return its width. `at` is on the baseline.
    pub fn text(&mut self, at: Vec2, size: f32, align: Align, color: Color, font: Font, text: &str) -> f32 {
        let wide = self.fonts.width(font, text) * size;
        let mut pen = match align {
            Align::Left => at,
            Align::Middle => at - vec2(wide / 2., 0.),
            Align::Right => at - vec2(wide, 0.),
        };
        let pixels = size * self.scale / EM;
        for c in text.chars() {
            let glyph = self.fonts.glyph(font, c);
            if glyph.size[0] > 0. {
                let corner = pen + Vec2::from(glyph.shift) * size;
                let end = corner + Vec2::from(glyph.size) * size / EM;
                let (from, to) = (Vec2::from(glyph.from), Vec2::from(glyph.from) + Vec2::from(glyph.size));
                self.corners(
                    [corner, vec2(end.x, corner.y), vec2(corner.x, end.y), end],
                    [from, vec2(to.x, from.y), vec2(from.x, to.y), to],
                    color,
                    vec2(1., pixels),
                );
            }
            pen.x += glyph.step * size;
        }
        wide
    }

    /// Like [`Self::text`], but no wider than this.
    #[expect(clippy::too_many_arguments, reason = "the same as `text` and one more")]
    pub fn text_in(&mut self, at: Vec2, size: f32, most: f32, align: Align, color: Color, font: Font, text: &str) {
        let wide = self.fonts.width(font, text) * size;
        let size = if wide > most { size * most / wide } else { size };
        self.text(at, size, align, color, font, text);
    }
}
