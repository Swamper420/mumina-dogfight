//! Roads and yards from tools/streets.py. Index line segments by 64 m tiles so
//! the terrain shader can evaluate pavement in metres at any terrain LOD.
use dogfight_rules::land::{Land, Map};
use glam::{Vec2, vec2};

pub const SIDE: u32 = 1024;
const GRID: usize = 512;

fn segments(map: Map) -> &'static [[u8; 12]] {
    let bytes: &[u8] = match map {
        Map::Island => include_bytes!("../../../assets/island/roads.bin"),
        Map::Aavasaksa => include_bytes!("../../../assets/aavasaksa/roads.bin"),
        Map::Toholampi => include_bytes!("../../../assets/toholampi/roads.bin"),
    };
    let (records, tail) = bytes.as_chunks();
    assert!(tail.is_empty());
    records
}

fn segment(r: &[u8; 12]) -> (Vec2, Vec2, f32) {
    let coord = |i: usize| f32::from(i16::from_le_bytes([r[i], r[i + 1]])) * 0.5;
    (vec2(coord(0), coord(2)), vec2(coord(4), coord(6)), f32::from(r[8]) * 0.125)
}

pub fn atlas(map: Map) -> Vec<u8> {
    let mut tiles = vec![Vec::new(); GRID * GRID];
    for r in segments(map) {
        let (a, b, radius) = segment(r);
        // Include shoulders and the antialiasing filter on both sides of tile seams.
        let margin = radius + 9.;
        let tile = |p: Vec2| (p / 64. + 256.).clamp(Vec2::ZERO, Vec2::splat(511.)).as_uvec2();
        let lo = tile(a.min(b) - margin);
        let hi = tile(a.max(b) + margin);
        for z in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                tiles[z as usize * GRID + x as usize].push(r);
            }
        }
    }
    // A header pixel per cell: 24-bit texel offset and an 8-bit count.
    // The remaining pixels hold three RGBA8 texels per segment.
    let mut data = vec![0; SIDE as usize * SIDE as usize * 4];
    let mut cursor = GRID * GRID * 4;
    for (i, tile) in tiles.into_iter().enumerate() {
        if tile.is_empty() {
            continue;
        }
        assert!(tile.len() <= 255);
        let header = (cursor / 4) as u32 | ((tile.len() as u32) << 24);
        data[4 * i..4 * i + 4].copy_from_slice(&header.to_le_bytes());
        for r in tile {
            data[cursor..cursor + 12].copy_from_slice(r);
            cursor += 12;
        }
    }
    data
}

/// Remove trees from buildings, yards and rights of way, including both banks of a road crossing.
pub fn clear(land: &Land, rgba: &mut [u8]) {
    let n = land.points;
    let step = land.map.layout().size / n as f32;
    let half = n as f32 * 0.5;
    for r in segments(land.map) {
        let (a, b, radius) = segment(r);
        let reach = radius + step;
        let cell = |p: Vec2| (p / step + half).clamp(Vec2::ZERO, Vec2::splat(n as f32 - 1.)).as_uvec2();
        let lo = cell(a.min(b) - reach);
        let hi = cell(a.max(b) + reach);
        let ab = b - a;
        for z in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let p = (vec2(x as f32, z as f32) - half) * step;
                let t = ((p - a).dot(ab) / ab.length_squared().max(0.01)).clamp(0., 1.);
                if p.distance_squared(a + t * ab) < reach * reach {
                    rgba[(z as usize * n + x as usize) * 4 + 3] = 0;
                }
            }
        }
    }
    // Sheds and cabins in the woods have no yard, so clear the cells around their corners.
    for &[a, b, c, d, w, depth, ..] in crate::scenery::houses(land.map) {
        let at = vec2(f32::from(i16::from_le_bytes([a, b])), f32::from(i16::from_le_bytes([c, d]))) * 0.5;
        let reach = f32::from(w.max(depth)) * 0.5;
        let cell = |p: Vec2| (p / step + half).clamp(Vec2::ZERO, Vec2::splat(n as f32 - 1.)).as_uvec2();
        let lo = cell(at - reach);
        let hi = cell(at + reach + step);
        for z in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                rgba[(z as usize * n + x as usize) * 4 + 3] = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roads_clear_runways_and_island_water() {
        for map in Map::ALL {
            let field = map.layout();
            let turn = glam::Mat2::from_angle(field.field_turn);
            let island = (map == Map::Island).then(|| map.detailed());
            for record in segments(map) {
                let (a, b, r) = segment(record);
                assert!(r > 0. && record[9] <= 6);
                if record[9] >= 5 {
                    continue;
                }
                for t in [0., 0.25, 0.5, 0.75, 1.] {
                    let p = a.lerp(b, t);
                    let local = turn * (p - vec2(field.field.x, field.field.z));
                    assert!(local.x.abs() > 330. + r || local.y.abs() > 1500. + r);
                    if let Some(land) = &island {
                        assert!(land.ground(p.x, p.y) > 0.);
                    }
                }
            }
        }
    }

    #[test]
    fn roads_and_yards_fit_the_atlas() {
        for map in Map::ALL {
            let data = atlas(map);
            let mut count = 0;
            for header in data[..GRID * GRID * 4].as_chunks::<4>().0 {
                let start = (u32::from_le_bytes(*header) & 0x00ff_ffff) as usize;
                let size = usize::from(header[3]);
                if size > 0 {
                    assert!(start >= GRID * GRID && start + 3 * size <= data.len() / 4);
                    count += size;
                }
            }
            assert!(count >= segments(map).len() && count > 500);
        }
    }
}
