//! Ships, hangars and towns, which only stand around.

use dogfight_rules::land::Land;
use dogfight_rules::{BASE_TURNS, BASES, FIELD, FIELD_TURN, Random};
use glam::{Quat, Vec3, vec3};

use crate::gfx::Thing;
use crate::gfx::assets::{BOX, CARRIER, Model};

/// The flattest places near the sea, where people live.
pub fn towns(land: &Land) -> Vec<Vec3> {
    let mut dice = Random(0x70_0A15);
    let mut places: Vec<(f32, Vec3)> = Vec::new();
    for _ in 0..6000 {
        let at = vec3(dice.both(), 0., dice.both()) * 10_500.;
        let around = [(0., 0.), (190., 0.), (-190., 0.), (0., 190.), (0., -190.), (120., 120.), (-120., -120.)];
        let (low, high) = around.iter().fold((f32::MAX, f32::MIN), |(low, high), (dx, dz)| {
            let h = land.ground(at.x + dx, at.z + dz);
            (low.min(h), high.max(h))
        });
        if low > 3. && high - low < 75. && at.distance(FIELD) > 2300. {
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
    for (base, turn) in BASES.iter().zip(BASE_TURNS) {
        // The keel is under water.
        let at = *base - Vec3::Y * 5.5;
        let stretch = Vec3::splat(models[CARRIER].scale);
        all.push((CARRIER, Thing::new(at, Quat::from_rotation_y(turn), stretch, Vec3::ONE)));
    }

    let field = Quat::from_rotation_y(FIELD_TURN);
    let mut block = |at: Vec3, turn: Quat, size: Vec3, color: Vec3, seed: f32| {
        let mut thing = Thing::new(at, turn, size, color);
        thing.state[3] = seed;
        all.push((BOX, thing));
    };
    let grey = vec3(0.34, 0.36, 0.36);
    for i in 0..6 {
        let at = FIELD + field * vec3(292., 0., -330. + i as f32 * 132.);
        block(at, field, vec3(52., 17., 76.), grey * (0.8 + 0.08 * i as f32), i as f32);
    }
    // The tower.
    let tower = FIELD + field * vec3(150., 0., -560.);
    block(tower, field, vec3(9., 31., 9.), vec3(0.55, 0.54, 0.5), 9.);
    block(tower + Vec3::Y * 31., field, vec3(14., 6., 14.), vec3(0.09, 0.11, 0.12), 9.5);

    let walls = [
        vec3(0.62, 0.56, 0.46),
        vec3(0.55, 0.40, 0.30),
        vec3(0.66, 0.65, 0.62),
        vec3(0.42, 0.44, 0.47),
        vec3(0.60, 0.50, 0.34),
    ];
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
                block(at.with_y(ground - 4.), turn, size, color, dice.roll() * 50.);
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_towns_on_dry_land() {
        let land = Land::unpack(include_bytes!("../../assets/land.bin"));
        let towns = towns(&land);
        assert!(towns.len() >= 4, "{towns:?}");
        let all = stand(&land, &crate::gfx::assets::models().1);
        let houses = all.iter().filter(|t| t.0 == BOX && t.1.at.y < 400.).count();
        assert!((200..900).contains(&houses), "{houses}");
    }
}
