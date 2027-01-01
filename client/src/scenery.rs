//! Ships, hangars and towns, which only stand around.

use dogfight_rules::Random;
use dogfight_rules::land::{Land, Map};
use dogfight_rules::message::Weapon;
use glam::{Quat, Vec3, vec3};

use crate::effects::{AirframeState, Effects};
use crate::gfx::Thing;
use crate::gfx::assets::{BOX, CARRIER, HANGAR, HOUSE, LEG, MAST, Model, PARTS, Part, RADAR_PANEL, ROTOR};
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
    all.push(block(tower, field, vec3(9., 31., 9.), vec3(0.55, 0.54, 0.5), 9.));
    all.push(block(tower + Vec3::Y * 31., field, vec3(14., 6., 14.), vec3(0.09, 0.11, 0.12), 9.5));

    let walls = if land.map == Map::Island {
        [
            vec3(0.62, 0.56, 0.46),
            vec3(0.55, 0.40, 0.30),
            vec3(0.66, 0.65, 0.62),
            vec3(0.42, 0.44, 0.47),
            vec3(0.60, 0.50, 0.34),
        ]
    } else {
        // Authentic Finnish / Swedish valley timber colors: punamulta red, ochre yellow, white, slate-blue, pine.
        [
            vec3(0.46, 0.11, 0.075),
            vec3(0.62, 0.46, 0.17),
            vec3(0.68, 0.67, 0.63),
            vec3(0.34, 0.41, 0.48),
            vec3(0.38, 0.27, 0.18),
        ]
    };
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
        toholampi(land, models, &mut all, &walls, grey);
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
                let seed = dice.roll() * 50.;
                if tall < 17. {
                    // Those that are not tall have a proper roof.
                    let mut house = Thing::new(at.with_y(ground - 3.), turn, size + Vec3::Y * 3., color);
                    house.state[3] = seed;
                    all.push((HOUSE, house));
                    continue;
                }
                all.push(block(at.with_y(ground - 4.), turn, size, color, seed));
                // What cools the upper floors, and where the lift ends.
                let roof = at.with_y(ground - 4. + tall);
                all.push(block(roof + turn * vec3(size.x * 0.2, 0., 0.), turn, vec3(4., 3.2, 5.), color * 0.8, -1.));
                all.push(block(roof - turn * vec3(size.x * 0.22, 0., 2.), turn, vec3(3., 1.6, 2.4), grey, -1.));
            }
        }
    }
    all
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
    let dark = Vec3::splat(0.03);
    let mut add =
        |place: Vec3, wide: Vec3, color| all.push(block(at + turn * (place * size), turn, wide * size, color, -1.));
    add(vec3(0., 0.8, 0.8), vec3(2.5, 2.3, 6.2), color);
    add(vec3(0., 0.8, -3.4), vec3(2.4, 2.5, 1.9), color * 0.8);
    add(vec3(0., 2.1, -4.1), vec3(2.1, 0.9, 0.7), dark);
    for z in [-3.3, 1.2, 2.8] {
        add(vec3(0., 0.25, z), vec3(2.6, 0.8, 1.), dark);
    }
}

/// Planes, tankers and a windsock between the hangars and the taxiway.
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
    // Containers and fuel tanks.
    for k in 0..7 {
        let color = [vec3(0.32, 0.09, 0.05), vec3(0.08, 0.18, 0.26), vec3(0.30, 0.31, 0.27)][k % 3];
        let at = on(252. - (k % 2) as f32 * 4., 170. + k as f32 * 7.);
        all.push(block(at, field, vec3(12., 2.6, 2.5), color, -1.));
    }
    // Lamp posts along the apron.
    for k in 0..6 {
        let at = on(262., -330. + k as f32 * 132. + 66.);
        all.push((MAST, Thing::new(at, field, vec3(9., 19., 9.), Vec3::splat(0.4))));
        all.push(block(at + Vec3::Y * 18.6, field, vec3(1.2, 0.7, 4.5), Vec3::splat(0.55), -1.));
    }
}

/// The early-warning phased-array sweeps over a striped tower, progressively shedding array
/// panels as missiles strike it (`remaining` 3 -> 2 -> 1 -> 0).
pub fn radar(things: &mut Vec<(usize, Thing)>, at: Vec3, remaining: u8, seconds: f32) {
    let grey = vec3(0.35, 0.38, 0.40);
    let orange = vec3(1., 0.24, 0.025);
    let base = at - Vec3::Y * 54.;
    let dmg = f32::from(3_u8.saturating_sub(remaining)) / 3.;
    let mut bunker = block(base, Quat::IDENTITY, vec3(44., 10., 44.), grey * 0.5, 1.);
    bunker.1.state[1] = dmg * 0.9;
    things.push(bunker);
    if remaining == 0 {
        return;
    }
    // Tower tiers show progressive battle scorching and tilt slightly when crippled.
    let lean = if remaining == 1 { Quat::from_rotation_z(0.08) } else { Quat::IDENTITY };
    for i in 0..4 {
        let color = if i % 2 == 0 { orange } else { Vec3::splat(0.85) };
        let mut tier = block(base + Vec3::Y * (10. + i as f32 * 10.), lean, vec3(15., 10., 15.), color, 3.);
        tier.1.state[1] = dmg * (0.4 + 0.2 * i as f32);
        things.push(tier);
    }
    // Damaged radar sweeps slower and stutters.
    let pace = match remaining {
        3 => 1.3,
        2 => 0.72,
        _ => 0.22,
    };
    let turn = lean * Quat::from_rotation_y(seconds * pace);
    let panels: &[i32] = match remaining {
        3 => &[-2, -1, 0, 1, 2],
        2 => &[-1, 0, 1],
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

    if prev >= 3 && now <= 2 {
        shed_panel(effects, -2);
        shed_panel(effects, 2);
        effects.explosion(at, Vec3::Y * 10., 0.9);
    }
    if prev >= 2 && now <= 1 {
        shed_panel(effects, -1);
        shed_panel(effects, 1);
        effects.explosion(at, Vec3::Y * 14., 1.1);
    }
    if now == 0 {
        shed_panel(effects, 0);
        effects.explosion(at, Vec3::Y * 18., 1.6);
        effects.blaze(base + Vec3::Y * 10., 2.2, 120.);
        effects.scorch(base, 42.);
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

/// Live destructible state of all map assets on the current map.
pub struct MapAssets {
    pub still: Vec<(usize, Thing)>,
    props: Vec<PropState>,
}

impl MapAssets {
    pub fn new(land: &Land, models: &[Model]) -> Self {
        let still = stand(land, models);
        let mut props = Vec::with_capacity(still.len());
        for (model, t) in &still {
            let (kind, max_hp, center, radius) = match *model {
                m if m < CARRIER => (PropKind::ParkedJet(m), 35., t.at, (t.stretch.x * 0.72).clamp(6., 12.)),
                HOUSE => {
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
                BOX => {
                    // Distinguish long bridge spans (keep static) vs volatile fuel trucks/containers vs buildings.
                    if t.stretch.x > 60. || t.stretch.z > 60. {
                        (PropKind::Static, 1., t.at, 0.)
                    } else if t.stretch.y < 4.5 && t.stretch.max_element() < 15. {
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
        Self { still, props }
    }

    pub fn nearby(&self, eye: Vec3, seconds: f32) -> Vec<(usize, Thing)> {
        nearby(&self.still, eye, seconds)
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
        for (i, p) in self.props.iter().enumerate() {
            if p.kind == PropKind::Static || p.destroyed || p.radius <= 0. {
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
        self.apply_damage(i, damage, velocity.normalize_or(Vec3::Y) * 18., effects, parts);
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
                victims.push((i, damage * falloff, push));
            }
        }
        for (i, dmg, push) in victims {
            self.apply_damage(i, dmg, push, effects, parts);
        }
    }

    fn apply_damage(&mut self, i: usize, damage: f32, push: Vec3, effects: &mut Effects, parts: &[[Part; PARTS]]) {
        if self.props[i].destroyed || self.props[i].kind == PropKind::Static {
            return;
        }
        self.props[i].hp = (self.props[i].hp - damage).max(0.);
        let frac = 1. - self.props[i].hp / self.props[i].max_hp;
        self.still[i].1.state[1] = frac.clamp(0., 1.);
        if self.props[i].hp > 0. {
            // Visible dust / spark puff on non-lethal structural strike.
            effects.smoke(self.props[i].center, Vec3::Y * 5., 2.2, 1.8, 0.22, 0.45);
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
                // Snapping a turbine tower blasts off its spinning rotor & chars the tower top!
                if let Some(r_idx) = linked {
                    self.destroy(r_idx, push, effects, parts);
                }
                self.still[i].1.state[1] = 1.;
                self.still[i].1.stretch.y *= 0.62;
                effects.collapse_structure(self.props[i].center, vec3(10., 28., 10.), color, false);
            }
            PropKind::Volatile => {
                // Fuel trucks, supply containers & turbine nacelles detonate violently!
                if let Some(r_idx) = linked {
                    self.destroy(r_idx, push, effects, parts);
                }
                self.still[i].1.stretch = Vec3::ZERO;
                effects.collapse_structure(thing.at, thing.stretch, color, true);
            }
            PropKind::Hangar => {
                // Blow out the hangar roof/doors into flying debris, leaving a scorched burning shell!
                self.still[i].1.state[1] = 1.;
                self.still[i].1.stretch.y *= 0.52;
                effects.collapse_structure(thing.at, thing.stretch, color, true);
            }
            PropKind::House | PropKind::Building => {
                // Collapse the house/building into a low smoking charred ruin + flying roof/wall slabs!
                self.still[i].1.state[1] = 1.;
                self.still[i].1.stretch.y *= 0.24;
                effects.collapse_structure(thing.at, thing.stretch, color, false);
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
        if t.stretch.length_squared() < 1e-4 {
            continue;
        }
        let reach = match *model {
            HOUSE => (t.stretch.max_element() * 235.).clamp(1800., 9000.),
            LEG => 700.,
            // Small things are nothing but a flicker from far away.
            BOX | MAST => (t.stretch.max_element() * 330.).min(9000.),
            0..CARRIER => 4000.,
            _ => 9000.,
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
        let houses = all.iter().filter(|t| (t.0 == BOX || t.0 == HOUSE) && t.1.at.y < 400.).count();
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
    }
}
