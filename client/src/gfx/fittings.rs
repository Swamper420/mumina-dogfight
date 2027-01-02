//! Finds its way around the planes when the game starts: where nozzles, canopies, wings and fins
//! are, for the paint and the insides in `model.wgsl`. Also mounts small parts on them that the
//! models lack: antennas, probes, and wicks that lead static electricity away.

use dogfight_rules::planes::Plane;
use glam::{Vec3, vec3};

use super::assets::Corner;

const PAINT: i16 = 0;
const METAL: i16 = 1;
const BLACK: i16 = 2;
const GLASS: i16 = 3;

/// Planes with two seats.
const CREWS: [&str; 2] = ["F-14", "MiG-31"];

struct Airframe<'a> {
    corners: &'a mut Vec<Corner>,
    first: usize,
    scale: f32,
}

fn short(v: f32) -> i16 {
    (v.clamp(-1., 1.) * 32_767.) as i16
}

fn tiny(v: f32) -> i8 {
    (v.clamp(-1., 1.) * 127.).round() as i8
}

/// Where a line through `(u, v)` meets a triangle, seen along the third axis.
fn pierce(t: [Vec3; 3], axis: usize, u: f32, v: f32) -> Option<f32> {
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let [a, b, c] = t.map(|p| (p[i] - u, p[j] - v));
    let area = |p: (f32, f32), q: (f32, f32)| p.0 * q.1 - p.1 * q.0;
    let w = [area(b, c), area(c, a), area(a, b)];
    let sum = w[0] + w[1] + w[2];
    let inside = w.iter().all(|w| *w >= 0.) || w.iter().all(|w| *w <= 0.);
    (inside && sum.abs() > 1e-6).then(|| (0..3).map(|k| t[k][axis] * w[k]).sum::<f32>() / sum)
}

impl Airframe<'_> {
    fn at(&self, corner: &Corner) -> Vec3 {
        vec3(f32::from(corner.at[0]), f32::from(corner.at[1]), f32::from(corner.at[2])) / 32_767. * self.scale
    }

    /// Triangles, with the place of their first corner in the list.
    fn triangles(&self) -> impl Iterator<Item = (usize, [Vec3; 3])> + '_ {
        let all = self.corners[self.first..].as_chunks::<3>().0;
        all.iter().enumerate().map(|(k, t)| (self.first + k * 3, [self.at(&t[0]), self.at(&t[1]), self.at(&t[2])]))
    }

    /// The highest or lowest point of the skin here, and a corner of what is there.
    fn skin(&self, x: f32, z: f32, top: bool) -> Option<(f32, usize)> {
        let better = |a: f32, b: f32| if top { a > b } else { a < b };
        let mut best: Option<(f32, usize)> = None;
        for (k, t) in self.triangles() {
            if let Some(y) = pierce(t, 1, z, x)
                && best.is_none_or(|(old, _)| better(y, old))
            {
                best = Some((y, k));
            }
        }
        best
    }

    /// The longest stretch along the plane that is painted at this place across it. Wings and
    /// tailplanes are not one.
    fn chord(&self, axis: usize, places: impl Fn(f32) -> (f32, f32)) -> Option<(f32, f32)> {
        let step = self.scale / 100.;
        let mut best: Option<(f32, f32)> = None;
        let mut now: Option<(f32, f32)> = None;
        for k in -100..=101 {
            let z = k as f32 * step;
            let (a, b) = places(z);
            let there = self.triangles().any(|(k, t)| {
                self.corners[k].at[3] == PAINT
                    && self.corners[k].normal[axis].unsigned_abs() > 80
                    && pierce(t, axis, a, b).is_some()
            });
            now = there.then(|| (now.map_or(z, |(from, _)| from), z));
            if let Some((from, to)) = now
                && best.is_none_or(|(a, b)| to - from > b - a)
            {
                best = now;
            }
        }
        best
    }

    /// Tell the shader where things are. Parts without a hinge have room for it.
    fn mark(&mut self, plane: &Plane) {
        let scale = self.scale;
        let wing = plane.tip.x * 0.60;
        let mid = |range: Option<(f32, f32)>| range.map_or(0., |(a, b)| f32::midpoint(a, b));
        let badge = mid(self.chord(1, |z| (z, wing)));
        let top = self.corners[self.first..].iter().map(|c| c.at[1]).max().unwrap_or(0);
        let high = f32::from(top) / 32_767. * scale * 0.42;
        // Fins lean outwards, so any place across will do.
        let number = mid(self.chord(0, |z| (high, z)));
        let glass: Vec<Vec3> =
            self.corners[self.first..].iter().filter(|c| c.at[3] == GLASS).map(|c| self.at(c)).collect();
        let (low, most) = glass.iter().fold((Vec3::MAX, Vec3::MIN), |(low, most), p| (low.min(*p), most.max(*p)));
        let crew = if CREWS.iter().any(|name| plane.name.starts_with(name)) { 0.2 } else { 0.1 };
        for k in self.first..self.corners.len() {
            let at = self.at(&self.corners[k]);
            // All corners of a triangle belong to the same side.
            let t = self.first + (k - self.first) / 3 * 3;
            let side = (0..3).map(|i| self.at(&self.corners[t + i]).x).sum::<f32>();
            let corner = &mut self.corners[k];
            corner.normal[3] = tiny(badge / scale);
            corner.axis[3] = tiny(number / scale);
            if corner.moves != [0; 4] || corner.hinge[3] != 0 {
                continue;
            }
            corner.axis[..3].fill(0);
            corner.hinge = match corner.at[3] {
                PAINT | METAL | BLACK => {
                    let n = plane.nozzle / scale;
                    let x = if side < 0. { -n.x } else { n.x };
                    let behind = at.z > plane.nozzle.z - 5.;
                    [short(x), short(n.y), short(n.z), if behind { short(plane.nozzle_radius / scale) } else { 0 }]
                }
                GLASS => [short(crew), short(most.y / scale), short(low.z / scale), short(most.z / scale)],
                _ => [0; 4],
            };
        }
    }

    /// A flat blade with both sides, held by what is at `on` and moving along with it.
    fn blade(&mut self, on: usize, outline: [Vec3; 4], material: i16) {
        let from = self.corners[on];
        let moves = from.moves != [0; 4];
        let n = (outline[1] - outline[0]).cross(outline[2] - outline[0]).normalize_or(Vec3::X);
        for (n, order) in [(n, [0, 1, 2, 0, 2, 3]), (-n, [0, 2, 1, 0, 3, 2])] {
            for k in order {
                let p = outline[k] / self.scale;
                self.corners.push(Corner {
                    at: [short(p.x), short(p.y), short(p.z), material],
                    normal: [tiny(n.x), tiny(n.y), tiny(n.z), 0],
                    hinge: if moves { from.hinge } else { [0; 4] },
                    axis: if moves { from.axis } else { [0; 4] },
                    moves: from.moves,
                });
            }
        }
    }

    /// Two crossed blades that look like a thin rod.
    fn rod(&mut self, on: usize, from: Vec3, to: Vec3, half: f32) {
        let way = (to - from).normalize_or(Vec3::Z);
        let a = way.any_orthonormal_vector() * half;
        let b = way.cross(a);
        for side in [a, b] {
            self.blade(on, [from - side, from + side, to + side * 0.4, to - side * 0.4], BLACK);
        }
    }

    fn mount(&mut self, plane: &Plane) {
        let nose = plane.nose;
        // Radio antennas on the spine and the belly.
        for (part, top, tall) in [(-0.12, true, 0.34), (0.12, true, 0.24), (-0.42, false, 0.26), (-0.05, false, 0.30)] {
            let z = -nose * part;
            let Some((y, on)) = self.skin(0.01, z, top) else { continue };
            if self.corners[on].at[3] == GLASS || self.corners[on].moves != [0; 4] {
                continue;
            }
            let up = if top { 1. } else { -1. };
            let p = |along: f32, high: f32| vec3(0., y + up * high, z + along);
            self.blade(on, [p(-0.22, -0.05), p(0.2, -0.05), p(0.24, tall), p(0.06, tall)], PAINT);
        }
        // Probes that feel the air on both sides of the nose.
        let z = nose * 0.80;
        if let Some((high, on)) = self.skin(0.01, z, true)
            && let Some((low, _)) = self.skin(0.01, z, false)
        {
            let y = f32::midpoint(high, low);
            let wide = self.triangles().filter_map(|(_, t)| pierce(t, 0, y, z)).fold(0., f32::max);
            for side in [-1., 1.] {
                let foot = vec3(side * (wide - 0.02), y, z);
                let elbow = foot + vec3(side * 0.13, -0.02, -0.03);
                self.rod(on, foot, elbow, 0.022);
                self.rod(on, elbow + Vec3::Z * 0.05, elbow - Vec3::Z * 0.36, 0.017);
            }
        }
        // Wicks along the trailing edges of the wings.
        for part in [0.70, 0.79, 0.88, 0.96] {
            for side in [-1., 1.] {
                let x = plane.tip.x * part * side;
                let mut edge: Option<(Vec3, usize)> = None;
                for step in -50..=50 {
                    let z = plane.tip.z + step as f32 * 0.06;
                    if let Some((y, on)) = self.skin(x, z, true)
                        && y < plane.tip.y + 1.
                    {
                        edge = Some((vec3(x, y, z), on));
                    }
                }
                if let Some((at, on)) = edge {
                    self.rod(on, at - vec3(0., 0.01, 0.05), at + vec3(0., -0.02, 0.32), 0.012);
                }
            }
        }
    }
}

/// Works on the last model in the list.
pub fn fit(corners: &mut Vec<Corner>, first: usize, scale: f32, plane: &Plane) {
    let mut frame = Airframe { corners, first, scale };
    frame.mount(plane);
    frame.mark(plane);
}

#[cfg(test)]
mod tests {
    use dogfight_rules::planes::PLANES;

    use super::*;

    #[test]
    fn every_plane_knows_its_nozzles_canopy_wings_and_fins() {
        let (corners, models) = crate::gfx::assets::models();
        for (plane, model) in PLANES.iter().zip(&models) {
            let mine = &corners[model.first as usize..][..model.count as usize];
            let metres = |v: i16| f32::from(v) / 32_767. * model.scale;
            let still = |material: i16| mine.iter().filter(move |c| c.at[3] == material && c.moves == [0; 4]);
            let nozzle = still(METAL).find(|c| c.hinge[3] > 0).expect(plane.name);
            assert!((metres(nozzle.hinge[2]) - plane.nozzle.z).abs() < 0.01, "{}", plane.name);
            assert!((metres(nozzle.hinge[3]) - plane.nozzle_radius).abs() < 0.01, "{}", plane.name);
            // The canopy is in front of the middle.
            let glass = still(GLASS).next().expect(plane.name);
            assert!(glass.hinge[2] < glass.hinge[3] && metres(glass.hinge[2]) < 0., "{}", plane.name);
            // Badges lie on the wings, and numbers on the fins at the back.
            let badge = f32::from(mine[0].normal[3]) / 127. * model.scale;
            let number = f32::from(mine[0].axis[3]) / 127. * model.scale;
            assert!((badge - plane.tip.z).abs() < 4., "{} {badge}", plane.name);
            assert!(number > 2., "{} {number}", plane.name);
        }
    }
}
