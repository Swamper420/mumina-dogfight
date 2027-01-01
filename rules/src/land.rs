//! Maps, repair sites and terrain shared by flight, bots and rendering.

use glam::{Vec3, vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Map {
    #[default]
    Island,
    Aavasaksa,
    Toholampi,
}

pub struct Layout {
    pub name: &'static str,
    /// Metres across the height grid, including scenery beyond the combat boundary.
    pub size: f32,
    pub carriers: bool,
    pub bases: [Vec3; 2],
    pub turns: [f32; 2],
    pub field: Vec3,
    pub field_turn: f32,
    pub altitude: f32,
}

impl Map {
    pub const ALL: [Self; 3] = [Self::Island, Self::Aavasaksa, Self::Toholampi];

    const ISLAND: Layout = Layout {
        name: "Island",
        size: 24_576.,
        carriers: true,
        bases: [vec3(-8600., 0., 2500.), vec3(6500., 0., -1700.)],
        turns: [0.4, 2.7],
        field: vec3(3300., 16., 5200.),
        field_turn: 0.35,
        altitude: 1700.,
    };
    const VALLEY: Layout = Layout {
        name: "Ylitornio-Aavasaksa",
        size: 32_768.,
        carriers: true,
        bases: [vec3(2010., 0., 8200.), vec3(1620., 0., -8000.)],
        turns: [0.16, 3.53],
        field: vec3(-2100., 10., 4680.),
        field_turn: 1.35,
        altitude: 860.,
    };

    const TOHOLAMPI: Layout = Layout {
        name: "Toholampi",
        size: 32_768.,
        carriers: false,
        bases: [vec3(5300., 21., 7150.), vec3(-6650., 22., -7000.)],
        turns: [1.2, -0.8],
        field: vec3(-6500., 48., 3500.),
        field_turn: 0.8,
        altitude: 790.,
    };

    pub fn layout(self) -> &'static Layout {
        match self {
            Self::Island => &Self::ISLAND,
            Self::Aavasaksa => &Self::VALLEY,
            Self::Toholampi => &Self::TOHOLAMPI,
        }
    }

    /// The two binaries only need to embed their own resolution.
    pub fn detailed(self) -> Land {
        let data: &[u8] = match self {
            Self::Island => include_bytes!("../../assets/land.bin"),
            Self::Aavasaksa => include_bytes!("../../assets/aavasaksa/land.bin"),
            Self::Toholampi => include_bytes!("../../assets/toholampi/land.bin"),
        };
        Land::unpack(self, data)
    }

    pub fn coarse(self) -> Land {
        let data: &[u8] = match self {
            Self::Island => include_bytes!("../../assets/land-small.bin"),
            Self::Aavasaksa => include_bytes!("../../assets/aavasaksa/land-small.bin"),
            Self::Toholampi => include_bytes!("../../assets/toholampi/land-small.bin"),
        };
        Land::unpack(self, data)
    }
}

impl Layout {
    /// Centre of the rotating array beside the shared runway.
    #[must_use]
    pub fn radar(&self) -> Vec3 {
        self.field + glam::Quat::from_rotation_y(self.field_turn) * vec3(180., 54., 370.)
    }

    /// Everyone can use the airfield. In teams only friendly bases help.
    pub fn repairs(&self, at: Vec3, team: Option<u8>) -> bool {
        let near = |base: Vec3| at.y < 900. && at.with_y(0.).distance(base.with_y(0.)) < crate::BASE_REACH;
        near(self.field)
            || self.bases.iter().enumerate().any(|(i, base)| near(*base) && team.is_none_or(|t| usize::from(t) == i))
    }
}

/// Deep enough to be nowhere near the surface.
const SEABED: f32 = -80.;

pub struct Land {
    pub map: Map,
    /// Points along each side.
    pub points: usize,
    /// Row by row, along x first, in metres relative to the water plane.
    pub heights: Vec<f32>,
}

impl Land {
    /// From what `tools` made.
    ///
    /// # Panics
    /// It is not a square of heights.
    #[must_use]
    fn unpack(map: Map, bytes: &[u8]) -> Self {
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
        Self { map, points: n, heights }
    }

    /// Height of the ground, which is below zero in the sea.
    #[must_use]
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        let size = self.map.layout().size;
        let cell = size / self.points as f32;
        // Each point stands in the middle of its cell of the coarser land, close enough.
        let (u, v) = ((x + size / 2.) / cell, (z + size / 2.) / cell);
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

    /// Whether terrain does not block the straight line between `from` and `to`.
    #[must_use]
    pub fn visible(&self, from: Vec3, to: Vec3) -> bool {
        let span = from.distance(to);
        if span < 80. {
            return true;
        }
        let steps = ((span / 90.).ceil() as usize).clamp(2, 48);
        for k in 1..steps {
            let t = k as f32 / steps as f32;
            let at = from.lerp(to, t);
            if at.y < self.surface(at) + 4. {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valley_heights_agree_at_shared_samples_and_match_the_river_and_fell() {
        let map = Map::Aavasaksa;
        let (small, large) = (map.coarse(), map.detailed());
        assert_eq!((small.points, large.points), (512, 2048));
        for (i, &h) in small.heights.iter().enumerate() {
            assert_eq!(h, large.heights[(i / 512 * 2048 + i % 512) * 4]);
        }
        for land in [small, large] {
            // At the border bridge, then Aavasaksa's summit above the river.
            assert!(land.ground(2752., -4920.) < 0.);
            assert!((170. ..215.).contains(&land.ground(4510., -7000.)));
            let layout = map.layout();
            for base in layout.bases {
                assert!(land.ground(base.x, base.z) < 0.);
            }
            for along in [-1300., 0., 1300.] {
                let at = layout.field + glam::Quat::from_rotation_y(layout.field_turn) * Vec3::Z * along;
                assert!((land.surface(at) - at.y).abs() < 0.1);
            }
        }
    }

    #[test]
    fn toholampi_depots_and_runway_are_level_on_both_grids() {
        let map = Map::Toholampi;
        let layout = map.layout();
        let (small, large) = (map.coarse(), map.detailed());
        assert_eq!((small.points, large.points), (512, 2048));
        assert!(!layout.carriers);
        for (i, &h) in small.heights.iter().enumerate() {
            assert_eq!(h, large.heights[(i / 512 * 2048 + i % 512) * 4]);
        }
        for land in [small, large] {
            // Sievintie crosses the Lestijoki just north of the town centre.
            assert!(land.ground(800., -1216.) < 0.);
            assert!(land.ground(570., -850.) > 10.);
            let level = |center: Vec3, turn: f32, length: f32| {
                for k in -10..=10 {
                    let at = center + glam::Quat::from_rotation_y(turn) * Vec3::Z * length * (k as f32 / 10.);
                    assert!((land.ground(at.x, at.z) - center.y).abs() < 0.1);
                }
            };
            for (base, turn) in layout.bases.into_iter().zip(layout.turns) {
                level(base, turn, 320.);
            }
            level(layout.field, layout.field_turn, 1300.);
        }
    }

    #[test]
    fn repair_sites_follow_the_selected_map() {
        for map in Map::ALL {
            let layout = map.layout();
            for (i, base) in layout.bases.into_iter().enumerate() {
                let at = base + Vec3::Y * 300.;
                assert!(layout.repairs(at, Some(i as u8)));
                assert!(layout.repairs(at, None));
                assert!(!layout.repairs(at, Some(1 - i as u8)));
                assert!(!layout.repairs(at.with_y(950.), None));
                assert!(layout.repairs(layout.field, Some(i as u8)));
            }
        }
    }

    #[test]
    fn both_resolutions_show_the_same_island() {
        let large = Map::Island.detailed();
        let small = Map::Island.coarse();
        assert_eq!((large.points, small.points), (2048, 512));
        let mut off = 0.;
        for k in 0..10_000 {
            let (x, z) = ((k % 100) as f32 * 240. - 11_900., (k / 100) as f32 * 240. - 11_900.);
            off += (large.ground(x, z) - small.ground(x, z)).abs();
        }
        assert!(off / 10_000. < 12., "{}", off / 10_000.);
        assert!(large.heights.iter().any(|h| *h > 1500.));
        let layout = large.map.layout();
        for base in layout.bases {
            assert!(large.ground(base.x, base.z) < -15.);
        }
        assert!((large.ground(layout.field.x, layout.field.z) - layout.field.y).abs() < 1.);
    }

    #[test]
    fn terrain_blocks_line_of_sight_behind_mountains() {
        let land = Map::Island.coarse();
        let (peak_idx, &peak_h) = land.heights.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        let size = land.map.layout().size;
        let cell = size / land.points as f32;
        let px = (peak_idx % land.points) as f32 * cell - size / 2.;
        let pz = (peak_idx / land.points) as f32 * cell - size / 2.;
        let low = peak_h - 350.;
        assert!(!land.visible(vec3(px - 1800., low, pz), vec3(px + 1800., low, pz)));
        assert!(land.visible(vec3(px - 1800., peak_h + 200., pz), vec3(px + 1800., peak_h + 200., pz)));
    }
}
