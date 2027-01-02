//! Which pieces of the terrain to draw, and how finely.

use dogfight_rules::land::{Land, Map};
use glam::{Quat, Vec2, Vec3, vec2, vec3};

use super::View;

const LEVELS: usize = 7;
/// Trees along each side of a block, and its metres.
const CELLS: f32 = 16.;

/// Lowest and highest point of every piece, smallest pieces first.
pub struct Pieces {
    size: f32,
    piece: f32,
    tree_spacing: f32,
    levels: Vec<Vec<(f32, f32)>>,
    /// How far the smallest pieces reach.
    pub reach: f32,
}

impl Pieces {
    pub fn new(land: &Land) -> Self {
        let n = land.points / 32;
        let mut first = vec![(f32::MAX, f32::MIN); n * n];
        for (k, h) in land.heights.iter().enumerate() {
            let (i, j) = (k % land.points / 32, k / land.points / 32);
            let piece = &mut first[j * n + i];
            *piece = (piece.0.min(*h), piece.1.max(*h));
        }
        let mut levels = vec![first];
        let piece = land.map.layout().size / n as f32;
        let mut n = n;
        while n > 1 {
            let from = levels.last().expect("there is a first one");
            let half = n / 2;
            let join = |k: usize| {
                let (i, j) = (k % half * 2, k / half * 2);
                let four = [j * n + i, j * n + i + 1, (j + 1) * n + i, (j + 1) * n + i + 1];
                four.iter().fold((f32::MAX, f32::MIN), |(low, high), at| (low.min(from[*at].0), high.max(from[*at].1)))
            };
            let next = (0..half * half).map(join).collect();
            levels.push(next);
            n = half;
        }
        let tree_spacing = if land.map == Map::Island { 13. } else { 8.5 };
        Self { levels, reach: 1000., size: land.map.layout().size, piece, tree_spacing }
    }

    /// Recompute cached `(low, high)` bounds after a heightfield region is deformed.
    pub fn update_region(&mut self, land: &Land, x0: usize, z0: usize, x1: usize, z1: usize) {
        let n0 = land.points / 32;
        let (tx0, tx1) = (x0 / 32, (x1 / 32).min(n0 - 1));
        let (tz0, tz1) = (z0 / 32, (z1 / 32).min(n0 - 1));
        for tj in tz0..=tz1 {
            for ti in tx0..=tx1 {
                let (mut low, mut high) = (f32::MAX, f32::MIN);
                for j in tj * 32..(tj + 1) * 32 {
                    let row = j * land.points;
                    for i in ti * 32..(ti + 1) * 32 {
                        let h = land.heights[row + i];
                        low = low.min(h);
                        high = high.max(h);
                    }
                }
                self.levels[0][tj * n0 + ti] = (low, high);
            }
        }
        let mut n = n0;
        let (mut cx0, mut cx1, mut cz0, mut cz1) = (tx0, tx1, tz0, tz1);
        for level in 1..self.levels.len() {
            let half = n / 2;
            (cx0, cx1, cz0, cz1) = (cx0 / 2, cx1 / 2, cz0 / 2, cz1 / 2);
            for j in cz0..=cz1 {
                for i in cx0..=cx1 {
                    let four = [
                        (j * 2) * n + i * 2,
                        (j * 2) * n + i * 2 + 1,
                        (j * 2 + 1) * n + i * 2,
                        (j * 2 + 1) * n + i * 2 + 1,
                    ];
                    let (mut low, mut high) = (f32::MAX, f32::MIN);
                    for at in four {
                        let (l, h) = self.levels[level - 1][at];
                        low = low.min(l);
                        high = high.max(h);
                    }
                    self.levels[level][j * half + i] = (low, high);
                }
            }
            n = half;
        }
    }

    /// Blocks of trees in sight: corner in cells, spacing in metres, and how far away they are, from 0 to 2.
    /// Those up to `close` metres away come first. Also returns where the other two kinds start.
    pub fn woods(&self, view: &View, close: f32, reach: f32) -> (Vec<[f32; 4]>, [usize; 2]) {
        let n = (self.size / self.piece) as usize;
        let span = self.tree_spacing * CELLS;
        let around = (reach / span).ceil() as i32;
        let middle = (vec2(view.eye.x, view.eye.z) / span).floor();
        let mut lists = [Vec::new(), Vec::new(), Vec::new()];
        for k in 0..(2 * around + 1).pow(2) {
            let (i, j) = (k % (2 * around + 1) - around, k / (2 * around + 1) - around);
            let block = middle + vec2(i as f32, j as f32);
            let center = (block + 0.5) * span;
            let away = center.distance(vec2(view.eye.x, view.eye.z)) - span * 0.71;
            let cell = (center + self.size / 2.) / self.piece;
            if away > reach || cell.min_element() < 0. || cell.max_element() >= n as f32 {
                continue;
            }
            let (low, high) = self.levels[0][cell.y as usize * n + cell.x as usize];
            let at = vec3(center.x, f32::midpoint(low, high), center.y);
            if high < 1. || !view.sees(at, span + (high - low) / 2.) {
                continue;
            }
            // From high above nobody sees the branches.
            let over = away.max(0.).hypot(view.eye.y - high);
            let level = if view.eye.y > high && over > close || away > close { 1 } else { 0 };
            let level = if away > (reach * 0.28).min(1150.) { 2 } else { level };
            lists[level].push([block.x * CELLS, block.y * CELLS, self.tree_spacing, level as f32]);
        }
        let starts = [lists[0].len(), lists[0].len() + lists[1].len()];
        (lists.concat(), starts)
    }

    /// Blocks whose trees may throw a shadow into the picture, around the middle of the wide shadow
    /// map.
    pub fn shades(&self, view: &View, middle: Vec3) -> Vec<[f32; 4]> {
        let span = self.tree_spacing * CELLS;
        let around = (super::WIDE_REACH / span) as i32 + 1;
        let n = (self.size / self.piece) as usize;
        let from = (vec2(middle.x, middle.z) / span).floor();
        let mut out = Vec::new();
        for (j, i) in (-around..=around).flat_map(|j| (-around..=around).map(move |i| (j, i))) {
            let block = from + vec2(i as f32, j as f32);
            let center = (block + 0.5) * span;
            let cell = (center + self.size / 2.) / self.piece;
            if cell.min_element() < 0. || cell.max_element() >= n as f32 {
                continue;
            }
            let (low, high) = self.levels[0][cell.y as usize * n + cell.x as usize];
            let at = vec3(center.x, f32::midpoint(low, high), center.y);
            if high >= 1. && view.sees(at, span + (high - low) / 2.) {
                out.push([block.x * CELLS, block.y * CELLS, self.tree_spacing, 0.]);
            }
        }
        out
    }

    /// Corner, size and reach of each piece in sight, the nearest first.
    pub fn choose(&self, view: &View) -> Vec<[f32; 4]> {
        let mut out = Vec::new();
        self.look(view, LEVELS - 1, 0, 0, &mut out);
        let eye = vec2(view.eye.x, view.eye.z);
        let away = |p: &[f32; 4]| (vec2(p[0], p[1]) + p[2] / 2.).distance_squared(eye);
        out.sort_by(|a, b| away(a).total_cmp(&away(b)));
        out
    }

    fn reach_of(&self, level: usize) -> f32 {
        self.reach * (1 << level) as f32
    }

    /// False when it is too far away for this level.
    fn look(&self, view: &View, level: usize, i: usize, j: usize, out: &mut Vec<[f32; 4]>) -> bool {
        let size = self.piece * (1 << level) as f32;
        let corner = vec2(i as f32, j as f32) * size - Vec2::splat(self.size / 2.);
        let n = (self.size / size) as usize;
        let (low, high) = self.levels[level][j * n + i];
        let least = vec3(corner.x, low, corner.y);
        let most = vec3(corner.x + size, high, corner.y + size);
        let near = view.eye.clamp(least, most).distance(view.eye);
        if level + 1 < LEVELS && near > self.reach_of(level) {
            return false;
        }
        // Nothing but sea, or behind the player.
        if high < -4. || !view.sees((least + most) / 2., (most - least).length() / 2.) {
            return true;
        }
        if level == 0 || near > self.reach_of(level - 1) {
            out.push([corner.x, corner.y, size, self.reach_of(level)]);
            return true;
        }
        for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            if !self.look(view, level - 1, i * 2 + di, j * 2 + dj, out) {
                // Its shape is that of this level, only in a smaller piece.
                let half = size / 2.;
                let at = corner + vec2(di as f32, dj as f32) * half;
                out.push([at.x, at.y, half, self.reach_of(level - 1)]);
            }
        }
        true
    }
}

impl View {
    /// Look up, to the left, and lean to the left, by radians.
    pub fn turn(&mut self, by: Vec3) {
        let turn = Quat::from_axis_angle(self.right(), by.x)
            * Quat::from_axis_angle(self.up, by.y)
            * Quat::from_axis_angle(-self.forward, by.z);
        self.forward = (turn * self.forward).normalize();
        self.up = (turn * self.up).normalize();
    }

    /// Is any of this ball on the screen?
    pub fn sees(&self, at: Vec3, radius: f32) -> bool {
        let near = at - self.eye;
        let deep = near.dot(self.forward);
        if deep < -radius {
            return false;
        }
        let tall = (self.fov / 2.).tan();
        let wide = tall * self.wide;
        let inside = |across: f32, slope: f32| across.abs() - deep * slope <= radius * slope.hypot(1.);
        inside(near.dot(self.right()), wide) && inside(near.dot(self.up), tall)
    }
}
