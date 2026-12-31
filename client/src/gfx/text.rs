//! Letters as distance fields, see `tools/font.py`.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default)]
pub struct Glyph {
    /// In the atlas: corner and size.
    pub from: [f32; 2],
    pub size: [f32; 2],
    /// From the pen on the baseline to the corner, and to the next letter, in ems.
    pub shift: [f32; 2],
    pub step: f32,
}

/// Pixels of an em in the atlas.
pub const EM: f32 = 40.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    /// For headlines and menus.
    Title,
    /// For instruments. All letters are equally wide.
    Mono,
}

pub struct Fonts {
    pub width: u32,
    pub height: u32,
    pub atlas: &'static [u8],
    glyphs: [HashMap<char, Glyph>; 2],
}

impl Fonts {
    pub fn read() -> Self {
        let bytes: &'static [u8] = include_bytes!("../../../assets/font.bin");
        let mut at = 0;
        let mut take = |n: usize| {
            at += n;
            &bytes[at - n..at]
        };
        let short = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
        let (width, height) = (short(take(2)), short(take(2)));
        let fonts = short(take(2));
        assert_eq!(fonts, 2, "a font for titles and one for instruments");
        let glyphs = [0, 1].map(|_| {
            (0..short(take(2)))
                .map(|_| {
                    let c = take(4);
                    let c = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                    let [x, y, w, h] = [0; 4].map(|_| f32::from(short(take(2))));
                    let [ox, oy, step] = [0; 3].map(|_| {
                        let v = take(4);
                        f32::from_le_bytes([v[0], v[1], v[2], v[3]])
                    });
                    let glyph = Glyph { from: [x, y], size: [w, h], shift: [ox, oy], step };
                    (char::from_u32(c).unwrap_or('?'), glyph)
                })
                .collect()
        });
        let atlas = take(usize::from(width) * usize::from(height));
        Self { width: width.into(), height: height.into(), atlas, glyphs }
    }

    pub fn glyph(&self, font: Font, c: char) -> Glyph {
        let all = &self.glyphs[font as usize];
        all.get(&c).or_else(|| all.get(&'?')).copied().unwrap_or_default()
    }

    /// Width in ems.
    pub fn width(&self, font: Font, text: &str) -> f32 {
        text.chars().map(|c| self.glyph(font, c).step).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_there() {
        let fonts = Fonts::read();
        for font in [Font::Title, Font::Mono] {
            for c in "AZaz09%äöÅé/:.-".chars() {
                assert!(fonts.glyph(font, c).step > 0.1, "{c}");
                assert!(fonts.glyph(font, c).size[0] > 0., "{c}");
            }
        }
        assert!(fonts.width(Font::Title, "HELLO") > 1.5);
    }
}
