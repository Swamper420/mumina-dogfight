//! What the light and the weather are like, and where the mountains throw their shadows.

use bytemuck::{Pod, Zeroable};
use dogfight_rules::message::Sky;
use dogfight_rules::{SUN, land};
use glam::{Vec3, Vec4, vec3, vec4};

/// The part of `Scene` in `common.wgsl` that depends on the weather.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Air {
    /// Where the sun is, or at night the moon. 1 for the moon.
    pub sun: Vec4,
    /// Its colour, and how many lamps are on, from 0 to 1.
    pub sunlight: Vec4,
    /// The sky at the horizon, and how hard it rains.
    pub rim: Vec4,
    /// The same below the sun, and how many more clouds there are.
    pub warm: Vec4,
    /// The sky straight above, and how many stars there are.
    pub zenith: Vec4,
    /// A wide glow around the sun, and how much mist there is.
    pub halo: Vec4,
    /// A narrow one, and how bright lightning is right now.
    pub core: Vec4,
    /// Light from everywhere, compared to a day, and how long the film is exposed.
    pub dim: Vec4,
    /// How much of the light one metre of mist swallows, how much higher than usual it lies, and how
    /// patchy it is. Then how damp the air is, for vapour around planes.
    pub mist: Vec4,
}

impl Air {
    pub fn of(sky: Sky) -> Self {
        let way = |x, y, z| Vec3::normalize(vec3(x, y, z));
        match sky {
            Sky::Day | Sky::Varied => Self {
                sun: SUN.normalize().extend(0.),
                sunlight: vec4(4.3, 3.35, 2.35, 0.),
                rim: vec4(0.46, 0.58, 0.74, 0.),
                warm: vec4(1.05, 0.74, 0.50, 0.),
                zenith: vec4(0.066, 0.215, 0.44, 0.),
                halo: vec4(0.374, 0.211, 0.102, 1.),
                core: vec4(0.975, 0.7125, 0.465, 0.),
                dim: vec4(1., 1., 1., 1.),
                mist: vec4(0.0026, -16., 1., 1.0),
            },
            Sky::Sunset => Self {
                sun: way(-0.80, 0.125, 0.52).extend(0.),
                sunlight: vec4(4.3, 1.85, 0.66, 0.55),
                rim: vec4(0.40, 0.36, 0.52, 0.),
                warm: vec4(1.75, 0.66, 0.24, 0.03),
                zenith: vec4(0.045, 0.095, 0.27, 0.12),
                halo: vec4(0.95, 0.30, 0.07, 1.5),
                core: vec4(2.1, 0.95, 0.35, 0.),
                dim: vec4(0.74, 0.62, 0.76, 1.12),
                mist: vec4(0.0048, -8., 0.9, 1.05),
            },
            Sky::Night => Self {
                sun: way(-0.52, 0.52, 0.67).extend(1.),
                sunlight: vec4(0.36, 0.50, 0.80, 1.),
                rim: vec4(0.030, 0.052, 0.100, 0.),
                warm: vec4(0.060, 0.088, 0.150, 0.),
                zenith: vec4(0.0045, 0.0105, 0.030, 1.),
                halo: vec4(0.020, 0.032, 0.060, 1.),
                core: vec4(0.10, 0.14, 0.22, 0.),
                dim: vec4(0.092, 0.130, 0.210, 1.75),
                mist: vec4(0.0055, -6., 0.8, 1.1),
            },
            Sky::Storm => Self {
                sun: way(-0.62, 0.62, 0.48).extend(0.),
                sunlight: vec4(0.86, 0.90, 0.96, 0.7),
                rim: vec4(0.235, 0.275, 0.320, 1.),
                warm: vec4(0.300, 0.325, 0.350, 0.17),
                zenith: vec4(0.075, 0.100, 0.135, 0.),
                halo: vec4(0.05, 0.05, 0.05, 2.7),
                core: vec4(0.03, 0.03, 0.03, 0.),
                dim: vec4(0.46, 0.50, 0.55, 1.12),
                mist: vec4(0.0060, -2., 1., 1.35),
            },
            Sky::Winter => Self {
                sun: way(-0.74, 0.23, -0.63).extend(0.),
                sunlight: vec4(3.1, 2.24, 1.54, 0.38),
                rim: vec4(0.60, 0.72, 0.91, 0.),
                warm: vec4(1.35, 0.79, 0.53, 0.065),
                zenith: vec4(0.095, 0.225, 0.44, 0.),
                halo: vec4(0.48, 0.28, 0.16, 1.85),
                core: vec4(1.12, 0.70, 0.39, 0.),
                dim: vec4(0.72, 0.83, 1.04, 0.98),
                mist: vec4(0.0050, -8., 0.9, 0.95),
            },
            // Early in the morning: the sun just came over the hills, and the valleys are full.
            Sky::Mist => Self {
                sun: way(0.66, 0.21, 0.72).extend(0.),
                sunlight: vec4(3.7, 2.45, 1.42, 0.45),
                rim: vec4(0.58, 0.60, 0.68, 0.),
                warm: vec4(1.40, 0.88, 0.54, -0.03),
                zenith: vec4(0.085, 0.190, 0.38, 0.),
                halo: vec4(0.62, 0.34, 0.15, 1.7),
                core: vec4(1.5, 0.86, 0.42, 0.),
                dim: vec4(0.76, 0.76, 0.86, 1.04),
                mist: vec4(0.0125, 9., 0.42, 1.3),
            },
        }
    }

    /// How much the sun dazzles the lens.
    pub fn dazzles(&self) -> f32 {
        if self.rim.w > 0. {
            0.
        } else if self.sun.w > 0. {
            0.13
        } else {
            1.
        }
    }
}

/// How much of the sun reaches each of `side` by `side` points, with soft edges, as bytes. One walk
/// over the land, away from the sun: what was high enough before still shades what comes now.
pub fn shadows(land: &land::Land, sun: Vec3, side: usize) -> Vec<u8> {
    let step = land.points / side;
    let cell = land.map.layout().size / side as f32;
    let ground = |i: usize, j: usize| land.heights[j * step * land.points + i * step].max(0.);
    // The walk goes along x or z, whichever the sun is closer to.
    let turned = sun.z.abs() > sun.x.abs();
    let (main, cross) = if turned { (sun.z, sun.x) } else { (sun.x, sun.z) };
    let lean = cross / main.abs();
    let long = cell * lean.hypot(1.);
    let falls = sun.y / sun.x.hypot(sun.z) * long;
    let mut out = vec![0; side * side];
    // Height of the shadow, and how far away what throws it is.
    let mut before = vec![(f32::MIN, 0.); side];
    let mut now = before.clone();
    for k in 0..side {
        let k = if main > 0. { side - 1 - k } else { k };
        for (c, to) in now.iter_mut().enumerate() {
            let from = (c as f32 + lean).clamp(0., side as f32 - 1.001);
            let (i, part) = (from as usize, from.fract());
            let (a, b) = (before[i], before[i + 1]);
            let above = a.0 * (1. - part) + b.0 * part - falls;
            let far = a.1 * (1. - part) + b.1 * part + long;
            let (i, j) = if turned { (c, k) } else { (k, c) };
            let h = ground(i, j);
            let light = (0.5 + (h + 1. - above) / (far * 0.03 + 2.)).clamp(0., 1.);
            out[j * side + i] = (light * 255.) as u8;
            *to = if h > above { (h, 0.) } else { (above.max(-1e6), far) };
        }
        std::mem::swap(&mut before, &mut now);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadows_are_like_those_that_were_made_with_care() {
        let land = dogfight_rules::land::Map::Island.detailed();
        let light = include_bytes!("../../../assets/light.bin");
        let quick = shadows(&land, SUN, 1024);
        let off: f64 = quick.iter().zip(light).map(|(a, b)| f64::from(a.abs_diff(*b))).sum();
        assert!(off / quick.len() as f64 / 255. < 0.03, "{}", off / quick.len() as f64 / 255.);
        // The lower the sun, the more is in the shade.
        let dark = |sky| {
            let light = shadows(&land, Air::of(sky).sun.truncate(), 1024);
            light.iter().filter(|v| **v < 100).count()
        };
        assert!(dark(Sky::Sunset) > dark(Sky::Day) * 2);
        assert!(dark(Sky::Storm) < dark(Sky::Day));
    }
}
