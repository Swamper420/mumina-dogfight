//! Ships, hangars and towns, which only stand around.

use dogfight_rules::Random;
use dogfight_rules::land::{Land, Map};
use glam::{Quat, Vec3, vec3};

use crate::gfx::Thing;
use crate::gfx::assets::{BOX, CARRIER, HOUSE, MAST, Model, ROTOR};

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
    let mut dice = Random(0x70_0A15);
    let mut places: Vec<(f32, Vec3)> = Vec::new();
    for _ in 0..6000 {
        let at = vec3(dice.both(), 0., dice.both()) * 10_500.;
        let around = [(0., 0.), (190., 0.), (-190., 0.), (0., 190.), (0., -190.), (120., 120.), (-120., -120.)];
        let (low, high) = around.iter().fold((f32::MAX, f32::MIN), |(low, high), (dx, dz)| {
            let h = land.ground(at.x + dx, at.z + dz);
            (low.min(h), high.max(h))
        });
        if low > 3. && high - low < 75. && at.distance(land.map.layout().field) > 2300. {
            // Better close to the water.
            places.push((high - low + high * 0.12, at));
        }
    }
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut towns: Vec<Vec3> = Vec::new();
    for (_, at) in places {
        if towns.len() < 6 && towns.iter().all(|t| t.distance(at) > 2300.) {
            towns.push(at);
        }
    }
    towns
}

pub fn stand(land: &Land, models: &[Model]) -> Vec<(usize, Thing)> {
    let mut all = Vec::new();
    let mut dice = Random(0xD0_6F16_4700);
    let layout = land.map.layout();
    if layout.carriers {
        for (base, turn) in layout.bases.iter().zip(layout.turns) {
            // The keel is under water.
            let at = *base - Vec3::Y * 5.5;
            let stretch = Vec3::splat(models[CARRIER].scale);
            all.push((CARRIER, Thing::new(at, Quat::from_rotation_y(turn), stretch, Vec3::ONE)));
        }
    }
    let field = Quat::from_rotation_y(layout.field_turn);
    let grey = vec3(0.34, 0.36, 0.36);
    for i in 0..6 {
        let at = layout.field + field * vec3(292., 0., -330. + i as f32 * 132.);
        all.push(block(at, field, vec3(52., 17., 76.), grey * (0.8 + 0.08 * i as f32), i as f32));
    }
    // The tower.
    let tower = layout.field + field * vec3(150., 0., -560.);
    all.push(block(tower, field, vec3(9., 31., 9.), vec3(0.55, 0.54, 0.5), 9.));
    all.push(block(tower + Vec3::Y * 31., field, vec3(14., 6., 14.), vec3(0.09, 0.11, 0.12), 9.5));

    let walls = [
        vec3(0.62, 0.56, 0.46),
        vec3(0.55, 0.40, 0.30),
        vec3(0.66, 0.65, 0.62),
        vec3(0.42, 0.44, 0.47),
        vec3(0.60, 0.50, 0.34),
    ];
    if land.map == Map::Aavasaksa {
        // The Torne crossing, from Finlandsvägen to Tullitie. Deck and concrete piers.
        let bridge = Quat::from_rotation_y(-0.314);
        let middle = vec3(2752., 6., -4920.);
        all.push(block(middle, bridge, vec3(495., 2., 12.), grey * 0.6, -1.));
        for i in -4..=4 {
            let at = middle + bridge * vec3(i as f32 * 51., -7., 0.);
            all.push(block(at, bridge, vec3(3., 7., 10.), grey, -1.));
        }
        // Observation tower at the summit.
        let top = vec3(4510., land.ground(4510., -7000.), -7000.);
        all.push(block(top, Quat::IDENTITY, vec3(6., 12., 6.), walls[1], 1.));
        all.push(block(top + Vec3::Y * 12., Quat::IDENTITY, vec3(9., 3., 9.), walls[2], 2.));
    }
    if land.map == Map::Toholampi {
        toholampi(land, &mut all, &walls, grey);
    }
    let houses: &[u8] = match land.map {
        Map::Island => &[],
        Map::Aavasaksa => include_bytes!("../../assets/aavasaksa/houses.bin"),
        Map::Toholampi => include_bytes!("../../assets/toholampi/houses.bin"),
    };
    if !houses.is_empty() {
        for &[x0, x1, z0, z1, w, d, h, yaw] in houses.as_chunks::<8>().0 {
            let x = f32::from(i16::from_le_bytes([x0, x1]));
            let z = f32::from(i16::from_le_bytes([z0, z1]));
            let at = vec3(x, land.ground(x, z), z);
            let local = field.inverse() * (at - layout.field);
            if at.y <= 0. || (local.x.abs() < 360. && local.z.abs() < 1540.) {
                continue;
            }
            let turn = Quat::from_rotation_y(f32::from(yaw) * std::f32::consts::TAU / 256.);
            let size = vec3(f32::from(w), f32::from(h) + 1., f32::from(d));
            let color = walls[(dice.roll() * 4.99) as usize] * (0.5 + 0.4 * dice.roll());
            let mut house = Thing::new(at - Vec3::Y, turn, size, color);
            house.state[3] = dice.roll() * 50.;
            all.push((HOUSE, house));
        }
        return all;
    }
    for town in towns(land) {
        let turn = Quat::from_rotation_y(dice.roll() * 3.);
        for i in -5..=5 {
            for j in -5..=5 {
                let far = vec3(i as f32, 0., j as f32).length();
                if dice.roll() < far * 0.17 - 0.1 {
                    continue;
                }
                let shift = vec3(i as f32 * 41. + dice.both() * 5., 0., j as f32 * 36. + dice.both() * 5.);
                let at = town + turn * shift;
                let ground = land.ground(at.x, at.z);
                if ground < 3. {
                    continue;
                }
                let tall = 10. + (1. - far / 8.).max(0.).powi(2) * 34. * dice.roll().powi(2) + dice.roll() * 5.;
                let size = vec3(14. + dice.roll() * 12., tall, 12. + dice.roll() * 12.);
                let color = walls[(dice.roll() * 4.99) as usize] * (0.7 + 0.4 * dice.roll());
                all.push(block(at.with_y(ground - 4.), turn, size, color, dice.roll() * 50.));
            }
        }
    }
    all
}

/// The array sweeps over a striped tower until the final impact.
pub fn radar(things: &mut Vec<(usize, Thing)>, at: Vec3, remaining: u8, seconds: f32) {
    let grey = vec3(0.35, 0.38, 0.4);
    let orange = vec3(1., 0.24, 0.025);
    let base = at - Vec3::Y * 54.;
    things.push(block(base, Quat::IDENTITY, vec3(44., 10., 44.), grey * 0.5, 1.));
    if remaining == 0 {
        return;
    }
    for i in 0..4 {
        let color = if i % 2 == 0 { orange } else { Vec3::splat(0.85) };
        things.push(block(base + Vec3::Y * (10. + i as f32 * 10.), Quat::IDENTITY, vec3(15., 10., 15.), color, 3.));
    }
    let turn = Quat::from_rotation_y(seconds * 1.3);
    for i in -2..=2 {
        let angle = i as f32 * 0.25;
        let centre = at + turn * vec3(44. * angle.sin(), -5., 44. * (angle.cos() - 1.));
        let facing = turn * Quat::from_rotation_y(angle);
        things.push(block(centre, facing, vec3(11., 16., 3.), grey, 5.));
        things.push(block(centre + Vec3::Y * 16., facing, vec3(11., 2., 3.), orange, 5.));
    }
}

fn block(at: Vec3, turn: Quat, size: Vec3, color: Vec3, seed: f32) -> (usize, Thing) {
    let mut thing = Thing::new(at, turn, size, color);
    thing.state[3] = seed;
    (BOX, thing)
}

fn toholampi(land: &Land, all: &mut Vec<(usize, Thing)>, walls: &[Vec3; 5], grey: Vec3) {
    let layout = land.map.layout();
    for (base, angle) in layout.bases.iter().zip(layout.turns) {
        let turn = Quat::from_rotation_y(angle);
        for k in -2..=2 {
            let at = *base + turn * vec3(104., 0., k as f32 * 74.);
            all.push(block(at, turn, vec3(63., 14., 54.), grey, -1.));
        }
        let at = *base + turn * vec3(112., 0., -195.);
        all.push(block(at, turn, vec3(10., 26., 10.), walls[2], 1.));
        all.push(block(at + Vec3::Y * 26., turn, vec3(15., 5., 15.), grey * 0.4, 2.));
    }
    // Extend the decks to dry land where the valley's narrow channels were widened.
    let coord = |a, b| f32::from(i16::from_le_bytes([a, b]));
    for &[a, b, c, d, e, f, g, h] in include_bytes!("../../assets/toholampi/bridges.bin").as_chunks::<8>().0 {
        let start = vec3(coord(a, b), 0., coord(c, d));
        let end = vec3(coord(e, f), 0., coord(g, h));
        let axis = (end - start).normalize();
        let bank = |mut at: Vec3, step: Vec3| {
            for _ in 0..6 {
                if land.ground(at.x, at.z) > 0. {
                    break;
                }
                at += step * 8.;
            }
            at.with_y(land.surface(at))
        };
        let left = bank(start, -axis);
        let right = bank(end, axis);
        let turn = Quat::from_rotation_y(-axis.z.atan2(axis.x));
        let at = left.lerp(right, 0.5).with_y(left.y.max(right.y).max(3.));
        all.push(block(at, turn, vec3(left.distance(right) + 10., 1.4, 11.), grey * 0.6, -1.));
        for side in [-1., 1.] {
            let pier = at + axis * (side * 14.);
            all.push(block(pier.with_y(0.), turn, vec3(2., at.y, 9.), grey, -1.));
        }
    }
    // The parish church's long nave and stepped tower beside Kirkkotie.
    let church = vec3(1494., land.ground(1494., 61.), 61.);
    let tower = church + vec3(-1., 0., -17.);
    all.push(block(tower, Quat::IDENTITY, vec3(8., 22., 8.), walls[2], -1.));
    all.push(block(tower + Vec3::Y * 22., Quat::IDENTITY, vec3(6., 6., 6.), walls[0], 3.));
    all.push(block(tower + Vec3::Y * 28., Quat::IDENTITY, vec3(3., 7., 3.), grey * 0.24, -1.));
    let nave = Thing::new(church, Quat::from_rotation_y(1.63), vec3(38., 16., 17.), walls[2]);
    all.push((HOUSE, nave));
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

/// Keep landmarks and the nearest houses. Leave room for planes, missiles and debris.
pub fn nearby(still: &[(usize, Thing)], eye: Vec3, seconds: f32) -> Vec<(usize, Thing)> {
    const LIMIT: usize = 720;
    let distance = |t: &Thing| t.at.distance_squared(eye);
    let mut things = Vec::with_capacity(still.len().min(LIMIT));
    for (model, t) in still {
        let reach = if *model == HOUSE { (t.stretch.max_element() * 235.).clamp(1800., 9000.) } else { 9000. };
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
        let rank = |(model, t): &(usize, Thing)| if *model == HOUSE { distance(t) } else { 0. };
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
        assert!(all.len() > 3000);
        for at in towns(&land) {
            let visible = nearby(&all, at.with_y(250.), 0.);
            assert!((100..=720).contains(&visible.len()));
            assert!(visible.iter().any(|(_, t)| t.at.x == 2752. && t.at.z == -4920.), "bridge");
        }
    }

    #[test]
    fn toholampi_has_land_bases_and_turning_rotors_within_budget() {
        let land = Map::Toholampi.detailed();
        let all = stand(&land, &crate::gfx::assets::models().1);
        assert!(all.iter().all(|(m, _)| *m != CARRIER));
        assert!(all.iter().filter(|(m, _)| *m == HOUSE).count() > 1500);
        let town = nearby(&all, vec3(570., 300., -850.), 0.);
        assert!((200..=720).contains(&town.len()));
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
        let houses = all.iter().filter(|t| t.0 == BOX && t.1.at.y < 400.).count();
        assert!((200..900).contains(&houses), "{houses}");
    }
}
