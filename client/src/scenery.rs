//! Ships, hangars and towns, which only stand around.

use dogfight_rules::land::{Land, Map};
use dogfight_rules::message::Weapon;
use glam::{Quat, Vec3, vec3};

use crate::effects::{AirframeState, Effects};
use crate::gfx::Thing;
use crate::gfx::assets::{
    BOAT, BOX, BUILDINGS, CAR, CARRIER, CHURCH, CLOSE_BUILDINGS, CLOSE_ROWAN, CONTAINER, DOCK, FENCE, HANGAR, HAY_BALE,
    HEDGE, LAMP_POST, LEG, LOOKOUT, MAST, Model, PARTS, PIER, POWER_POLE, Part, RADAR_PANEL, RIVITALO, ROTOR, ROWAN,
    RUIN_HANGAR, RUIN_HOUSE, SPAN, TANKER, TOWER, TRUCK, WINDSOCK, WOODPILE,
};
use dogfight_rules::planes::plane;

/// The flattest places near the sea, where people live.
pub fn towns(land: &Land) -> Vec<Vec3> {
    if land.map == Map::Aavasaksa {
        // Ylitornio, Övertorneå and the settlement by the border crossing.
        return vec![vec3(2010., 0., 1550.), vec3(1100., 0., -5900.), vec3(3360., 0., -4850.)];
    }
    if land.map == Map::Toholampi {
        // Town centre, Laitala and Määttälä.
        return vec![vec3(570., 0., -850.), vec3(-3831., 0., -5243.), vec3(2990., 0., 5534.)];
    }
    include_bytes!("../../assets/island/towns.bin")
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[a, b, c, d]| vec3(f32::from(i16::from_le_bytes([a, b])), 0., f32::from(i16::from_le_bytes([c, d]))))
        .collect()
}

/// Plots from tools/streets.py: x and z in half metres, width, depth, height, turn, style and seed.
pub fn houses(map: Map) -> &'static [[u8; 10]] {
    let bytes: &[u8] = match map {
        Map::Island => include_bytes!("../../assets/island/houses.bin"),
        Map::Aavasaksa => include_bytes!("../../assets/aavasaksa/houses.bin"),
        Map::Toholampi => include_bytes!("../../assets/toholampi/houses.bin"),
    };
    let (records, tail) = bytes.as_chunks();
    assert!(tail.is_empty());
    records
}

pub fn stand(land: &Land, models: &[Model]) -> Vec<(usize, Thing)> {
    let mut all = Vec::new();
    let layout = land.map.layout();
    if layout.carriers {
        for (base, turn) in layout.bases.iter().zip(layout.turns) {
            // The keel is under water.
            let at = *base - Vec3::Y * 5.5;
            let stretch = Vec3::splat(models[CARRIER].scale);
            let ship = Quat::from_rotation_y(turn);
            all.push((CARRIER, Thing::new(at, ship, stretch, Vec3::ONE)));
            // Behind the catapults, noses towards the middle.
            for (k, (x, z, way)) in
                [(-6., 14., -0.6), (-6., 31., -0.6), (-6., 48., -0.6), (6.5, 40., 0.6), (6.5, 57., 0.6)]
                    .into_iter()
                    .enumerate()
            {
                let number = [1, 3, 1, 3, 1][k];
                park(&mut all, models, number, *base + ship * vec3(x, 11.4, z), ship * Quat::from_rotation_y(way));
            }
            truck(&mut all, *base + ship * vec3(9.5, 11.4, 14.), ship, 0.55, vec3(0.50, 0.36, 0.05));
        }
    }
    let field = Quat::from_rotation_y(layout.field_turn);
    let grey = vec3(0.34, 0.36, 0.36);
    for i in 0..6 {
        let at = layout.field + field * vec3(292., 0., -330. + i as f32 * 132.);
        for side in [-19.5, 19.5] {
            let paint = vec3(0.20, 0.23, 0.19) * (0.75 + 0.07 * i as f32);
            all.push((HANGAR, Thing::new(at + field * vec3(0., 0., side), field, vec3(52., 17., 38.), paint)));
        }
    }
    apron(land, models, &mut all, layout.field, field);
    // The tower.
    let tower = layout.field + field * vec3(150., 0., -560.);
    all.push((TOWER, Thing::new(tower, field, vec3(14., 39., 14.), grey)));

    let walls = if land.map == Map::Island {
        [
            vec3(0.62, 0.56, 0.46),
            vec3(0.55, 0.40, 0.30),
            vec3(0.66, 0.65, 0.62),
            vec3(0.42, 0.44, 0.47),
            vec3(0.60, 0.50, 0.34),
        ]
    } else {
        // Authentic Finnish pigments: deep matte punamulta red, warm keltamulta ochre,
        // crisp Nordic white, muted Nordic blue-grey, and Nordic sage/spruce grey.
        [
            vec3(0.42, 0.085, 0.062),
            vec3(0.66, 0.49, 0.16),
            vec3(0.78, 0.77, 0.73),
            vec3(0.32, 0.40, 0.45),
            vec3(0.42, 0.46, 0.39),
        ]
    };
    const RIVITALO_PAINTS: [Vec3; 5] = [
        vec3(0.76, 0.75, 0.71), // warm Nordic white
        vec3(0.68, 0.60, 0.44), // pale ochre / sand
        vec3(0.36, 0.43, 0.48), // muted slate-blue
        vec3(0.45, 0.49, 0.43), // Nordic sage / spruce grey
        vec3(0.46, 0.16, 0.12), // muted terracotta-red
    ];
    if land.map == Map::Aavasaksa {
        // The Torne crossing, from Finlandsvägen to Tullitie. Deck and concrete piers.
        let middle = vec3(2752., 0., -4920.);
        let half = vec3(245., 0., 80.);
        crossing(land, &mut all, middle - half, middle + half, 12.);
        // Observation tower at the summit.
        let top = vec3(4510., land.ground(4510., -7000.), -7000.);
        all.push((LOOKOUT, Thing::new(top, Quat::IDENTITY, vec3(9., 16., 9.), walls[1])));
    }
    if land.map == Map::Toholampi {
        toholampi(land, models, &mut all, &walls, grey);
    }
    let (gardens, bridges): (&[u8], &[u8]) = match land.map {
        Map::Island => (include_bytes!("../../assets/island/gardens.bin"), &[]),
        Map::Aavasaksa => {
            (include_bytes!("../../assets/aavasaksa/gardens.bin"), include_bytes!("../../assets/aavasaksa/bridges.bin"))
        }
        Map::Toholampi => {
            (include_bytes!("../../assets/toholampi/gardens.bin"), include_bytes!("../../assets/toholampi/bridges.bin"))
        }
    };
    let coord = |a, b| f32::from(i16::from_le_bytes([a, b]));
    for &[a, b, c, d, e, f, g, h] in bridges.as_chunks::<8>().0 {
        let start = vec3(coord(a, b), 0., coord(c, d));
        let end = vec3(coord(e, f), 0., coord(g, h));
        crossing(land, &mut all, start, end, 10.);
    }
    for &[a, b, c, d, w, depth, h, yaw, style, seed] in houses(land.map) {
        let (x, z) = (coord(a, b) * 0.5, coord(c, d) * 0.5);
        let turn = Quat::from_rotation_y(f32::from(yaw) * std::f32::consts::TAU / 256.);
        let size = vec3(f32::from(w), f32::from(h), f32::from(depth));
        // A level sill and a deep foundation follow the grade across the footprint.
        let mut low = land.ground(x, z);
        let mut high = low;
        for sign in [-1., 1.] {
            let offset = turn * vec3(size.x, 0., size.z * sign) * 0.5;
            for side in [-offset, offset] {
                let ground = land.ground(x + side.x, z + side.z);
                low = low.min(ground);
                high = high.max(ground);
            }
        }
        // On steep ground the uphill side is dug in, or the foundation would end above the downhill side.
        let at = vec3(x, (low * 0.4 + high * 0.6).min(low + size.y * 0.38) + 0.08, z);
        let variation = f32::from(seed) * 0.618034;
        if let Some((rw, rdepth, rh, extra_yaw)) = rivitalo_dims(land.map, style, size.x, size.z, size.y) {
            let color = RIVITALO_PAINTS[usize::from(seed) % RIVITALO_PAINTS.len()];
            let rturn = turn * Quat::from_rotation_y(extra_yaw);
            let mut row = Thing::new(at, rturn, vec3(rw, rh, rdepth), color * (0.86 + 0.16 * variation.fract()));
            row.state[2] = f32::from(style);
            row.state[3] = variation;
            all.push((RIVITALO, row));
            continue;
        }
        let color = if land.map == Map::Island {
            match style {
                3 if seed % 4 != 0 => walls[0],
                4 => [vec3(0.31, 0.38, 0.42), walls[2], vec3(0.25, 0.32, 0.26)][usize::from(seed % 3)],
                2 | 5 => [vec3(0.38, 0.17, 0.095), walls[2], vec3(0.57, 0.46, 0.31)][usize::from(seed % 3)],
                _ => walls[usize::from(seed / 5 % 5)],
            }
        } else {
            match style {
                // True rural Finnish barns: deep punamulta red or weathered silver-grey lato timber.
                3 => [walls[0], walls[0], walls[0], vec3(0.31, 0.30, 0.28)][usize::from(seed % 4)],
                4 => [vec3(0.31, 0.38, 0.42), walls[2], vec3(0.30, 0.34, 0.31)][usize::from(seed % 3)],
                // Authentic Finnish apartment tones (warm buff/muted red brick, precast grey-cream, soft ochre-grey).
                5 => [vec3(0.48, 0.26, 0.20), vec3(0.68, 0.67, 0.63), vec3(0.59, 0.54, 0.44)][usize::from(seed % 3)],
                2 => [vec3(0.44, 0.22, 0.16), walls[2], vec3(0.60, 0.52, 0.39)][usize::from(seed % 3)],
                _ => walls[usize::from(seed / 5 % 5)],
            }
        };
        let shade =
            if land.map == Map::Island { 0.62 + 0.34 * variation.fract() } else { 0.78 + 0.22 * variation.fract() };
        let mut house = Thing::new(at, turn, size, color * shade);
        house.state[2] = f32::from(style);
        house.state[3] = variation;
        all.push((BUILDINGS[usize::from(style)], house));
    }
    // Garden plants and close-up props are last so damage queries can skip them.
    for &[a, b, c, d, size, yaw, hedge, seed] in gardens.as_chunks::<8>().0 {
        let (x, z) = (coord(a, b), coord(c, d));
        let at = vec3(x, land.ground(x, z), z);
        let turn = Quat::from_rotation_y(f32::from(yaw) * std::f32::consts::TAU / 256.);
        let v = f32::from(seed) / 255.;
        let color = vec3(0.038, 0.077, 0.016).lerp(vec3(0.145, 0.188, 0.046), v);
        let length = f32::from(size);
        if hedge == 1 {
            all.push((HEDGE, Thing::new(at, turn, vec3(length, 1.3 + v, 1.8), color * 0.68)));
        } else {
            let width = length * (0.47 + 0.27 * v);
            all.push((ROWAN, Thing::new(at, turn, vec3(width, length, width), color)));
        }
    }
    scatter_close_props(land, models, &mut all);
    all
}

fn rivitalo_dims(map: Map, style: u8, w: f32, depth: f32, h: f32) -> Option<(f32, f32, f32, f32)> {
    if map == Map::Island || style != 3 || h > 8.5 {
        return None;
    }
    let (lw, ld, extra_yaw) = if w >= depth { (w, depth, 0.) } else { (depth, w, std::f32::consts::FRAC_PI_2) };
    if lw >= 20. && lw >= ld * 2.15 && (6.5..=15.5).contains(&ld) {
        Some((lw, ld, h.clamp(4.2, 6.2), extra_yaw))
    } else {
        None
    }
}

fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn dry_flat(land: &Land, x: f32, z: f32, max_slope: f32) -> Option<f32> {
    let h = land.ground(x, z);
    if h < 1.2 {
        return None;
    }
    let d = 2.5;
    let h_max =
        h.max(land.ground(x + d, z)).max(land.ground(x - d, z)).max(land.ground(x, z + d)).max(land.ground(x, z - d));
    let h_min =
        h.min(land.ground(x + d, z)).min(land.ground(x - d, z)).min(land.ground(x, z + d)).min(land.ground(x, z - d));
    (h_max - h_min <= max_slope).then_some(h)
}

fn runway_clear(land: &Land, x: f32, z: f32) -> bool {
    let layout = land.map.layout();
    let check = |base: Vec3, turn: f32, hx: f32, hz: f32| {
        let (s, c) = turn.sin_cos();
        let dx = x - base.x;
        let dz = z - base.z;
        let lx = dx * c - dz * s;
        let lz = dx * s + dz * c;
        lx.abs() > hx || lz.abs() > hz
    };
    if !check(layout.field, layout.field_turn, 360., 1560.) {
        return false;
    }
    if !layout.carriers {
        for (base, turn) in layout.bases.iter().zip(layout.turns) {
            if !check(*base, turn, 260., 1200.) {
                return false;
            }
        }
    }
    true
}

fn facing_neg_z(dir: Vec3) -> Quat {
    Quat::from_rotation_y((-dir.x).atan2(-dir.z))
}

fn scatter_close_props(land: &Land, models: &[Model], all: &mut Vec<(usize, Thing)>) {
    use std::collections::HashSet;

    const CAR_PAINTS: [Vec3; 7] = [
        vec3(0.46, 0.48, 0.50), // silver
        vec3(0.11, 0.12, 0.14), // charcoal
        vec3(0.06, 0.11, 0.22), // navy
        vec3(0.32, 0.05, 0.05), // dark red
        vec3(0.72, 0.72, 0.69), // white
        vec3(0.07, 0.18, 0.11), // forest green
        vec3(0.24, 0.29, 0.34), // slate blue
    ];
    let coord = |a, b| f32::from(i16::from_le_bytes([a, b]));
    let car_scale = Vec3::splat(models[CAR].scale);
    let lamp_scale = Vec3::splat(models[LAMP_POST].scale);
    let bale_scale = Vec3::splat(models[HAY_BALE].scale);
    let dock_scale = Vec3::splat(models[DOCK].scale);
    let wood_scale = Vec3::splat(models[WOODPILE].scale);
    let pole_scale = Vec3::splat(models[POWER_POLE].scale);
    let fence_scale = Vec3::splat(models[FENCE].scale);
    let sock_scale = Vec3::splat(models[WINDSOCK].scale);
    let town_list = towns(land);
    let layout = land.map.layout();

    // 1. Parked cars (residential driveways + shop/flats aprons) and firewood racks (rural cottages).
    for (idx, &[a, b, c, d, w, depth, _h, yaw, style, seed]) in houses(land.map).iter().enumerate() {
        let (x, z) = (coord(a, b) * 0.5, coord(c, d) * 0.5);
        let turn = Quat::from_rotation_y(f32::from(yaw) * std::f32::consts::TAU / 256.);
        let (fw, fd) = (f32::from(w), f32::from(depth));
        let h0 = hash_u32(idx as u32 ^ (u32::from(seed).wrapping_mul(2_654_435_761)));
        match style {
            0..=2 => {
                if h0 % 100 < 28 {
                    let side = if (h0 >> 8) & 1 == 0 { 1. } else { -1. };
                    let off = turn * vec3(side * (fw * 0.30).max(2.3), 0., -(fd * 0.64 + 3.2));
                    let (cx, cz) = (x + off.x, z + off.z);
                    if runway_clear(land, cx, cz)
                        && let Some(cy) = dry_flat(land, cx, cz, 1.1)
                    {
                        let jitter = ((h0 >> 16) % 100) as f32 / 100. * 0.12 - 0.06;
                        let car_turn = turn * Quat::from_rotation_y(jitter);
                        let paint = CAR_PAINTS[((h0 >> 24) as usize) % CAR_PAINTS.len()];
                        all.push((CAR, Thing::new(vec3(cx, cy, cz), car_turn, car_scale, paint)));
                    }
                }
                if style <= 1 && (h0.wrapping_mul(37)) % 100 < 20 {
                    let side = if (h0 >> 12) & 1 == 0 { 1. } else { -1. };
                    let off = turn * vec3(side * (fw * 0.5 + 2.3), 0., fd * 0.18);
                    let (wx, wz) = (x + off.x, z + off.z);
                    if runway_clear(land, wx, wz)
                        && let Some(wy) = dry_flat(land, wx, wz, 1.0)
                    {
                        let wturn = turn * Quat::from_rotation_y(side * std::f32::consts::FRAC_PI_2);
                        all.push((WOODPILE, Thing::new(vec3(wx, wy, wz), wturn, wood_scale, Vec3::ONE)));
                    }
                }
            }
            5 | 6 => {
                let count = 2 + ((h0 >> 8) % 3) as usize;
                let span = (count as f32 - 1.) * 3.1;
                for k in 0..count {
                    let lx = -span * 0.5 + k as f32 * 3.1;
                    let off = turn * vec3(lx, 0., -(fd * 0.5 + 6.4));
                    let (cx, cz) = (x + off.x, z + off.z);
                    if runway_clear(land, cx, cz)
                        && let Some(cy) = dry_flat(land, cx, cz, 1.0)
                    {
                        let hk = hash_u32(h0.wrapping_add(k as u32 * 131));
                        let jitter = (hk % 100) as f32 / 100. * 0.08 - 0.04;
                        let car_turn = turn * Quat::from_rotation_y(jitter);
                        let paint = CAR_PAINTS[((hk >> 8) as usize) % CAR_PAINTS.len()];
                        all.push((CAR, Thing::new(vec3(cx, cy, cz), car_turn, car_scale, paint)));
                    }
                }
            }
            _ => {}
        }
        // Timber yard fence bordering ~25% of residential cottages & true rural barns (keep rivitalo terraces clear).
        if matches!(style, 0 | 1 | 3)
            && rivitalo_dims(land.map, style, fw, fd, f32::from(_h)).is_none()
            && (h0.wrapping_mul(53)) % 100 < 25
        {
            let slot = (h0 >> 18) % 3;
            let (off, fturn) = match slot {
                0 => (turn * vec3(0., 0., fd * 0.5 + 3.4), turn),
                1 => (
                    turn * vec3(-(fw * 0.5 + 3.6), 0., fd * 0.25),
                    turn * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                ),
                _ => (
                    turn * vec3(fw * 0.5 + 3.6, 0., fd * 0.25),
                    turn * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                ),
            };
            let (fx, fz) = (x + off.x, z + off.z);
            if runway_clear(land, fx, fz)
                && let Some(fy) = dry_flat(land, fx, fz, 1.4)
            {
                all.push((FENCE, Thing::new(vec3(fx, fy, fz), fturn, fence_scale, Vec3::ONE)));
            }
        }
    }

    // 2. Streetlamps along major town roads (kind 2/3) and bridge approaches, plus rural highway power poles.
    let roads = roads_bin(land.map);
    let mut lamp_cells: HashSet<(i32, i32)> = HashSet::new();
    let mut pole_cells: HashSet<(i32, i32)> = HashSet::new();
    let near_lit_area = |x: f32, z: f32| {
        if town_list.iter().any(|t| (t.x - x).powi(2) + (t.z - z).powi(2) < 1150. * 1150.) {
            return true;
        }
        land.map == Map::Aavasaksa && (x - 2752.).powi(2) + (z + 4920.).powi(2) < 520. * 520.
    };
    let in_dense_town = |x: f32, z: f32| town_list.iter().any(|t| (t.x - x).powi(2) + (t.z - z).powi(2) < 480. * 480.);
    let mut lamps_added = 0usize;
    let mut poles_added = 0usize;
    for r in roads.as_chunks::<12>().0 {
        if lamps_added >= 900 && poles_added >= 350 {
            break;
        }
        let kind = r[9];
        if kind != 2 && kind != 3 {
            continue;
        }
        let a = vec3(coord(r[0], r[1]) * 0.5, 0., coord(r[2], r[3]) * 0.5);
        let b = vec3(coord(r[4], r[5]) * 0.5, 0., coord(r[6], r[7]) * 0.5);
        let ab = b - a;
        let len = ab.length();
        if len < 14. {
            continue;
        }
        let dir = ab / len;
        let perp = vec3(-dir.z, 0., dir.x);
        let radius = f32::from(r[8]) * 0.125;
        let mid = (a + b) * 0.5;
        if lamps_added < 900 && near_lit_area(mid.x, mid.z) {
            let step = 56.;
            let mut s = step * 0.4;
            while s < len - 6. && lamps_added < 900 {
                let p = a + dir * s;
                let side = if (s as i32) % 2 == 0 { 1. } else { -1. };
                let lp = p + perp * (side * (radius + 2.0));
                let cell = ((lp.x / 44.).floor() as i32, (lp.z / 44.).floor() as i32);
                if lamp_cells.insert(cell)
                    && runway_clear(land, lp.x, lp.z)
                    && let Some(ly) = dry_flat(land, lp.x, lp.z, 1.5)
                {
                    let turn = facing_neg_z(-perp * side);
                    all.push((LAMP_POST, Thing::new(vec3(lp.x, ly, lp.z), turn, lamp_scale, Vec3::ONE)));
                    lamps_added += 1;
                }
                s += step;
            }
        }
        if poles_added < 350 && kind == 3 {
            let step = 85.;
            let mut s = step * 0.35;
            while s < len - 8. && poles_added < 350 {
                let p = a + dir * s;
                if !in_dense_town(p.x, p.z) {
                    let pp = p + perp * (radius + 5.6);
                    let cell = ((pp.x / 68.).floor() as i32, (pp.z / 68.).floor() as i32);
                    if pole_cells.insert(cell)
                        && runway_clear(land, pp.x, pp.z)
                        && let Some(py) = dry_flat(land, pp.x, pp.z, 2.2)
                    {
                        let turn = facing_neg_z(perp);
                        all.push((POWER_POLE, Thing::new(vec3(pp.x, py, pp.z), turn, pole_scale, Vec3::ONE)));
                        poles_added += 1;
                    }
                }
                s += step;
            }
        }
    }

    // 2b. Airfield windsocks beside the shared runway and each inland base strip.
    let field_turn = Quat::from_rotation_y(layout.field_turn);
    let sock_at = layout.field + field_turn * vec3(-74., 0., -220.);
    all.push((
        WINDSOCK,
        Thing::new(sock_at.with_y(land.surface(sock_at)), Quat::from_rotation_y(0.65), sock_scale, Vec3::ONE),
    ));
    if !layout.carriers {
        for (i, (base, angle)) in layout.bases.iter().zip(layout.turns).enumerate() {
            let turn = Quat::from_rotation_y(angle);
            let at = *base + turn * vec3(-52., 0., -140.);
            let yaw = 0.55 + i as f32 * 0.25;
            all.push((
                WINDSOCK,
                Thing::new(at.with_y(land.surface(at)), Quat::from_rotation_y(yaw), sock_scale, Vec3::ONE),
            ));
        }
    }

    // 3. Wrapped silage / hay bales in rural crop fields on Toholampi and Aavasaksa.
    let cover: Option<&[u8]> = match land.map {
        Map::Island => None,
        Map::Aavasaksa => Some(include_bytes!("../../assets/aavasaksa/cover.bin")),
        Map::Toholampi => Some(include_bytes!("../../assets/toholampi/cover.bin")),
    };
    if let Some(cover) = cover {
        let side = ((cover.len() * 4) as f32).sqrt().round() as usize;
        let map_size = land.map.layout().size;
        let cell_m = map_size / side as f32;
        let mut bales_added = 0usize;
        let stride = 26usize;
        for j in (stride..side - stride).step_by(stride) {
            for i in (stride..side - stride).step_by(stride) {
                if bales_added >= 420 {
                    break;
                }
                let k = j * side + i;
                let kind = (cover[k / 4] >> (2 * (k % 4))) & 3;
                if kind != 3 {
                    continue;
                }
                let cx = i as f32 * cell_m - map_size * 0.5;
                let cz = j as f32 * cell_m - map_size * 0.5;
                let near_town =
                    town_list.iter().map(|t| ((t.x - cx).powi(2) + (t.z - cz).powi(2)).sqrt()).fold(f32::MAX, f32::min);
                if !(260. ..4600.).contains(&near_town) || !runway_clear(land, cx, cz) {
                    continue;
                }
                let h = hash_u32((i as u32).wrapping_mul(73_856_093) ^ (j as u32).wrapping_mul(19_349_663));
                if h % 100 >= 42 {
                    continue;
                }
                let count = 2 + (h % 4) as usize;
                let base_yaw = (((h >> 8) % 360) as f32).to_radians();
                let row_dir = vec3(base_yaw.cos(), 0., base_yaw.sin());
                let palette = [
                    vec3(0.76, 0.77, 0.73), // white wrap
                    vec3(0.56, 0.66, 0.56), // pale green wrap
                    vec3(0.74, 0.75, 0.70), // off-white wrap
                    vec3(0.58, 0.44, 0.19), // golden straw
                ];
                let color = palette[((h >> 16) as usize) % palette.len()];
                for m in 0..count {
                    let jitter_h = hash_u32(h.wrapping_add(m as u32 * 499));
                    let bx = cx + row_dir.x * (m as f32 * 2.2) + ((jitter_h % 100) as f32 / 100. - 0.5) * 1.4;
                    let bz = cz + row_dir.z * (m as f32 * 2.2) + (((jitter_h >> 8) % 100) as f32 / 100. - 0.5) * 1.4;
                    if let Some(by) = dry_flat(land, bx, bz, 0.7) {
                        let bturn = Quat::from_rotation_y(base_yaw + ((jitter_h >> 16) % 20) as f32 * 0.03 - 0.3);
                        all.push((HAY_BALE, Thing::new(vec3(bx, by, bz), bturn, bale_scale, color)));
                        bales_added += 1;
                    }
                }
            }
        }
    }

    // 4. Timber riverside / lakeside docks with moored rowboats near towns.
    let mut docks: Vec<Vec3> = Vec::new();
    for town in &town_list {
        let mut town_docks = 0;
        'search: for ring in (140..1700).step_by(90) {
            let r = ring as f32;
            let steps = 28;
            for step in 0..steps {
                let ang = step as f32 * std::f32::consts::TAU / steps as f32;
                let (x, z) = (town.x + ang.cos() * r, town.z + ang.sin() * r);
                let h = land.ground(x, z);
                if !(0.15..1.35).contains(&h) || !runway_clear(land, x, z) {
                    continue;
                }
                if docks.iter().any(|d| (d.x - x).powi(2) + (d.z - z).powi(2) < 160. * 160.) {
                    continue;
                }
                let mut best_dir = None;
                for dir_i in 0..8 {
                    let da = dir_i as f32 * std::f32::consts::TAU / 8.;
                    let dir = vec3(da.cos(), 0., da.sin());
                    let h_out = land.ground(x + dir.x * 11., z + dir.z * 11.);
                    let h_in = land.ground(x - dir.x * 10., z - dir.z * 10.);
                    if h_out < -0.35 && (0.35..3.6).contains(&h_in) {
                        best_dir = Some(dir);
                        break;
                    }
                }
                if let Some(dir) = best_dir {
                    let at = vec3(x, 0.0, z);
                    docks.push(at);
                    all.push((DOCK, Thing::new(at, facing_neg_z(dir), dock_scale, Vec3::ONE)));
                    town_docks += 1;
                    if town_docks >= 3 || docks.len() >= 12 {
                        break 'search;
                    }
                }
            }
        }
    }
}

/// Find dry abutments on the playable heightfield. Each bay follows the grade
/// between its supports, with a shallow crown and continuous lane markings.
fn crossing(land: &Land, all: &mut Vec<(usize, Thing)>, start: Vec3, end: Vec3, width: f32) {
    let axis = (end - start).normalize();
    let turn = Quat::from_rotation_y(-axis.z.atan2(axis.x));
    let bank = |mut at: Vec3, step: Vec3| {
        let edge = axis.cross(Vec3::Y) * width * 0.42;
        for _ in 0..16 {
            if [at, at + edge, at - edge].iter().all(|p| land.ground(p.x, p.z) > 1.5) {
                break;
            }
            at += step * 4.;
        }
        at.with_y(land.ground(at.x, at.z) + 0.04)
    };
    let left = bank(start, -axis);
    let right = bank(end, axis);
    let distance = left.with_y(0.).distance(right.with_y(0.));
    let bays = (distance / 42.).ceil() as usize;
    let rise = (distance * 0.014).min(3.6);
    let joint = |i: usize| {
        let t = i as f32 / bays as f32;
        left.lerp(right, t) + Vec3::Y * (4. * rise * t * (1. - t))
    };
    for i in 0..bays {
        let (a, b) = (joint(i), joint(i + 1));
        let grade = (b.y - a.y).atan2(distance / bays as f32);
        let size = vec3(a.distance(b) + 0.025, 1., width);
        let mut deck = Thing::new((a + b) * 0.5, turn * Quat::from_rotation_z(grade), size * 2., Vec3::ONE);
        deck.state[3] = (i as f32 + 0.5) * distance / bays as f32;
        all.push((SPAN, deck));
        if i > 0 {
            let foot = a.with_y(land.ground(a.x, a.z).min(-1.));
            all.push((PIER, Thing::new(foot, turn, vec3(3.1, a.y - foot.y - 1.48, width * 0.92), Vec3::ONE)));
        }
    }
}

/// A plane on its wheels, whose nose points to `-z`.
fn park(all: &mut Vec<(usize, Thing)>, models: &[Model], number: u8, at: Vec3, turn: Quat) {
    const BELLY: f32 = 2.35;
    let index = usize::from(number);
    let (model, rules) = (&models[index], plane(number));
    let mut thing = Thing::new(at + Vec3::Y * BELLY, turn, Vec3::splat(model.scale), vec3(0.16, 0.18, 0.20));
    thing.paint[3] = model.top;
    let own = 10 + (all.len() * 7) % 90;
    thing.state = [0., 0., index as f32 + 16. * own as f32, rules.tip.x];
    // Wings swept, or tailplanes hanging down without pressure in the pipes.
    thing.controls = [-0.35, 0., 0., if number == 1 { 1. } else { 0. }];
    all.push((index, thing));
    for (x, z) in [(0., rules.nose * 0.55), (-1.35, 1.1), (1.35, 1.1)] {
        all.push((LEG, Thing::new(at + turn * vec3(x, 0., z), turn, Vec3::splat(3.), Vec3::ONE)));
    }
}

/// `size` 1 is a tanker, smaller ones only pull planes.
fn truck(all: &mut Vec<(usize, Thing)>, at: Vec3, turn: Quat, size: f32, color: Vec3) {
    all.push((TANKER, Thing::new(at, turn, vec3(2.6, 3.4, 8.8) * size, color)));
}

/// Planes, tankers and lights between the hangars and the taxiway.
fn apron(land: &Land, models: &[Model], all: &mut Vec<(usize, Thing)>, middle: Vec3, field: Quat) {
    let on = |x: f32, z: f32| {
        let at = middle + field * vec3(x, 0., z);
        at.with_y(land.surface(at))
    };
    let facing = field * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    for (k, number) in [0, 0, 4, 2, 2, 5, 10, 10, 8].into_iter().enumerate() {
        park(all, models, number, on(222., -300. + k as f32 * 27.), facing);
    }
    for (x, z, turn) in [(196., -235., 0.3), (199., -100., 1.2), (165., 60., 0.), (240., 120., 1.57)] {
        truck(all, on(x, z), field * Quat::from_rotation_y(turn), 1., vec3(0.30, 0.33, 0.20));
    }
    // Freight containers.
    for k in 0..7 {
        let color = [vec3(0.32, 0.09, 0.05), vec3(0.08, 0.18, 0.26), vec3(0.30, 0.31, 0.27)][k % 3];
        let at = on(252. - (k % 2) as f32 * 4., 170. + k as f32 * 7.);
        all.push((CONTAINER, Thing::new(at, field, vec3(12., 2.6, 2.5), color)));
    }
    // Lamp posts along the apron.
    for k in 0..6 {
        let at = on(262., -330. + k as f32 * 132. + 66.);
        all.push((MAST, Thing::new(at, field, vec3(9., 19., 9.), Vec3::splat(0.4))));
        all.push(block(at + Vec3::Y * 18.6, field, vec3(1.2, 0.7, 4.5), Vec3::splat(0.55), -1.));
    }
}

/// The early-warning phased-array sweeps over a striped tower, progressively shedding array
/// panels as missiles strike it (`remaining` 4 -> 3 -> 2 -> 1 -> 0).
pub fn radar(things: &mut Vec<(usize, Thing)>, at: Vec3, remaining: u8, seconds: f32) {
    let grey = vec3(0.35, 0.38, 0.40);
    let orange = vec3(1., 0.24, 0.025);
    let base = at - Vec3::Y * 54.;
    let dmg = f32::from(4_u8.saturating_sub(remaining)) / 4.;
    let mut bunker = block(base, Quat::IDENTITY, vec3(44., 10., 44.), grey * 0.5, 1.);
    bunker.1.state[1] = dmg * 0.9;
    things.push(bunker);
    if remaining == 0 {
        return;
    }
    // Tower tiers show progressive battle scorching and tilt slightly when crippled.
    let lean = match remaining {
        2 => Quat::from_rotation_z(0.045),
        1 => Quat::from_rotation_z(0.11),
        _ => Quat::IDENTITY,
    };
    for i in 0..4 {
        let color = if i % 2 == 0 { orange } else { Vec3::splat(0.85) };
        let mut tier = block(base + Vec3::Y * (10. + i as f32 * 10.), lean, vec3(15., 10., 15.), color, 3.);
        tier.1.state[1] = dmg * (0.4 + 0.2 * i as f32);
        things.push(tier);
    }
    // Damaged radar sweeps slower and stutters.
    let pace = match remaining {
        4 => 1.3,
        3 => 0.95,
        2 => 0.48,
        _ => 0.18,
    };
    let turn = lean * Quat::from_rotation_y(seconds * pace);
    let panels: &[i32] = match remaining {
        4 => &[-2, -1, 0, 1, 2],
        3 => &[-1, 0, 1],
        2 => &[0],
        _ => &[0],
    };
    for &i in panels {
        let angle = i as f32 * 0.25;
        let centre = at + turn * vec3(44. * angle.sin(), -5., 44. * (angle.cos() - 1.));
        let facing = turn * Quat::from_rotation_y(angle);
        let mut panel = Thing::new(centre, facing, vec3(11.5, 18., 3.8), grey);
        panel.state[1] = dmg * 0.85;
        things.push((RADAR_PANEL, panel));
    }
}

/// Dynamically blow off actual 3D radar array panels and striped tower sections when a missile
/// strikes the Strike Radar Site!
pub fn break_radar(effects: &mut Effects, at: Vec3, seconds: f32, prev: u8, now: u8) {
    if now >= prev {
        return;
    }
    let grey = vec3(0.35, 0.38, 0.40);
    let orange = vec3(1., 0.24, 0.025);
    let base = at - Vec3::Y * 54.;
    let turn = Quat::from_rotation_y(seconds * 1.1);

    let shed_panel = |effects: &mut Effects, i: i32| {
        let angle = i as f32 * 0.25;
        let centre = at + turn * vec3(44. * angle.sin(), 4., 44. * (angle.cos() - 1.));
        let facing = turn * Quat::from_rotation_y(angle);
        let out = (turn * vec3(i as f32 * 14. + 6., 18. + (i.abs() as f32) * 5., 22.)).normalize_or(Vec3::Y);
        effects.toss_prop(
            RADAR_PANEL,
            centre,
            facing,
            vec3(11.5, 18., 3.8),
            grey,
            out * 38.,
            vec3(2.8 * i.signum() as f32, 3.6, 2.2),
            true,
            false,
        );
    };

    if prev >= 4 && now <= 3 {
        shed_panel(effects, -2);
        shed_panel(effects, 2);
        effects.explosion(at, Vec3::Y * 12., 1.45);
    }
    if prev >= 3 && now <= 2 {
        shed_panel(effects, -1);
        shed_panel(effects, 1);
        effects.explosion(at, Vec3::Y * 15., 1.7);
        effects.blaze(base + Vec3::Y * 22., 1.2, 60.);
    }
    if prev >= 2 && now <= 1 {
        effects.explosion(at - Vec3::Y * 10., Vec3::Y * 16., 1.9);
        effects.spark_burst(at, Vec3::Y * 20., 36, 95.);
    }
    if now == 0 {
        shed_panel(effects, 0);
        effects.explosion(at, Vec3::Y * 22., 2.9);
        effects.blaze(base + Vec3::Y * 10., 2.8, 140.);
        effects.scorch(base, 54.);
        effects.earth_plume(base, 36.);
        for i in 0..4 {
            let color = if i % 2 == 0 { orange } else { Vec3::splat(0.85) };
            let ang = i as f32 * 1.57 + 0.4;
            let vel = vec3(ang.cos() * 26., 16. + i as f32 * 6., ang.sin() * 26.);
            effects.toss_prop(
                BOX,
                base + Vec3::Y * (14. + i as f32 * 10.),
                Quat::IDENTITY,
                vec3(13., 9., 13.),
                color,
                vel,
                vec3(2.2, 3.1, -1.9),
                i >= 2,
                i == 3,
            );
        }
        for (wait, offset, vel, size) in [
            (0.22, vec3(16., 10., 12.), vec3(6., 14., 4.), 1.2),
            (0.48, vec3(-18., 14., -10.), vec3(-5., 18., -4.), 1.4),
            (0.82, vec3(10., 26., -16.), vec3(4., 16., -6.), 1.3),
            (1.18, vec3(-8., 8., 18.), vec3(-4., 22., 8.), 1.6),
            (1.65, vec3(14., 18., -8.), vec3(5., 16., -5.), 1.45),
            (2.20, vec3(-12., 12., 14.), vec3(-6., 20., 6.), 1.7),
        ] {
            effects.queue_fuse(wait, base + offset, vel, size);
        }
    }
}

/// Armored flanking SAM air-defense battery (concrete revetment + tracking radar + angled twin
/// missile launcher). Shows progressive scorching and collapses when `remaining == 0`.
pub fn sam_site(things: &mut Vec<(usize, Thing)>, at: Vec3, remaining: u8, seconds: f32) {
    let base = at - Vec3::Y * 16.;
    let olive = vec3(0.24, 0.27, 0.20);
    let grey = vec3(0.36, 0.38, 0.40);
    let dmg = f32::from(2_u8.saturating_sub(remaining)) / 2.;
    let mut pad = block(base, Quat::IDENTITY, vec3(24., 6., 24.), grey * 0.55, 2.);
    pad.1.state[1] = dmg * 0.9;
    things.push(pad);
    if remaining == 0 {
        return;
    }
    let sweep = Quat::from_rotation_y(seconds * if remaining == 2 { 2.4 } else { 0.8 });
    // Angled twin SAM launcher pods.
    let tilt = sweep * Quat::from_rotation_x(-0.52);
    for side in [-4.5, 4.5] {
        let mut pod = block(base + Vec3::Y * 8.5 + sweep * vec3(side, 0., 0.), tilt, vec3(4.2, 4.2, 13.), olive, 4.);
        pod.1.state[1] = dmg * 0.7;
        things.push(pod);
    }
    // Tracking radar panel spinning above the launcher.
    let mut dish = Thing::new(base + Vec3::Y * 15., sweep, vec3(8.5, 6.5, 2.4), vec3(0.85, 0.26, 0.08));
    dish.state[1] = dmg * 0.8;
    things.push((RADAR_PANEL, dish));
}

/// Dynamic debris & crater detonation when a flanking SAM battery is hit or destroyed.
pub fn break_sam(effects: &mut Effects, at: Vec3, prev: u8, now: u8) {
    if now >= prev {
        return;
    }
    let olive = vec3(0.24, 0.27, 0.20);
    let base = at - Vec3::Y * 16.;
    effects.explosion(at, Vec3::Y * 12., if now == 0 { 2.3 } else { 1.45 });
    effects.toss_prop(
        RADAR_PANEL,
        at + Vec3::Y * 4.,
        Quat::IDENTITY,
        vec3(8.5, 6.5, 2.4),
        vec3(0.85, 0.26, 0.08),
        vec3(18., 26., -16.),
        vec3(3.4, -2.8, 4.1),
        true,
        now == 0,
    );
    if now == 0 {
        for side in [-1_f32, 1_f32] {
            effects.toss_prop(
                BOX,
                base + vec3(side * 4.5, 8.5, 0.),
                Quat::from_rotation_x(-0.52),
                vec3(4.2, 4.2, 13.),
                olive,
                vec3(side * 22., 24., side * -12.),
                vec3(2.9 * side, 3.5, -2.4 * side),
                true,
                true,
            );
        }
        effects.blaze(base + Vec3::Y * 4., 1.6, 110.);
        effects.scorch(base, 28.);
        effects.earth_plume(base, 24.);
        effects.queue_fuse(0.28, base + vec3(6., 5., -4.), vec3(4., 14., -3.), 0.95);
        effects.queue_fuse(0.65, base + vec3(-5., 6., 6.), vec3(-4., 16., 5.), 1.2);
        effects.queue_fuse(1.12, base + vec3(2., 8., 7.), vec3(3., 18., -4.), 1.35);
    }
}

/// What kind of destructible ground structure an entry in `still` represents.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PropKind {
    Static,
    House,
    Building,
    Hangar,
    Volatile,
    TurbineRotor,
    TurbineMast,
    ParkedJet(usize),
}

struct PropState {
    kind: PropKind,
    hp: f32,
    max_hp: f32,
    destroyed: bool,
    /// Bounding center & hit radius in world space.
    center: Vec3,
    radius: f32,
    /// For turbine masts/nacelles, index of the paired spinning `ROTOR` so striking either detaches it.
    linked_rotor: Option<usize>,
}

/// Active animated structural collapse (tremor, lean, pancake into dust plume, swap to 3D ruin).
struct Collapsing {
    idx: usize,
    base_at: Vec3,
    base_turn: Quat,
    base_stretch: Vec3,
    lean_axis: Vec3,
    max_lean: f32,
    elapsed: f32,
    duration: f32,
    swapped: bool,
    dust_timer: f32,
    ruin_model: usize,
    push: Vec3,
    volatile: bool,
}

/// Continuous road polyline or open-water loop for deterministic moving traffic and cruising boats.
struct TrafficRoute {
    points: Vec<Vec3>,
    cumulative: Vec<f32>,
    length: f32,
    count: usize,
    speed: f32,
    phase: f32,
    closed: bool,
}

type BoatRoute = TrafficRoute;

fn roads_bin(map: Map) -> &'static [u8] {
    match map {
        Map::Island => include_bytes!("../../assets/island/roads.bin"),
        Map::Aavasaksa => include_bytes!("../../assets/aavasaksa/roads.bin"),
        Map::Toholampi => include_bytes!("../../assets/toholampi/roads.bin"),
    }
}

fn finish_route(points: Vec<Vec3>, speed: f32, phase: f32, closed: bool) -> Option<TrafficRoute> {
    if points.len() < 2 {
        return None;
    }
    let mut cumulative = Vec::with_capacity(points.len());
    cumulative.push(0.);
    let mut total = 0.;
    for pair in points.windows(2) {
        total += pair[0].with_y(0.).distance(pair[1].with_y(0.));
        cumulative.push(total);
    }
    if total < 1. {
        return None;
    }
    Some(TrafficRoute { points, cumulative, length: total, count: 1, speed, phase, closed })
}

/// Evaluate position and travel tangent along a route at distance `s` (ping-pong for open routes, wrap for closed).
fn sample_route(route: &TrafficRoute, raw_dist: f32) -> (Vec3, Vec3) {
    let len = route.length;
    let (s, forward) = if route.closed {
        (raw_dist.rem_euclid(len), true)
    } else {
        let cycle = raw_dist.rem_euclid(len * 2.);
        if cycle <= len { (cycle, true) } else { (len * 2. - cycle, false) }
    };
    let idx = route.cumulative.partition_point(|&c| c <= s).saturating_sub(1).min(route.points.len() - 2);
    let c0 = route.cumulative[idx];
    let c1 = route.cumulative[idx + 1];
    let t = if c1 > c0 { ((s - c0) / (c1 - c0)).clamp(0., 1.) } else { 0. };
    let a = route.points[idx];
    let b = route.points[idx + 1];
    let pos = a.lerp(b, t);
    let raw_dir = (b - a).with_y(0.).normalize_or(Vec3::NEG_Z);
    (pos, if forward { raw_dir } else { -raw_dir })
}

/// Stitch connected `kind == 2 || kind == 3` segments from `roads.bin` into the longest dry routes.
fn build_traffic_routes(land: &Land) -> Vec<TrafficRoute> {
    use std::collections::HashMap;
    let roads = roads_bin(land.map);
    let coord = |a, b| i16::from_le_bytes([a, b]);
    let to_xz = |k: (i16, i16)| (f32::from(k.0) * 0.5, f32::from(k.1) * 0.5);

    let mut segs: Vec<((i16, i16), (i16, i16))> = Vec::new();
    let mut adj: HashMap<(i16, i16), Vec<usize>> = HashMap::new();
    for r in roads.as_chunks::<12>().0 {
        if r[9] != 2 && r[9] != 3 {
            continue;
        }
        let a = (coord(r[0], r[1]), coord(r[2], r[3]));
        let b = (coord(r[4], r[5]), coord(r[6], r[7]));
        if a == b {
            continue;
        }
        let (ax, az) = to_xz(a);
        let (bx, bz) = to_xz(b);
        let (mx, mz) = ((ax + bx) * 0.5, (az + bz) * 0.5);
        if !runway_clear(land, mx, mz) {
            continue;
        }
        if land.ground(ax, az) < 0.8 || land.ground(bx, bz) < 0.8 || land.ground(mx, mz) < 0.8 {
            continue;
        }
        let idx = segs.len();
        segs.push((a, b));
        adj.entry(a).or_default().push(idx);
        adj.entry(b).or_default().push(idx);
    }

    let mut used = vec![false; segs.len()];
    let mut chains: Vec<(f32, Vec<Vec3>, bool)> = Vec::new();
    let mut keys: Vec<(i16, i16)> = adj.keys().copied().collect();
    keys.sort_unstable();

    // Start from endpoints/junctions first so long highways stay intact.
    for pass in 0..2 {
        for &start in &keys {
            if pass == 0 && adj[&start].len() == 2 {
                continue;
            }
            for start_i in 0..adj[&start].len() {
                let first_seg = adj[&start][start_i];
                if used[first_seg] {
                    continue;
                }
                used[first_seg] = true;
                let (sa, sb) = segs[first_seg];
                let mut cur = if sa == start { sb } else { sa };
                let mut pts = Vec::with_capacity(32);
                let (sx, sz) = to_xz(start);
                pts.push(vec3(sx, land.ground(sx, sz), sz));
                let (cx, cz) = to_xz(cur);
                pts.push(vec3(cx, land.ground(cx, cz), cz));
                let mut prev_dir = (pts[1] - pts[0]).with_y(0.).normalize_or(Vec3::X);

                while let Some(next_list) = adj.get(&cur) {
                    let mut best: Option<(usize, (i16, i16), Vec3, f32)> = None;
                    for &si in next_list {
                        if used[si] {
                            continue;
                        }
                        let (na, nb) = segs[si];
                        let other = if na == cur { nb } else { na };
                        let (ox, oz) = to_xz(other);
                        let p = vec3(ox, land.ground(ox, oz), oz);
                        let d = (p - *pts.last().unwrap()).with_y(0.).normalize_or(Vec3::ZERO);
                        let align = prev_dir.dot(d);
                        if align < 0.25 {
                            continue;
                        }
                        if best.is_none_or(|b| align > b.3) {
                            best = Some((si, other, p, align));
                        }
                    }
                    let Some((si, other, p, _)) = best else { break };
                    used[si] = true;
                    prev_dir = (p - *pts.last().unwrap()).with_y(0.).normalize_or(prev_dir);
                    pts.push(p);
                    cur = other;
                    if pts.len() >= 180 {
                        break;
                    }
                }

                let mut len = 0.;
                for pair in pts.windows(2) {
                    len += pair[0].with_y(0.).distance(pair[1].with_y(0.));
                }
                if len > 180. {
                    let closed = cur == start && pts.len() >= 4;
                    chains.push((len, pts, closed));
                }
            }
        }
    }

    chains.sort_by(|a, b| b.0.total_cmp(&a.0));
    chains.truncate(20);
    if chains.is_empty() {
        return Vec::new();
    }

    let mut routes: Vec<TrafficRoute> = Vec::with_capacity(chains.len());
    for (i, (_len, pts, closed)) in chains.into_iter().enumerate() {
        let h = hash_u32((i as u32).wrapping_mul(2_654_435_761).wrapping_add(17));
        let speed = 11.5 + (h % 70) as f32 * 0.1; // ~41–66 km/h
        let phase = ((h >> 8) % 1000) as f32 / 1000.;
        if let Some(r) = finish_route(pts, speed, phase, closed) {
            routes.push(r);
        }
    }

    // Distribute vehicles proportional to route length so every map has ~36–42 moving vehicles.
    let target = 40usize;
    let total_len: f32 = routes.iter().map(|r| r.length).sum();
    let mut assigned = 0usize;
    for r in &mut routes {
        let share = ((r.length / total_len) * target as f32).round() as usize;
        r.count = share.clamp(1, 5);
        assigned += r.count;
    }
    while assigned < target && assigned < routes.len() * 5 {
        let mut grew = false;
        for r in &mut routes {
            if assigned >= target {
                break;
            }
            if r.count < 5 {
                r.count += 1;
                assigned += 1;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    while assigned > target {
        let mut shrunk = false;
        for r in routes.iter_mut().rev() {
            if assigned <= target {
                break;
            }
            if r.count > 1 {
                r.count -= 1;
                assigned -= 1;
                shrunk = true;
            }
        }
        if !shrunk {
            break;
        }
    }
    routes
}

/// Build 4–8 deterministic open-water boat routes (verified `land.ground < -1.0` and clear of carriers).
fn build_boat_routes(land: &Land) -> Vec<BoatRoute> {
    let layout = land.map.layout();
    let half = layout.size * 0.45;
    let carrier_clear = |x: f32, z: f32| {
        if !layout.carriers {
            return true;
        }
        layout.bases.iter().all(|b| (x - b.x).powi(2) + (z - b.z).powi(2) > 220. * 220.)
    };
    let check_path = |pts: &[Vec3]| {
        if pts.len() < 2 {
            return false;
        }
        for pair in pts.windows(2) {
            for t in [0., 0.25, 0.5, 0.75, 1.] {
                let p = pair[0].lerp(pair[1], t);
                if p.x.abs() > half || p.z.abs() > half {
                    return false;
                }
                if land.ground(p.x, p.z) >= -1.0 || !carrier_clear(p.x, p.z) {
                    return false;
                }
            }
        }
        true
    };
    let oval = |cx: f32, cz: f32, rx: f32, rz: f32, yaw: f32| {
        const N: usize = 20;
        let (s, c) = yaw.sin_cos();
        (0..=N)
            .map(|i| {
                let ang = i as f32 * std::f32::consts::TAU / N as f32;
                let lx = ang.cos() * rx;
                let lz = ang.sin() * rz;
                vec3(cx + lx * c - lz * s, 0., cz + lx * s + lz * c)
            })
            .collect::<Vec<_>>()
    };

    let mut routes: Vec<BoatRoute> = Vec::new();
    let mut centers: Vec<Vec3> = Vec::new();
    let too_close = |c: Vec3, cs: &[Vec3]| cs.iter().any(|o| (o.x - c.x).powi(2) + (o.z - c.z).powi(2) < 650. * 650.);

    match land.map {
        Map::Island => {
            let town_list = towns(land);
            for (ti, town) in town_list.iter().enumerate() {
                if routes.len() >= 8 {
                    break;
                }
                'found: for dist in [460., 720., 1050., 1450.] {
                    for dir_i in 0..12 {
                        let ang = dir_i as f32 * std::f32::consts::TAU / 12. + ti as f32 * 0.4;
                        let cx = town.x + ang.cos() * dist;
                        let cz = town.z + ang.sin() * dist;
                        if too_close(vec3(cx, 0., cz), &centers) {
                            continue;
                        }
                        let pts = oval(cx, cz, 220., 140., ang + std::f32::consts::FRAC_PI_2);
                        if check_path(&pts)
                            && let Some(r) =
                                finish_route(pts, 5.8 + (ti % 4) as f32 * 0.7, (ti as f32 * 0.31).fract(), true)
                        {
                            centers.push(vec3(cx, 0., cz));
                            routes.push(r);
                            break 'found;
                        }
                    }
                }
            }
        }
        Map::Aavasaksa => {
            let mut candidates = Vec::new();
            for (bi, base) in layout.bases.iter().enumerate() {
                for off_z in [-600., 600.] {
                    candidates.push((base.x, base.z + off_z, 0.15 * bi as f32));
                }
            }
            for t in towns(land) {
                for dx in [-900., -600., -300., 0., 300., 600., 900.] {
                    candidates.push((t.x + dx, t.z, 0.));
                }
            }
            for z in (-7200..=3200).step_by(850) {
                for x in (1400..=3200).step_by(220) {
                    candidates.push((x as f32, z as f32, 0.));
                }
            }
            for (ci, (cx, cz, yaw)) in candidates.into_iter().enumerate() {
                if routes.len() >= 8 {
                    break;
                }
                let center = vec3(cx, 0., cz);
                if too_close(center, &centers) {
                    continue;
                }
                let loop_pts = oval(cx, cz, 62., 280., yaw);
                if check_path(&loop_pts)
                    && let Some(r) =
                        finish_route(loop_pts, 5.2 + (ci % 3) as f32 * 0.8, (ci as f32 * 0.27).fract(), true)
                {
                    centers.push(center);
                    routes.push(r);
                    continue;
                }
                // Narrow river fallback: gentle open-water shuttle path verified deep enough end-to-end.
                let mut shuttle = Vec::new();
                for dz in (-260..=260).step_by(52) {
                    shuttle.push(vec3(cx, 0., cz + dz as f32));
                }
                if check_path(&shuttle)
                    && let Some(r) =
                        finish_route(shuttle, 5.0 + (ci % 3) as f32 * 0.6, (ci as f32 * 0.37).fract(), false)
                {
                    centers.push(center);
                    routes.push(r);
                }
            }
        }
        Map::Toholampi => {
            // Skip dry inland map unless a wide deep channel exists.
            for town in towns(land) {
                if routes.len() >= 4 {
                    break;
                }
                for dist in [300., 600., 900., 1300.] {
                    for dir_i in 0..8 {
                        let ang = dir_i as f32 * std::f32::consts::TAU / 8.;
                        let cx = town.x + ang.cos() * dist;
                        let cz = town.z + ang.sin() * dist;
                        if too_close(vec3(cx, 0., cz), &centers) {
                            continue;
                        }
                        let pts = oval(cx, cz, 90., 180., ang);
                        if check_path(&pts)
                            && let Some(r) = finish_route(pts, 4.8, 0.2, true)
                        {
                            centers.push(vec3(cx, 0., cz));
                            routes.push(r);
                        }
                    }
                }
            }
        }
    }
    routes
}

/// Live destructible state of all map assets on the current map.
pub struct MapAssets {
    pub still: Vec<(usize, Thing)>,
    props: Vec<PropState>,
    collapsing: Vec<Collapsing>,
    pending_blasts: Vec<(f32, Vec3, f32, f32)>,
    /// What can be hit, from west to east, and the largest radius. Bullets look here many times per frame.
    order: Vec<(f32, usize)>,
    widest: f32,
    traffic: Vec<TrafficRoute>,
    boats: Vec<BoatRoute>,
    car_scale: Vec3,
    truck_scale: Vec3,
    boat_scale: Vec3,
}

impl MapAssets {
    pub fn new(land: &Land, models: &[Model]) -> Self {
        let still = stand(land, models);
        let n = still.partition_point(|(m, _)| {
            !matches!(
                *m,
                ROWAN
                    | HEDGE
                    | LAMP_POST
                    | CAR
                    | TRUCK
                    | BOAT
                    | HAY_BALE
                    | DOCK
                    | WOODPILE
                    | POWER_POLE
                    | FENCE
                    | WINDSOCK
            )
        });
        let mut props = Vec::with_capacity(n);
        for (model, t) in &still[..n] {
            let (kind, max_hp, center, radius) = match *model {
                m if m < CARRIER => (PropKind::ParkedJet(m), 35., t.at, (t.stretch.x * 0.72).clamp(6., 12.)),
                m if BUILDINGS.contains(&m) || m == RIVITALO => {
                    let c = t.at + Vec3::Y * (t.stretch.y * 0.48);
                    let r = t.stretch.max_element() * 0.62;
                    (PropKind::House, 45., c, r)
                }
                HANGAR => {
                    let c = t.at + Vec3::Y * (t.stretch.y * 0.45);
                    let r = t.stretch.max_element() * 0.56;
                    (PropKind::Hangar, 110., c, r)
                }
                ROTOR => (PropKind::TurbineRotor, 28., t.at, t.stretch.x * 0.92),
                MAST if t.stretch.y > 60. => {
                    let c = t.at + Vec3::Y * (t.stretch.y * 0.78);
                    (PropKind::TurbineMast, 55., c, 18.)
                }
                TOWER | CHURCH | LOOKOUT | TANKER | CONTAINER | BOX => {
                    if t.stretch.y < 4.5 && t.stretch.max_element() < 15. {
                        let c = t.at + Vec3::Y * (t.stretch.y * 0.5);
                        (PropKind::Volatile, 22., c, t.stretch.max_element().max(4.5) * 0.65)
                    } else {
                        let c = t.at + Vec3::Y * (t.stretch.y * 0.5);
                        let r = t.stretch.max_element() * 0.58;
                        (PropKind::Building, 75., c, r)
                    }
                }
                _ => (PropKind::Static, 1., t.at, 0.),
            };
            props.push(PropState { kind, hp: max_hp, max_hp, destroyed: false, center, radius, linked_rotor: None });
        }
        // Pair each Toholampi wind turbine mast AND nacelle box with its spinning rotor so striking
        // either the blades, nacelle, or upper tower snaps off the giant spinning rotor!
        for i in 0..props.len() {
            let is_turbine_part = props[i].kind == PropKind::TurbineMast
                || (props[i].kind == PropKind::Building && still[i].1.stretch == vec3(6., 6., 14.));
            if is_turbine_part {
                let xz = still[i].1.at.with_y(0.);
                if let Some((j, _)) = props
                    .iter()
                    .enumerate()
                    .find(|(j, p)| p.kind == PropKind::TurbineRotor && still[*j].1.at.with_y(0.).distance(xz) < 20.)
                {
                    props[i].linked_rotor = Some(j);
                    if still[i].1.stretch == vec3(6., 6., 14.) {
                        props[i].kind = PropKind::Volatile;
                        props[i].hp = 30.;
                        props[i].max_hp = 30.;
                    }
                }
            }
        }
        let mut order: Vec<_> = props
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind != PropKind::Static && p.radius > 0.)
            .map(|(i, p)| (p.center.x, i))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let widest = props.iter().map(|p| p.radius).fold(0., f32::max);
        let traffic = build_traffic_routes(land);
        let boats = build_boat_routes(land);
        Self {
            still,
            props,
            collapsing: Vec::new(),
            pending_blasts: Vec::new(),
            order,
            widest,
            traffic,
            boats,
            car_scale: Vec3::splat(models[CAR].scale),
            truck_scale: Vec3::splat(models[TRUCK].scale),
            boat_scale: Vec3::splat(models[BOAT].scale),
        }
    }

    /// Advance active building collapses (tremor, directional lean, dust surge, and 3D ruin swap).
    pub fn step(&mut self, seconds: f32, effects: &mut Effects) {
        if self.collapsing.is_empty() {
            return;
        }
        let mut active = std::mem::take(&mut self.collapsing);
        active.retain_mut(|c| {
            c.elapsed += seconds;
            let t = (c.elapsed / c.duration).clamp(0., 1.);
            c.dust_timer += seconds;
            if c.dust_timer >= 0.09 {
                c.dust_timer = 0.;
                effects.collapse_dust(c.base_at, c.base_stretch, t);
            }
            if !c.swapped && t < 0.44 {
                // Phase 1: structural tremor, directional list, and beginning of vertical pancake.
                let p = t / 0.44;
                let ease = p * p;
                let jitter = vec3((c.elapsed * 57.).sin(), 0., (c.elapsed * 71.).cos()) * (0.32 * (1. - p * 0.5));
                let sink = c.base_stretch.y * (0.34 * ease);
                let lean = Quat::from_axis_angle(c.lean_axis, c.max_lean * ease);
                let thing = &mut self.still[c.idx].1;
                thing.at = c.base_at - Vec3::Y * sink + jitter;
                thing.turn = (lean * c.base_turn).to_array();
                thing.stretch = vec3(c.base_stretch.x, c.base_stretch.y * (1. - 0.22 * ease), c.base_stretch.z);
                thing.state[1] = (0.72 + 0.28 * p).min(1.);
            } else if !c.swapped {
                // Phase 2: inside the peak dust plume, swap intact mesh to jagged 3D ruin shell!
                c.swapped = true;
                let color = Vec3::from_slice(&self.still[c.idx].1.paint[..3]);
                self.still[c.idx].0 = c.ruin_model;
                let thing = &mut self.still[c.idx].1;
                thing.at = c.base_at;
                thing.turn = c.base_turn.to_array();
                thing.stretch = c.base_stretch;
                thing.state[1] = 0.88;
                effects.collapse_structure(c.base_at, c.base_stretch, color, c.push, c.volatile);
            }
            t < 1.
        });
        self.collapsing = active;
    }

    /// Trigger staggered secondary chain-reaction blasts queued by destroyed structures and vehicles.
    pub fn step_chains(&mut self, seconds: f32, effects: &mut Effects, parts: &[[Part; PARTS]]) {
        if self.pending_blasts.is_empty() {
            return;
        }
        let mut due = Vec::new();
        self.pending_blasts.retain_mut(|(wait, at, radius, damage)| {
            *wait -= seconds;
            if *wait <= 0. {
                due.push((*at, *radius, *damage));
                false
            } else {
                true
            }
        });
        for (at, radius, damage) in due {
            self.blast(at, radius, damage, effects, parts);
        }
    }

    pub fn nearby(&self, eye: Vec3, seconds: f32) -> Vec<(usize, Thing)> {
        const CAR_PAINTS: [Vec3; 7] = [
            vec3(0.46, 0.48, 0.50), // silver
            vec3(0.11, 0.12, 0.14), // charcoal
            vec3(0.06, 0.11, 0.22), // navy
            vec3(0.32, 0.05, 0.05), // dark red
            vec3(0.72, 0.72, 0.69), // white
            vec3(0.07, 0.18, 0.11), // forest green
            vec3(0.24, 0.29, 0.34), // slate blue
        ];
        const TRUCK_PAINTS: [Vec3; 6] = [
            vec3(0.74, 0.74, 0.70), // white
            vec3(0.44, 0.47, 0.50), // silver
            vec3(0.56, 0.42, 0.18), // ochre
            vec3(0.14, 0.22, 0.34), // Nordic blue
            vec3(0.16, 0.26, 0.18), // pine green
            vec3(0.36, 0.11, 0.09), // burgundy
        ];
        const BOAT_PAINTS: [Vec3; 6] = [
            vec3(0.08, 0.16, 0.30), // navy
            vec3(0.72, 0.72, 0.68), // white
            vec3(0.38, 0.09, 0.07), // marine red
            vec3(0.10, 0.24, 0.16), // sea green
            vec3(0.26, 0.32, 0.38), // slate
            vec3(0.09, 0.25, 0.28), // teal
        ];

        let mut visible = nearby(&self.still, eye, seconds);
        // Keep the original models for hit testing, collapse and visibility ranking.
        for (model, thing) in &mut visible {
            let reach = (thing.stretch.max_element() * 18.).clamp(125., 340.);
            if thing.at.distance_squared(eye) < reach * reach {
                if *model == ROWAN {
                    *model = CLOSE_ROWAN;
                } else if let Some(i) = BUILDINGS.iter().position(|m| m == model) {
                    *model = CLOSE_BUILDINGS + i;
                }
            }
        }
        // Emit living moving road traffic (CAR & TRUCK) in the right-hand lane.
        for (ri, route) in self.traffic.iter().enumerate() {
            for vi in 0..route.count {
                let h = hash_u32(ri as u32 * 97 + vi as u32 * 389);
                let is_truck = (ri * 5 + vi) % 4 == 0;
                let reach = if is_truck { 700. } else { 420. };
                let spacing = route.length / route.count as f32;
                let dist = route.phase * route.length + vi as f32 * spacing + seconds * route.speed;
                let (pos, dir) = sample_route(route, dist);
                // Right-hand lane offset (+1.7 m perpendicular to travel tangent).
                let lane = pos + vec3(-dir.z, 0., dir.x) * 1.7;
                if lane.distance_squared(eye) < reach * reach {
                    let (model, scale, paint) = if is_truck {
                        (TRUCK, self.truck_scale, TRUCK_PAINTS[(h as usize) % TRUCK_PAINTS.len()])
                    } else {
                        (CAR, self.car_scale, CAR_PAINTS[(h as usize) % CAR_PAINTS.len()])
                    };
                    visible.push((model, Thing::new(lane, facing_neg_z(dir), scale, paint)));
                }
            }
        }
        // Emit slowly cruising boats on verified open-water loops at y = 0.0.
        for (bi, route) in self.boats.iter().enumerate() {
            let dist = route.phase * route.length + seconds * route.speed;
            let (pos, dir) = sample_route(route, dist);
            let at = vec3(pos.x, 0.0, pos.z);
            if at.distance_squared(eye) < 1100. * 1100. {
                let paint = BOAT_PAINTS[bi % BOAT_PAINTS.len()];
                visible.push((BOAT, Thing::new(at, facing_neg_z(dir), self.boat_scale, paint)));
            }
        }
        visible
    }

    /// Check if a bullet strikes any destructible map asset. Returns true if it hit something.
    pub fn hit_bullet(
        &mut self,
        at: Vec3,
        velocity: Vec3,
        damage: f32,
        effects: &mut Effects,
        parts: &[[Part; PARTS]],
    ) -> bool {
        let mut hit_idx = None;
        let mut best_d2 = f32::MAX;
        let from = self.order.partition_point(|(x, _)| *x < at.x - self.widest);
        for &(_, i) in self.order[from..].iter().take_while(|(x, _)| *x <= at.x + self.widest) {
            let p = &self.props[i];
            if p.destroyed {
                continue;
            }
            let d2 = at.distance_squared(p.center);
            if d2 <= p.radius * p.radius && d2 < best_d2 {
                best_d2 = d2;
                hit_idx = Some(i);
            }
        }
        let Some(i) = hit_idx else { return false };
        effects.hit(at, velocity * 0.05);
        self.apply_damage(i, damage, at, velocity.normalize_or(Vec3::Y) * 18., effects, parts);
        true
    }

    /// Apply explosive / crash blast damage to all destructible map assets within `radius`.
    pub fn blast(&mut self, at: Vec3, radius: f32, damage: f32, effects: &mut Effects, parts: &[[Part; PARTS]]) {
        let mut victims = Vec::new();
        for (i, p) in self.props.iter().enumerate() {
            if p.kind == PropKind::Static || p.destroyed || p.radius <= 0. {
                continue;
            }
            let dist = at.distance(p.center);
            if dist <= radius + p.radius {
                let falloff = (1. - dist / (radius + p.radius + 1.)).clamp(0.25, 1.);
                let push = (p.center - at).normalize_or(Vec3::Y) * (28. * falloff);
                victims.push((i, damage * falloff, p.center, push));
            }
        }
        for (i, dmg, hit_at, push) in victims {
            self.apply_damage(i, dmg, hit_at, push, effects, parts);
        }
    }

    fn apply_damage(
        &mut self,
        i: usize,
        damage: f32,
        hit_at: Vec3,
        push: Vec3,
        effects: &mut Effects,
        parts: &[[Part; PARTS]],
    ) {
        if self.props[i].destroyed || self.props[i].kind == PropKind::Static {
            return;
        }
        self.props[i].hp = (self.props[i].hp - damage).max(0.);
        let frac = 1. - self.props[i].hp / self.props[i].max_hp;
        self.still[i].1.state[1] = frac.clamp(0., 1.);
        if self.props[i].hp > 0. {
            // Visible masonry/plaster chips & dust puff on non-lethal structural strike.
            let color = Vec3::from_slice(&self.still[i].1.paint[..3]);
            effects.structural_chip(hit_at, push, color);
            return;
        }
        self.destroy(i, push, effects, parts);
    }

    fn destroy(&mut self, i: usize, push: Vec3, effects: &mut Effects, parts: &[[Part; PARTS]]) {
        if self.props[i].destroyed {
            return;
        }
        self.props[i].destroyed = true;
        let kind = self.props[i].kind;
        let linked = self.props[i].linked_rotor;
        let (_, thing) = self.still[i];
        let color = Vec3::from_slice(&thing.paint[..3]);
        let turn = Quat::from_array(thing.turn);

        match kind {
            PropKind::Static => {}
            PropKind::ParkedJet(plane_idx) => {
                // Hide the intact parked jet and shatter it into all 10 real 3D aircraft sections!
                self.still[i].1.stretch = Vec3::ZERO;
                let frame = AirframeState {
                    plane: plane_idx,
                    at: thing.at,
                    turn,
                    velocity: push * 0.5 + Vec3::Y * 8.,
                    scale: thing.stretch.x,
                    paint: thing.paint,
                    state: [0., 1., thing.state[2], thing.state[3]],
                    controls: thing.controls,
                };
                effects.shatter_plane(frame, &parts[plane_idx], 0, Weapon::Missile);
                effects.scorch(thing.at, 18.);
                effects.blaze(thing.at, 1.0, 65.);
                self.pending_blasts.push((0.26, thing.at, 52., 130.));
            }
            PropKind::TurbineRotor => {
                // Sheared wind turbine rotor cartwheels wildly off the hub down to the valley!
                self.still[i].1.stretch = Vec3::ZERO;
                effects.explosion(thing.at, Vec3::Y * 6., 0.55);
                effects.toss_prop(
                    ROTOR,
                    thing.at,
                    turn,
                    thing.stretch,
                    color,
                    push + vec3(8., 10., 14.),
                    vec3(1.8, 1.2, 5.2),
                    true,
                    true,
                );
            }
            PropKind::TurbineMast => {
                // Snapping a turbine tower blasts off its spinning rotor & shears the upper mast!
                if let Some(r_idx) = linked {
                    self.destroy(r_idx, push, effects, parts);
                }
                self.still[i].1.state[1] = 1.;
                self.still[i].1.stretch.y *= 0.58;
                effects.collapse_structure(self.props[i].center, vec3(10., 28., 10.), color, push, false);
            }
            PropKind::Volatile => {
                // Fuel trucks, supply containers & turbine nacelles detonate violently & crater the ground!
                if let Some(r_idx) = linked {
                    self.destroy(r_idx, push, effects, parts);
                }
                self.still[i].1.stretch = Vec3::ZERO;
                effects.collapse_structure(thing.at, thing.stretch, color, push, true);
                effects.craters.push((thing.at, 15., 2.4));
                self.pending_blasts.push((0.22, thing.at, 58., 145.));
            }
            PropKind::Hangar => {
                // Blow out the hangar in a dramatic tremor & collapse into a twisted steel arch skeleton!
                let horiz = push.with_y(0.).normalize_or(Vec3::X);
                let lean_axis = Vec3::Y.cross(horiz).normalize_or(Vec3::Z);
                effects.collapse_dust(thing.at, thing.stretch, 0.);
                effects.glow(thing.at + Vec3::Y * 5., Vec3::ZERO, 24., 0.18, vec3(16., 8., 2.6));
                effects.spark_burst(thing.at + Vec3::Y * 4., push + Vec3::Y * 14., 42, 85.);
                self.pending_blasts.push((0.38, thing.at, 68., 150.));
                self.collapsing.push(Collapsing {
                    idx: i,
                    base_at: thing.at,
                    base_turn: turn,
                    base_stretch: thing.stretch,
                    lean_axis,
                    max_lean: 0.14,
                    elapsed: 0.,
                    duration: 0.85,
                    swapped: false,
                    dust_timer: 0.,
                    ruin_model: RUIN_HANGAR,
                    push,
                    volatile: true,
                });
            }
            PropKind::House | PropKind::Building => {
                // Dynamic structural collapse: lean away from blast, pancake into dust surge, swap to 3D ruin!
                let horiz = push.with_y(0.).normalize_or(Vec3::X);
                let lean_axis = Vec3::Y.cross(horiz).normalize_or(Vec3::Z);
                let tall = (thing.stretch.y / 14.).clamp(0.65, 1.35);
                effects.collapse_dust(thing.at, thing.stretch, 0.);
                effects.glow(thing.at + Vec3::Y * (thing.stretch.y * 0.4), Vec3::ZERO, 14., 0.15, vec3(12., 6.5, 2.2));
                effects.spark_burst(thing.at + Vec3::Y * (thing.stretch.y * 0.4), push + Vec3::Y * 12., 30, 65.);
                self.pending_blasts.push((0.35, thing.at, 32., 65.));
                self.collapsing.push(Collapsing {
                    idx: i,
                    base_at: thing.at,
                    base_turn: turn,
                    base_stretch: thing.stretch,
                    lean_axis,
                    max_lean: if kind == PropKind::Building { 0.34 } else { 0.22 },
                    elapsed: 0.,
                    duration: 0.72 * tall,
                    swapped: false,
                    dust_timer: 0.,
                    ruin_model: RUIN_HOUSE,
                    push,
                    volatile: false,
                });
            }
        }
    }
}

fn block(at: Vec3, turn: Quat, size: Vec3, color: Vec3, seed: f32) -> (usize, Thing) {
    let mut thing = Thing::new(at, turn, size, color);
    thing.state[3] = seed;
    (BOX, thing)
}

fn toholampi(land: &Land, models: &[Model], all: &mut Vec<(usize, Thing)>, walls: &[Vec3; 5], grey: Vec3) {
    let layout = land.map.layout();
    for (base, angle) in layout.bases.iter().zip(layout.turns) {
        let turn = Quat::from_rotation_y(angle);
        for k in -2..=2 {
            let at = *base + turn * vec3(104., 0., k as f32 * 74.);
            all.push((HANGAR, Thing::new(at, turn, vec3(63., 14., 54.), vec3(0.19, 0.22, 0.19))));
        }
        for (k, number) in [2, 5, 0, 10].into_iter().enumerate() {
            let at = *base + turn * vec3(52., 0., -90. + k as f32 * 40.);
            park(
                all,
                models,
                number,
                at.with_y(land.surface(at)),
                turn * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            );
        }
        let at = *base + turn * vec3(112., 0., -195.);
        all.push((TOWER, Thing::new(at, turn, vec3(14., 33., 14.), grey)));
    }
    let coord = |a, b| f32::from(i16::from_le_bytes([a, b]));
    // The parish church's long nave and stepped tower beside Kirkkotie.
    let church = vec3(1494., land.ground(1494., 61.), 61.);
    all.push((CHURCH, Thing::new(church, Quat::from_rotation_y(-1.63), vec3(39., 35., 28.), walls[2])));
    for &[a, b, c, d] in include_bytes!("../../assets/toholampi/turbines.bin").as_chunks::<4>().0 {
        let (x, z) = (coord(a, b), coord(c, d));
        let at = vec3(x, land.ground(x, z), z);
        let color = Vec3::splat(0.73);
        all.push((MAST, Thing::new(at, Quat::IDENTITY, Vec3::splat(155.), color)));
        all.push((BOX, Thing::new(at + vec3(0., 152., 0.), Quat::IDENTITY, vec3(6., 6., 14.), color)));
        let hub = at + vec3(0., 155., 7.);
        all.push((ROTOR, Thing::new(hub, Quat::IDENTITY, Vec3::splat(75.), color)));
    }
}

/// The most scenery in one picture. Leaves room for planes, missiles and debris.
const LIMIT: usize = 3600;

/// Keep landmarks and the houses that look largest from here.
pub fn nearby(still: &[(usize, Thing)], eye: Vec3, seconds: f32) -> Vec<(usize, Thing)> {
    let distance = |t: &Thing| t.at.distance_squared(eye);
    let mut things = Vec::with_capacity(still.len().min(LIMIT));
    for (model, t) in still {
        if t.stretch.length_squared() < 1e-4 {
            continue;
        }
        let reach = match *model {
            m if BUILDINGS.contains(&m) || m == RIVITALO || m == RUIN_HOUSE => {
                (t.stretch.max_element() * 440.).clamp(2000., 15000.)
            }
            RUIN_HANGAR => 15000.,
            LEG => 1500.,
            HEDGE => 950.,
            ROWAN => 1900.,
            CAR => 420.,
            TRUCK => 700.,
            BOAT => 1100.,
            LAMP_POST => 550.,
            POWER_POLE => 600.,
            FENCE => 350.,
            WINDSOCK => 800.,
            HAY_BALE => 650.,
            DOCK => 900.,
            WOODPILE => 300.,
            // Small things are nothing but a flicker from far away.
            BOX | MAST | CONTAINER | TANKER => (t.stretch.max_element() * 560.).min(15000.),
            0..CARRIER => 8000.,
            _ => 16000.,
        };
        if distance(t) < reach * reach {
            let mut thing = *t;
            if *model == ROTOR {
                let phase = (t.at.x * 0.01).sin();
                thing.turn = Quat::from_rotation_z(seconds * (0.91 + phase * 0.06) + phase).to_array();
            }
            things.push((*model, thing));
        }
    }
    if things.len() > LIMIT {
        let rank = |(model, t): &(usize, Thing)| match *model {
            POWER_POLE | FENCE => 14. * distance(t),
            CAR | TRUCK | LAMP_POST | HAY_BALE | DOCK | WOODPILE => 12. * distance(t),
            BOAT => 6. * distance(t),
            HEDGE | ROWAN => 5. * distance(t),
            WINDSOCK => 0.,
            // As if a house 14 m wide. A school shows from farther away than a shed.
            m if BUILDINGS.contains(&m) || m == RIVITALO => distance(t) * (14. / t.stretch.max_element()).powi(2),
            _ => 0.,
        };
        things.select_nth_unstable_by(LIMIT, |a, b| rank(a).total_cmp(&rank(b)));
        things.truncate(LIMIT);
    }
    things
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valley_towns_fit_the_scenery_budget() {
        let land = Map::Aavasaksa.detailed();
        let all = stand(&land, &crate::gfx::assets::models().1);
        assert!(all.iter().filter(|(m, _)| BUILDINGS.contains(m)).count() > 10_000);
        for kind in BUILDINGS.into_iter().chain([LOOKOUT, ROWAN, HEDGE, TOWER, TANKER, CONTAINER]) {
            assert!(all.iter().any(|(m, _)| *m == kind), "missing model {kind}");
        }
        let decks: Vec<_> = all.iter().filter(|(m, _)| *m == SPAN).map(|(_, t)| t).take(13).collect();
        assert_eq!(decks.len(), 13);
        let edge = |t: &Thing, sign: f32| t.at + Quat::from_array(t.turn) * Vec3::X * (t.stretch.x * 0.25 * sign);
        for pair in decks.windows(2) {
            assert!(edge(pair[0], 1.).distance(edge(pair[1], -1.)) < 0.04);
        }
        for at in [edge(decks[0], -1.), edge(decks[12], 1.)] {
            let bank = land.ground(at.x, at.z);
            assert!(bank > 0. && (at.y - bank).abs() < 0.1);
        }
        for at in towns(&land) {
            let visible = nearby(&all, at.with_y(250.), 0.);
            assert!((100..=LIMIT).contains(&visible.len()));
            assert!(visible.iter().any(|(_, t)| t.at.x == 2752. && t.at.z == -4920.), "bridge");
        }
    }

    #[test]
    fn toholampi_has_land_bases_and_turning_rotors_within_budget() {
        let land = Map::Toholampi.detailed();
        let all = stand(&land, &crate::gfx::assets::models().1);
        assert!(all.iter().all(|(m, _)| *m != CARRIER));
        for kind in [CHURCH, SPAN, PIER] {
            assert!(all.iter().any(|(m, t)| *m == kind && t.stretch.min_element() > 0.));
        }
        assert!(all.iter().filter(|(m, _)| BUILDINGS.contains(m)).count() > 9000);
        let town = nearby(&all, vec3(570., 300., -850.), 0.);
        assert!((200..=LIMIT).contains(&town.len()));
        let eye = vec3(2720., 230., -10300.);
        let rotor = |time| nearby(&all, eye, time).into_iter().find(|(m, _)| *m == ROTOR).unwrap().1;
        assert_eq!(rotor(0.).at, rotor(1.).at);
        assert_ne!(rotor(0.).turn, rotor(1.).turn);
    }

    #[test]
    fn there_are_towns_on_dry_land() {
        let land = Map::Island.detailed();
        let towns = towns(&land);
        assert!(towns.len() >= 4, "{towns:?}");
        let all = stand(&land, &crate::gfx::assets::models().1);
        let houses = all.iter().filter(|t| (t.0 == BOX || BUILDINGS.contains(&t.0)) && t.1.at.y < 400.).count();
        assert!((200..900).contains(&houses), "{houses}");
    }

    #[test]
    fn map_assets_break_down_when_struck() {
        let land = Map::Toholampi.detailed();
        let (_, models, parts) = crate::gfx::assets::models_with_parts();
        let mut assets = MapAssets::new(&land, &models);
        let mut effects = Effects::new();
        // Find a wind turbine rotor and destroy it with gunfire.
        let rotor_idx = assets.still.iter().position(|(m, _)| *m == ROTOR).expect("toholampi has turbines");
        let rotor_at = assets.still[rotor_idx].1.at;
        assert!(assets.still[rotor_idx].1.stretch.x > 50.);
        assert!(assets.hit_bullet(rotor_at, Vec3::NEG_Z * 500., 60., &mut effects, &parts));
        assert_eq!(assets.still[rotor_idx].1.stretch, Vec3::ZERO);

        // Destroy a house and advance the collapse animation into a full-footprint 3D ruin shell.
        let house_idx = assets.still.iter().position(|(m, _)| BUILDINGS.contains(m)).expect("toholampi has houses");
        let orig_stretch = assets.still[house_idx].1.stretch;
        let house_at = assets.still[house_idx].1.at + Vec3::Y * (orig_stretch.y * 0.4);
        let house = assets.still[house_idx];
        let visible =
            |assets: &MapAssets, eye| assets.nearby(eye, 0.).into_iter().find(|(_, t)| t.at == house.1.at).unwrap().0;
        let style = BUILDINGS.iter().position(|m| *m == house.0).unwrap();
        assert_eq!(visible(&assets, house_at), CLOSE_BUILDINGS + style);
        assert_eq!(visible(&assets, house_at + Vec3::Y * 355.), house.0);
        assert!(assets.hit_bullet(house_at, Vec3::NEG_Z * 500., 80., &mut effects, &parts));
        for _ in 0..40 {
            assets.step(0.05, &mut effects);
            effects.step(&land, Vec3::ZERO, 0.05);
        }
        assert_eq!(assets.still[house_idx].0, RUIN_HOUSE);
        assert_eq!(visible(&assets, house_at), RUIN_HOUSE);
        assert_eq!(assets.still[house_idx].1.stretch, orig_stretch);
    }

    #[test]
    fn close_props_populate_all_maps() {
        let (_, models) = crate::gfx::assets::models();
        for map in Map::ALL {
            let land = map.detailed();
            let all = stand(&land, &models);
            let count = |id| all.iter().filter(|(m, _)| *m == id).count();
            let (cars, lamps, bales, docks, woods, poles, fences, socks, rivitalos) = (
                count(CAR),
                count(LAMP_POST),
                count(HAY_BALE),
                count(DOCK),
                count(WOODPILE),
                count(POWER_POLE),
                count(FENCE),
                count(WINDSOCK),
                count(RIVITALO),
            );
            let assets = MapAssets::new(&land, &models);
            let moving: usize = assets.traffic.iter().map(|r| r.count).sum();
            let boats = assets.boats.len();
            println!(
                "{map:?}: rivitalos={rivitalos} cars={cars} lamps={lamps} bales={bales} docks={docks} woodpiles={woods} poles={poles} fences={fences} windsocks={socks} routes={} moving={moving} boats={boats}",
                assets.traffic.len()
            );
            assert!(cars > 0, "{map:?} cars");
            assert!(lamps > 0, "{map:?} lamps");
            if map != Map::Island {
                assert!(bales > 0, "{map:?} bales");
            }
            assert!(woods > 0, "{map:?} woodpiles");
            assert!(fences > 0, "{map:?} fences");
            assert!(socks > 0, "{map:?} windsocks");
            assert!(!assets.traffic.is_empty(), "{map:?} traffic routes");
            // Verify close-range swap works on every map including Island.
            let house = assets.still.iter().find(|(m, _)| BUILDINGS.contains(m)).unwrap();
            let style = BUILDINGS.iter().position(|m| *m == house.0).unwrap();
            let eye = house.1.at + Vec3::Y * 10.;
            let swapped = assets.nearby(eye, 0.).into_iter().find(|(_, t)| t.at == house.1.at).unwrap().0;
            assert_eq!(swapped, CLOSE_BUILDINGS + style, "{map:?} close building swap");
        }
    }

    #[test]
    fn moving_traffic_advances_cleanly_on_dry_ground() {
        let (_, models) = crate::gfx::assets::models();
        for map in Map::ALL {
            let land = map.detailed();
            let assets = MapAssets::new(&land, &models);
            let total_vehicles: usize = assets.traffic.iter().map(|r| r.count).sum();
            assert!((30..=45).contains(&total_vehicles), "{map:?} moving vehicles={total_vehicles}");
            let route = &assets.traffic[0];
            let (p0, d0) = sample_route(route, route.phase * route.length);
            let (p5, d5) = sample_route(route, route.phase * route.length + 5. * route.speed);
            let moved = p0.with_y(0.).distance(p5.with_y(0.));
            assert!(moved > 20., "{map:?} route did not advance enough: {moved}");
            assert!(land.ground(p0.x, p0.z) > 0.5 && land.ground(p5.x, p5.z) > 0.5, "{map:?} wet traffic");
            // Verify nearby(eye, seconds) emits moved vehicles between t=0 and t=5.
            let eye = p0.with_y(p0.y + 40.);
            let lane0 = p0 + vec3(-d0.z, 0., d0.x) * 1.7;
            let lane5 = p5 + vec3(-d5.z, 0., d5.x) * 1.7;
            let v0 = assets.nearby(eye, 0.);
            let v5 = assets.nearby(eye, 5.);
            assert!(
                v0.iter().any(|(m, t)| (*m == CAR || *m == TRUCK) && t.at.distance(lane0) < 0.5),
                "{map:?} vehicle missing at t=0"
            );
            assert!(
                v5.iter().any(|(m, t)| (*m == CAR || *m == TRUCK) && t.at.distance(lane5) < 0.5),
                "{map:?} vehicle missing at t=5"
            );
            // Verify all boat route points sit in open water.
            for br in &assets.boats {
                let (bp0, _) = sample_route(br, br.phase * br.length);
                let (bp5, _) = sample_route(br, br.phase * br.length + 5. * br.speed);
                assert!(land.ground(bp0.x, bp0.z) < -1.0 && land.ground(bp5.x, bp5.z) < -1.0, "{map:?} boat grounded");
                assert!(bp0.distance(bp5) > 10., "{map:?} boat did not move");
            }
        }
    }
}
