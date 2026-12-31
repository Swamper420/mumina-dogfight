//! What metal looks like from close by, made when the game starts: panels, rivets, hatches,
//! scratches and streaks of oil for the planes, and welded plates for the carriers. Red and green
//! are the slope, blue is how rough it is, and alpha how bright. A half changes nothing.

use dogfight_rules::Random;

use super::assets::{Picture, noise};

const SIDE: usize = 1024;

/// From, to, in pixels.
type Rect = [i32; 4];

struct Plate {
    dice: Random,
    high: Vec<f32>,
    rough: Vec<f32>,
    tone: Vec<f32>,
}

/// It repeats, so whatever leaves on one side comes back on the other.
fn place(x: i32, y: i32) -> usize {
    let side = SIDE as i32;
    (y.rem_euclid(side) * side + x.rem_euclid(side)) as usize
}

/// Cut a rectangle into smaller and smaller ones.
fn split(rect: Rect, least: i32, dice: &mut Random, out: &mut Vec<Rect>) {
    let [x0, y0, x1, y1] = rect;
    let (wide, tall) = (x1 - x0, y1 - y0);
    let across = if (wide - tall).abs() < 60 { dice.roll() < 0.5 } else { wide > tall };
    let long = if across { wide } else { tall };
    if long < least * 2 || (long < least * 4 && dice.roll() < 0.22) {
        out.push(rect);
        return;
    }
    let cut = ((long as f32 * (0.32 + 0.36 * dice.roll())) as i32).clamp(least, long - least);
    let (a, b) = if across {
        ([x0, y0, x0 + cut, y1], [x0 + cut, y0, x1, y1])
    } else {
        ([x0, y0, x1, y0 + cut], [x0, y0 + cut, x1, y1])
    };
    split(a, least, dice, out);
    split(b, least, dice, out);
}

impl Plate {
    fn new(seed: u64) -> Self {
        let empty = vec![0.; SIDE * SIDE];
        Self { dice: Random(seed), high: empty.clone(), rough: empty.clone(), tone: empty }
    }

    /// A round head or a hole.
    fn stud(&mut self, x: i32, y: i32, radius: f32, high: f32, tone: f32) {
        let reach = radius.ceil() as i32 + 1;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let far = ((dx * dx + dy * dy) as f32).sqrt() / radius;
                let part = (1. - far * far).max(0.);
                let i = place(x + dx, y + dy);
                self.high[i] += high * part.sqrt();
                self.tone[i] += tone * part.min(0.4) * 2.5;
            }
        }
    }

    /// The gap around a panel.
    fn gap(&mut self, [x0, y0, x1, y1]: Rect, half: i32, deep: f32, dark: f32) {
        let mut mark = |x: i32, y: i32, far: i32| {
            let part = 1. - (far as f32 / (half as f32 + 0.5)).abs();
            let i = place(x, y);
            self.high[i] = self.high[i].min(-deep * part);
            self.tone[i] = self.tone[i].min(-dark * part);
            self.rough[i] += 0.25 * part;
        };
        for far in -half..=half {
            for x in x0..x1 {
                mark(x, y0 + far, far);
                mark(x, y1 + far, far);
            }
            for y in y0..y1 {
                mark(x0 + far, y, far);
                mark(x1 + far, y, far);
            }
        }
    }

    fn rivets(&mut self, [x0, y0, x1, y1]: Rect, inside: i32, apart: i32) {
        let row = |from: i32, to: i32| {
            let many = ((to - from - 2 * inside) / apart).max(1);
            (0..=many).map(move |k| from + inside + (to - from - 2 * inside) * k / many)
        };
        let across = row(x0, x1).flat_map(|x| [(x, y0 + inside), (x, y1 - inside)]);
        let along = row(y0, y1).flat_map(|y| [(x0 + inside, y), (x1 - inside, y)]);
        for (x, y) in across.chain(along).collect::<Vec<_>>() {
            self.stud(x, y, 2., 0.8, -0.09);
        }
    }

    fn aircraft() -> Self {
        let mut p = Self::new(0x0F15_0A11);
        let mut panels = Vec::new();
        let side = SIDE as i32;
        split([0, 0, side, side], 150, &mut p.dice, &mut panels);
        for panel in &panels {
            let [x0, y0, x1, y1] = *panel;
            let (tone, rough) = (p.dice.both() * 0.04, p.dice.both() * 0.16);
            // Sheets of metal are never quite flat.
            let bulge = 1.0 + p.dice.roll() * 2.2;
            for y in y0..y1 {
                let v = ((y - y0) as f32 / (y1 - y0) as f32 * std::f32::consts::PI).sin();
                for x in x0..x1 {
                    let u = ((x - x0) as f32 / (x1 - x0) as f32 * std::f32::consts::PI).sin();
                    let i = place(x, y);
                    p.high[i] += bulge * u * v;
                    p.tone[i] += tone;
                    p.rough[i] += rough;
                }
            }
        }
        // Oil and dirt that the wind pulls backwards.
        for _ in 0..150 {
            let (x, y) = (p.dice.roll() * SIDE as f32, p.dice.roll() * SIDE as f32);
            let (long, half) = (70. + p.dice.roll() * 210., 2. + p.dice.roll() * 7.);
            let dark = 0.05 + p.dice.roll() * 0.10;
            for dy in 0..long as i32 {
                let end = 1. - dy as f32 / long;
                for dx in -(half as i32)..=half as i32 {
                    let part = end * (1. - (dx as f32 / (half + 1.)).abs());
                    let i = place(x as i32 + dx, y as i32 + dy);
                    p.tone[i] -= dark * part;
                    p.rough[i] -= 0.22 * part;
                }
            }
        }
        for panel in &panels {
            p.gap(*panel, 1, 1.5, 0.24);
        }
        for panel in &panels {
            p.rivets(*panel, 8, 17);
            let [x0, y0, x1, y1] = *panel;
            let (wide, tall) = (x1 - x0, y1 - y0);
            if wide.min(tall) > 150 && p.dice.roll() < 0.6 {
                // A hatch with screws in its corners.
                let (w, h) = (wide / 2 - 14, (tall / 3).min(60));
                let (x, y) = (x0 + wide / 4 + 7, y0 + tall / 3);
                let hatch = [x, y, x + w, y + h];
                p.gap(hatch, 1, 1.0, 0.15);
                for (sx, sy) in [(x + 6, y + 6), (x + w - 6, y + 6), (x + 6, y + h - 6), (x + w - 6, y + h - 6)] {
                    p.stud(sx, sy, 3.2, -1.6, -0.16);
                }
            }
        }
        // Paint comes off along the edges first.
        for _ in 0..420 {
            let panel = panels[(p.dice.roll() * (panels.len() as f32 - 0.01)) as usize];
            let edge = if p.dice.roll() < 0.5 { panel[0] } else { panel[2] };
            let mut x = edge as f32 + p.dice.both() * 9.;
            let mut y = panel[1] as f32 + p.dice.roll() * (panel[3] - panel[1]) as f32;
            for _ in 0..(5. + p.dice.roll().powi(2) * 30.) as i32 {
                let i = place(x as i32, y as i32);
                p.tone[i] = 0.46;
                p.high[i] -= 0.5;
                x += p.dice.both() * 0.8;
                y += 1.;
            }
        }
        p
    }

    fn deck() -> Self {
        let mut p = Self::new(0x5EA_DECC);
        let side = SIDE as i32;
        for y in 0..side {
            for x in 0..side {
                let i = place(x, y);
                let (fx, fy) = (x as f32, y as f32);
                // Grit that keeps wheels from slipping, and patches that wore smooth.
                let grit = p.dice.both();
                let worn = noise(fx / 71., fy / 143.) * 0.6 + noise(fx / 23., fy / 31.) * 0.4;
                p.high[i] = grit * 0.42;
                p.rough[i] = (worn - 0.5) * 0.5;
                p.tone[i] = (worn - 0.5) * 0.30 + grit * 0.05;
            }
        }
        for row in 0..4 {
            for k in 0..4 {
                let (x, y) = (k * 256, row * 256 + (k % 2) * 128);
                // Welded seams stand out a little.
                for along in 0..256 {
                    for far in -3..=3_i32 {
                        let bead = (1. - (far as f32 / 3.5).powi(2)) * (1.7 + 0.5 * (along as f32 * 0.9).sin());
                        for i in [place(x + along, y + far), place(x + far, y + along)] {
                            p.high[i] = p.high[i].max(bead);
                            p.tone[i] -= 0.03;
                        }
                    }
                }
                // Holes to tie planes down.
                for (dx, dy) in [(64, 64), (192, 64), (64, 192), (192, 192)] {
                    p.stud(x + dx, y + dy, 8., -5., -0.34);
                    p.stud(x + dx, y + dy, 3., 4., 0.3);
                }
            }
        }
        p
    }

    fn picture(self) -> Picture {
        let byte = |v: f32| ((v + 0.5).clamp(0., 1.) * 255. + 0.5) as u8;
        let side = SIDE as i32;
        let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
        for y in 0..side {
            for x in 0..side {
                let i = place(x, y);
                let dx = self.high[place(x - 1, y)] - self.high[place(x + 1, y)];
                let dy = self.high[place(x, y - 1)] - self.high[place(x, y + 1)];
                rgba.extend([byte(dx * 0.16), byte(dy * 0.16), byte(self.rough[i]), byte(self.tone[i])]);
            }
        }
        Picture::new(SIDE as u32, rgba)
    }
}

/// In the order of the constants in `model.wgsl`.
pub fn plates() -> [Picture; 2] {
    [Plate::aircraft().picture(), Plate::deck().picture()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plates_are_flat_on_the_whole_and_neither_dark_nor_bright() {
        for plate in plates() {
            assert_eq!(plate.levels.len(), 11);
            let last = plate.levels.last().unwrap();
            for (channel, mean) in last.iter().enumerate() {
                assert!((100..=156).contains(mean), "{channel}: {last:?}");
            }
            // There is something on them.
            let first = &plate.levels[0];
            assert!(first.iter().step_by(4).any(|v| *v < 60) && first.iter().step_by(4).any(|v| *v > 195));
        }
    }
}
