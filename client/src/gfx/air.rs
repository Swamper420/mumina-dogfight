//! What the light and the weather are like, and where the mountains throw their shadows.

use bytemuck::{Pod, Zeroable};
use dogfight_rules::message::{Season, Sky, WeatherKind};
use dogfight_rules::{land, smooth};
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

/// Exact solar unit vector `(east=x, up=y, south=z)` and elevation in radians for a given
/// local solar hour (`0..=23`), day of year (`1..=365`), and northern latitude in degrees.
/// Captures real Nordic Midnight Sun (Jun 21 at 66.36°N Aavasaksa) & Polar Twilight (Dec 21)!
pub fn solar_direction(hour: u8, day_of_year: u16, latitude_deg: f32) -> (Vec3, f32) {
    let lat = latitude_deg.to_radians();
    let decl = 23.44_f32.to_radians() * ((f32::from(day_of_year) - 81.) * std::f32::consts::TAU / 365.).sin();
    let h_ang = (f32::from(hour) - 12.) * 15_f32.to_radians();
    let sin_el = (lat.sin() * decl.sin() + lat.cos() * decl.cos() * h_ang.cos()).clamp(-1., 1.);
    let el = sin_el.asin();
    let cos_el = el.cos().max(1e-4);
    let east = -decl.cos() * h_ang.sin() / cos_el;
    let north = (decl.sin() - lat.sin() * sin_el) / (lat.cos().max(1e-4) * cos_el);
    let dir = vec3(east * cos_el, sin_el, -north * cos_el).normalize_or(Vec3::Y);
    (dir, el)
}

impl Air {
    pub fn of(sky: Sky, latitude_deg: f32) -> Self {
        let (sun_raw, el) = solar_direction(sky.hour, sky.day_of_year, latitude_deg);
        let el_deg = el.to_degrees();
        let is_night = el_deg < -4.5;
        let (sun_dir, moon_flag) = if is_night {
            let moon = vec3(-sun_raw.x * 0.6 - 0.35, 0.52, -sun_raw.z * 0.6 + 0.45).normalize();
            (moon, 1.)
        } else {
            (vec3(sun_raw.x, sun_raw.y.max(0.055), sun_raw.z).normalize(), 0.)
        };

        let day_t = smooth(-1., 16., el_deg);
        let gold_t = smooth(-7., 3., el_deg) * (1. - smooth(5., 22., el_deg));
        let night_t = 1. - smooth(-8., 1., el_deg);

        let day_sun = vec3(4.3, 3.35, 2.35);
        let gold_sun = vec3(4.2, 1.75, 0.62);
        let night_sun = vec3(0.028, 0.040, 0.068);
        let sunlight_rgb = night_sun.lerp(gold_sun.lerp(day_sun, day_t), 1. - night_t);
        let lamps = (night_t + gold_t * 0.55).clamp(0., 1.);

        let day_rim = vec3(0.46, 0.58, 0.74);
        let gold_rim = vec3(0.44, 0.38, 0.54);
        let night_rim = vec3(0.0045, 0.0075, 0.0160);
        let rim_rgb = night_rim.lerp(gold_rim.lerp(day_rim, day_t), 1. - night_t);

        let day_warm = vec3(1.05, 0.74, 0.50);
        let gold_warm = vec3(1.78, 0.66, 0.24);
        let night_warm = vec3(0.0085, 0.0125, 0.0240);
        let warm_rgb = night_warm.lerp(gold_warm.lerp(day_warm, day_t), 1. - night_t);

        let day_zen = vec3(0.066, 0.215, 0.44);
        let gold_zen = vec3(0.050, 0.105, 0.29);
        let night_zen = vec3(0.0004, 0.0009, 0.0028);
        let zen_rgb = night_zen.lerp(gold_zen.lerp(day_zen, day_t), 1. - night_t);
        let stars = smooth(1., -9., el_deg);

        let day_halo = vec3(0.374, 0.211, 0.102);
        let gold_halo = vec3(0.95, 0.32, 0.08);
        let night_halo = vec3(0.0035, 0.0055, 0.0110);
        let halo_rgb = night_halo.lerp(gold_halo.lerp(day_halo, day_t), 1. - night_t);

        let day_core = vec3(0.975, 0.7125, 0.465);
        let gold_core = vec3(2.1, 0.95, 0.35);
        let night_core = vec3(0.022, 0.032, 0.052);
        let core_rgb = night_core.lerp(gold_core.lerp(day_core, day_t), 1. - night_t);

        let day_dim = vec3(1., 1., 1.);
        let gold_dim = vec3(0.76, 0.66, 0.78);
        let night_dim = vec3(0.009, 0.013, 0.024);
        let dim_rgb = night_dim.lerp(gold_dim.lerp(day_dim, day_t), 1. - night_t);
        let exposure = 1.0 + gold_t * 0.10 + night_t * 0.12;

        let hum = f32::from(sky.humidity).clamp(10., 100.) / 100.;
        let cold = smooth(4., -15., f32::from(sky.temp_c));
        let damp = (0.35 + hum * 1.15 + cold * 0.20).clamp(0.25, 1.75);
        let cloud_bias = (hum - 0.55) * 0.16;
        let haze_scale = (0.75 + hum * 0.95 + gold_t * 0.35) * (1. + cold * 0.22);
        let dew_mist = smooth(0.65, 0.98, hum) * (1. - smooth(12., 24., f32::from(sky.temp_c)));
        let base_mist_thick = 0.0022 + dew_mist * 0.0055 + night_t * 0.002;
        let base_mist_high = -14. + dew_mist * 16.;

        let mut air = Self {
            sun: sun_dir.extend(moon_flag),
            sunlight: sunlight_rgb.extend(lamps),
            rim: rim_rgb.extend(0.),
            warm: warm_rgb.extend(cloud_bias),
            zenith: zen_rgb.extend(stars),
            halo: halo_rgb.extend(haze_scale),
            core: core_rgb.extend(0.),
            dim: dim_rgb.extend(exposure),
            mist: vec4(base_mist_thick, base_mist_high, 1. - dew_mist * 0.4, damp),
        };

        match sky.season() {
            Season::Winter => {
                air.rim = air.rim.lerp(vec4(0.60, 0.72, 0.91, air.rim.w), 0.34 * (1. - night_t));
                air.dim = vec4(air.dim.x * 0.90, air.dim.y * 0.96, (air.dim.z * 1.07).min(1.2), air.dim.w * 0.96);
                // Deep Finnish winter nights: the sun sits far below the horizon and high-albedo snow
                // needs stark, near-pitch-black ambient & moonlight so the darkness feels genuinely Arctic.
                if night_t > 0.01 {
                    let deep = night_t * (0.55 + 0.45 * smooth(-6., -20., el_deg));
                    air.sunlight = (air.sunlight.truncate() * (1. - 0.62 * deep)).extend(air.sunlight.w);
                    air.dim = (air.dim.truncate() * (1. - 0.68 * deep)).extend(air.dim.w);
                    air.rim = (air.rim.truncate() * (1. - 0.55 * deep)).extend(air.rim.w);
                    air.warm = (air.warm.truncate() * (1. - 0.55 * deep)).extend(air.warm.w);
                    air.zenith = (air.zenith.truncate() * (1. - 0.50 * deep)).extend(air.zenith.w);
                }
            }
            Season::Autumn => {
                air.warm = vec4(air.warm.x * 1.12, air.warm.y * 0.98, air.warm.z * 0.86, air.warm.w + 0.02);
            }
            Season::Summer => {}
        }

        match sky.weather {
            WeatherKind::Mist => {
                air.halo.w = (air.halo.w * 1.45).max(1.75);
                air.mist = vec4(0.011 + hum * 0.004, 8. + hum * 4., 0.40, (damp * 1.15).min(1.75));
                air.sunlight.w = air.sunlight.w.max(0.45);
            }
            WeatherKind::Storm => {
                let storm_sun = if is_night { vec3(0.004, 0.006, 0.011) } else { vec3(0.86, 0.90, 0.96) };
                air.sunlight = air.sunlight.truncate().lerp(storm_sun, 0.82).extend(air.sunlight.w.max(0.75));
                let storm_rim = if is_night { vec3(0.0018, 0.0028, 0.0048) } else { vec3(0.235, 0.275, 0.320) };
                let wet_rain = if sky.snow() { 0. } else { 1. };
                air.rim = air.rim.truncate().lerp(storm_rim, 0.82).extend(wet_rain);
                let storm_warm = if is_night { vec3(0.0024, 0.0034, 0.0058) } else { vec3(0.300, 0.325, 0.350) };
                air.warm = air.warm.truncate().lerp(storm_warm, 0.82).extend((0.18 + cloud_bias).max(0.15));
                air.zenith = (air.zenith.truncate() * 0.35).extend(air.zenith.w * 0.08);
                air.halo = (air.halo.truncate() * 0.18).extend(2.7);
                air.core = (air.core.truncate() * 0.12).extend(0.);
                let dim_scale = if is_night { vec3(0.36, 0.38, 0.42) } else { vec3(0.58, 0.62, 0.66) };
                let exp_scale = if is_night { 1.02 } else { 1.12 };
                air.dim = vec4(
                    air.dim.x * dim_scale.x,
                    air.dim.y * dim_scale.y,
                    air.dim.z * dim_scale.z,
                    air.dim.w * exp_scale,
                );
                air.mist = vec4(0.0068 + hum * 0.002, 2., 0.82, (damp * 1.2).min(1.8));
            }
            WeatherKind::Clear | WeatherKind::Varied => {}
        }
        air
    }

    /// How much the sun dazzles the lens.
    pub fn dazzles(&self) -> f32 {
        if self.rim.w > 0. {
            0.
        } else if self.sun.w > 0. {
            0.04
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

/// Compact IEEE-754 binary16 encoder for uploading HDR `Rgba16Float` IBL cubemaps.
fn f32_to_f16(v: f32) -> u16 {
    let bits = v.clamp(-65_000., 65_000.).to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mant = (bits & 0x007f_ffff) >> 13;
    if exp <= 0 {
        sign
    } else if exp >= 31 {
        sign | 0x7bff
    } else {
        sign | ((exp as u16) << 10) | (mant as u16)
    }
}

/// Evaluate analytical sky + sun + ground-albedo bounce radiance for a world direction `d`
/// at a given pre-filter roughness `rough` (0 = mirror sky/sun, 1 = diffuse irradiance).
fn env_radiance(air: &Air, season: Season, d: Vec3, rough: f32) -> Vec3 {
    let sun = air.sun.truncate().normalize_or(Vec3::Y);
    let up = d.y.max(0.);
    let to_sun = d.dot(sun).max(0.);
    let flat_d = vec3(d.x, 0.001, d.z).normalize();
    let flat_sun = vec3(sun.x, 0., sun.z).normalize_or(Vec3::X);
    let horiz_sun = flat_d.dot(flat_sun).max(0.);
    let high = 1. - (-up * (3.4 - rough * 1.4)).exp();
    let rim = air.rim.truncate().lerp(air.warm.truncate(), horiz_sun.powf(2.5 - rough * 1.2) * 0.85);
    let zenith = air.zenith.truncate();
    let mut sky = rim.lerp(zenith, high);
    // Roughness-broadened sun & halo lobes (simulates GGX pre-filtering across mip levels).
    let halo_exp = 7. * (1. - rough * 0.72) + 1.2;
    let core_exp = (90. * (1. - rough * 0.92)).max(3.5);
    let core_amp = (1. - rough * 0.82).max(0.12);
    sky += air.halo.truncate() * to_sun.powf(halo_exp);
    sky += air.core.truncate() * to_sun.powf(core_exp) * core_amp;
    // Lower hemisphere: sunlit terrain albedo bounce (snow / autumn / summer).
    let ground_albedo = match season {
        Season::Winter => vec3(0.58, 0.65, 0.76),
        Season::Autumn => vec3(0.24, 0.17, 0.09),
        _ => vec3(0.14, 0.18, 0.11),
    };
    let sun_above = sun.y.max(0.05);
    let ground = ground_albedo * (air.sunlight.truncate() * sun_above * 0.42 + air.dim.truncate() * 0.25);
    let blend = ((d.y + 0.12 + rough * 0.35) / (0.24 + rough * 0.70)).clamp(0., 1.);
    ground.lerp(sky, blend)
}

/// Generate a 32x32x6 pre-filtered HDR `Rgba16Float` IBL cubemap with 6 mip levels (`32..=1`).
/// Returns `faces[6][mip_level]` as raw `Rgba16Float` bytes.
pub fn env_cubemap(air: &Air, season: Season) -> Vec<Vec<Vec<u8>>> {
    const BASE: usize = 32;
    const MIPS: usize = 6;
    let face_dir = |face: usize, u: f32, v: f32| -> Vec3 {
        match face {
            0 => vec3(1., -v, -u),  // +X
            1 => vec3(-1., -v, u),  // -X
            2 => vec3(u, 1., v),    // +Y
            3 => vec3(u, -1., -v),  // -Y
            4 => vec3(u, -v, 1.),   // +Z
            _ => vec3(-u, -v, -1.), // -Z
        }
        .normalize()
    };
    (0..6)
        .map(|face| {
            (0..MIPS)
                .map(|mip| {
                    let side = (BASE >> mip).max(1);
                    let rough = mip as f32 / (MIPS - 1) as f32;
                    let mut bytes = Vec::with_capacity(side * side * 8);
                    for y in 0..side {
                        let v = (y as f32 + 0.5) / side as f32 * 2. - 1.;
                        for x in 0..side {
                            let u = (x as f32 + 0.5) / side as f32 * 2. - 1.;
                            let d = face_dir(face, u, v);
                            let c = env_radiance(air, season, d, rough);
                            for ch in [c.x, c.y, c.z, 1.] {
                                bytes.extend_from_slice(&f32_to_f16(ch).to_le_bytes());
                            }
                        }
                    }
                    bytes
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadows_are_like_those_that_were_made_with_care() {
        let land = dogfight_rules::land::Map::Island.detailed();
        let light = include_bytes!("../../../assets/light.bin");
        let quick = shadows(&land, dogfight_rules::SUN, 1024);
        let off: f64 = quick.iter().zip(light).map(|(a, b)| f64::from(a.abs_diff(*b))).sum();
        assert!(off / quick.len() as f64 / 255. < 0.03, "{}", off / quick.len() as f64 / 255.);
        let (_, midnight_jun) = solar_direction(0, 172, 66.36);
        let (_, noon_dec) = solar_direction(12, 355, 66.36);
        let (_, noon_jun) = solar_direction(12, 172, 66.36);
        assert!(midnight_jun.to_degrees() > -0.5, "Arctic Circle midnight sun: {}", midnight_jun.to_degrees());
        assert!(noon_jun > noon_dec + 0.5, "summer noon much higher than winter noon");
        let dark = |sky| {
            let light = shadows(&land, Air::of(sky, 61.5).sun.truncate(), 1024);
            light.iter().filter(|v| **v < 100).count()
        };
        assert!(dark(Sky::SUNSET) > dark(Sky::DAY));
    }

    #[test]
    fn nights_and_finnish_winter_nights_are_genuinely_dark() {
        let day = Air::of(Sky::DAY, 66.36);
        let night = Air::of(Sky::NIGHT, 66.36);
        let winter_night =
            Air::of(Sky { hour: 2, day_of_year: 355, temp_c: -18, humidity: 75, weather: WeatherKind::Clear }, 66.36);
        let storm_night =
            Air::of(Sky { hour: 2, day_of_year: 355, temp_c: -15, humidity: 95, weather: WeatherKind::Storm }, 66.36);
        assert!(night.dim.truncate().length() < day.dim.truncate().length() * 0.04);
        assert!(night.sunlight.truncate().length() < day.sunlight.truncate().length() * 0.03);
        assert!(winter_night.dim.truncate().length() < night.dim.truncate().length() * 0.5);
        assert!(storm_night.dim.truncate().length() < winter_night.dim.truncate().length());
    }
}
