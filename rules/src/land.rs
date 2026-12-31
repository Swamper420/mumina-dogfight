//! The island.

use glam::Vec3;

/// Metres along each side of the land. Beyond it is open sea.
pub const SIZE: f32 = 24_576.;
/// Deep enough to be nowhere near the surface.
const SEABED: f32 = -80.;

pub struct Land {
    /// Points along each side.
    pub points: usize,
    /// Row by row, along x first, in metres above the sea.
    pub heights: Vec<f32>,
}

impl Land {
    /// From what `tools` made.
    ///
    /// # Panics
    /// It is not a square of heights.
    #[must_use]
    pub fn unpack(bytes: &[u8]) -> Self {
        let n = (bytes.len() / 2).isqrt();
        assert_eq!(n * n * 2, bytes.len(), "a square of heights");
        let (low, high) = bytes.split_at(n * n);
        let mut above = vec![0_u16; n];
        let mut heights = Vec::with_capacity(n * n);
        for (low, high) in low.chunks_exact(n).zip(high.chunks_exact(n)) {
            let (mut left, mut corner) = (0_u16, 0_u16);
            for i in 0..n {
                let folded = u16::from_le_bytes([low[i], high[i]]);
                let step = (folded >> 1) ^ (folded & 1).wrapping_neg();
                let guess = left.wrapping_add(above[i]).wrapping_sub(corner);
                let now = guess.wrapping_add(step);
                corner = above[i];
                above[i] = now;
                left = now;
                heights.push(f32::from(now) / 20. - 200.);
            }
        }
        Self { points: n, heights }
    }

    /// Height of the ground, which is below zero in the sea.
    #[must_use]
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        let cell = SIZE / self.points as f32;
        // Each point stands in the middle of its cell of the coarser land, close enough.
        let (u, v) = ((x + SIZE / 2.) / cell, (z + SIZE / 2.) / cell);
        let last = (self.points - 1) as f32;
        if !(u >= 0. && v >= 0. && u < last && v < last) {
            return SEABED;
        }
        let (i, j) = (u as usize, v as usize);
        let (u, v) = (u - i as f32, v - j as f32);
        let k = j * self.points + i;
        let h = &self.heights;
        let top = h[k] * (1. - u) + h[k + 1] * u;
        let bottom = h[k + self.points] * (1. - u) + h[k + self.points + 1] * u;
        top * (1. - v) + bottom * v
    }

    /// Height of whatever a plane crashes into.
    #[must_use]
    pub fn surface(&self, at: Vec3) -> f32 {
        self.ground(at.x, at.z).max(0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BASES, FIELD};

    #[test]
    fn both_maps_show_the_same_island() {
        let large = Land::unpack(include_bytes!("../../assets/land.bin"));
        let small = Land::unpack(include_bytes!("../../assets/land-small.bin"));
        assert_eq!((large.points, small.points), (2048, 512));
        let mut off = 0.;
        for k in 0..10_000 {
            let (x, z) = ((k % 100) as f32 * 240. - 11_900., (k / 100) as f32 * 240. - 11_900.);
            off += (large.ground(x, z) - small.ground(x, z)).abs();
        }
        assert!(off / 10_000. < 12., "{}", off / 10_000.);
        assert!(large.heights.iter().any(|h| *h > 1500.));
        for base in BASES {
            assert!(large.ground(base.x, base.z) < -15.);
        }
        assert!((large.ground(FIELD.x, FIELD.z) - FIELD.y).abs() < 1.);
    }
}
