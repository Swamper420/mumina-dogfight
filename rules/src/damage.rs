//! Structural and subsystem aircraft damage that feeds directly into flight physics,
//! control authority, engine propulsion, and 3D visual breakdown.

use glam::Vec3;

use crate::{HEALTH, smooth};

/// Bitmask flags for detached aerodynamic surfaces and damaged internal subsystems.
/// Bits 0..=5 align 1:1 with the client's `PART_LEFT_TIP..=PART_RIGHT_STAB` (`<< 4`).
pub mod bits {
    pub const LEFT_TIP: u8 = 1 << 0;
    pub const RIGHT_TIP: u8 = 1 << 1;
    pub const LEFT_FIN: u8 = 1 << 2;
    pub const RIGHT_FIN: u8 = 1 << 3;
    pub const LEFT_STAB: u8 = 1 << 4;
    pub const RIGHT_STAB: u8 = 1 << 5;
    pub const ENGINE: u8 = 1 << 6;
    pub const HYDRAULICS: u8 = 1 << 7;
    /// All six peripheral aerodynamic surfaces that can shear off in flight.
    pub const SURFACES: u8 = LEFT_TIP | RIGHT_TIP | LEFT_FIN | RIGHT_FIN | LEFT_STAB | RIGHT_STAB;
}

const ALL_SURFACES: [u8; 6] =
    [bits::LEFT_TIP, bits::RIGHT_TIP, bits::LEFT_FIN, bits::RIGHT_FIN, bits::LEFT_STAB, bits::RIGHT_STAB];

/// Live damage state of an aircraft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Damage {
    /// Detached surfaces and damaged subsystems (`bits::*`).
    pub bits: u8,
    /// Hull integrity from 0 (destroyed) to 1 (pristine).
    pub integrity: f32,
}

impl Default for Damage {
    fn default() -> Self {
        Self::PRISTINE
    }
}

/// Aerodynamic and propulsion penalties derived from [`Damage`].
#[derive(Clone, Copy, Debug)]
pub struct DamageEffects {
    /// Multiplier on wing lift coefficient (1.0 when intact).
    pub lift_scale: f32,
    /// Extra parasitic drag coefficient from torn skin and jagged stumps.
    pub drag_extra: f32,
    /// Multiplier on induced drag (missing wingtips reduce aspect ratio).
    pub induced_scale: f32,
    /// Asymmetric roll torque coefficient (+ rolls right wing down, - rolls left wing down).
    /// Multiplied by lift load in the flight model so pulling harder exaggerates wing-drop.
    pub roll_asymmetry: f32,
    /// Roll authority multiplier when rolling left vs right.
    pub roll_left: f32,
    pub roll_right: f32,
    /// Pitch authority multiplier (elevator/canard loss & hydraulic degradation).
    pub pitch_authority: f32,
    /// Subtle roll-coupling induced when pulling hard with one stabilizer missing.
    pub pitch_roll_couple: f32,
    /// Multiplier on directional (weathercock) keel stability and yaw damping.
    pub yaw_stability: f32,
    /// Multiplier on rudder yaw authority.
    pub yaw_authority: f32,
    /// Multiplier on available engine thrust.
    pub thrust_scale: f32,
    /// Multiplier on maximum afterburner bonus (0..=1).
    pub boost_scale: f32,
    /// Multiplier on control-surface actuator speed (hydraulics).
    pub actuator_scale: f32,
    /// Structural vibration / aerodynamic buffet intensity (0..=1).
    pub buffet: f32,
    /// Strength of engine compressor sputter (0..=1).
    pub sputter_chance: f32,
}

impl Damage {
    pub const PRISTINE: Self = Self { bits: 0, integrity: 1. };

    #[must_use]
    pub fn from_net(bits: u8, health: f32) -> Self {
        Self { bits, integrity: (health / HEALTH).clamp(0., 1.) }
    }

    #[must_use]
    pub fn has(self, flag: u8) -> bool {
        self.bits & flag != 0
    }

    #[must_use]
    pub fn any(self) -> bool {
        self.bits != 0 || self.integrity < 0.96
    }

    /// Maps detached surface bits `0..6` directly onto the client's 3D part bitmask (`PART_LEFT_TIP..=PART_RIGHT_STAB`).
    #[must_use]
    pub fn visual_mask(self) -> u16 {
        u16::from(self.bits & bits::SURFACES) << 4
    }

    #[must_use]
    pub fn lost_surfaces(self) -> u32 {
        (self.bits & bits::SURFACES).count_ones()
    }

    /// Update damage state after taking a hit.
    /// `local_dir` points from the victim toward the incoming hit in the victim's local frame
    /// (`+X` right wing, `+Y` up/tailfin, `+Z` tail/rear).
    /// Returns the bitmask of newly damaged surfaces/subsystems.
    pub fn inflict(&mut self, local_dir: Vec3, new_health: f32, heavy: bool, seed: u32) -> u8 {
        self.integrity = (new_health / HEALTH).clamp(0., 1.);
        if new_health <= 0. {
            return 0;
        }
        let before = self.bits;
        let hp = new_health.max(0.);

        // Up to 4 peripheral surfaces shear off as hull health crosses 78 / 56 / 34 / 16%.
        let wanted_surfaces = [78_f32, 56., 34., 16.].iter().filter(|&&t| hp <= t).count();
        let mut rng = seed ^ (hp.to_bits().wrapping_mul(0x9E37_79B9)) ^ u32::from(self.bits);
        while (self.bits & bits::SURFACES).count_ones() < wanted_surfaces as u32 {
            let mut best_bit = 0_u8;
            let mut best_score = -1e9_f32;
            for &bit in &ALL_SURFACES {
                if self.bits & bit != 0 {
                    continue;
                }
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let jitter = ((rng >> 16) as f32 / 65536.) * 0.65;
                let dir_bias = match bit {
                    bits::LEFT_TIP => (-local_dir.x).max(0.) * 1.4 + 0.25,
                    bits::RIGHT_TIP => local_dir.x.max(0.) * 1.4 + 0.25,
                    bits::LEFT_FIN => {
                        (-local_dir.x).max(0.) * 0.6 + local_dir.z.max(0.) * 0.9 + local_dir.y.max(0.) * 0.5
                    }
                    bits::RIGHT_FIN => {
                        local_dir.x.max(0.) * 0.6 + local_dir.z.max(0.) * 0.9 + local_dir.y.max(0.) * 0.5
                    }
                    bits::LEFT_STAB => (-local_dir.x).max(0.) * 0.9 + local_dir.z.max(0.) * 0.85,
                    bits::RIGHT_STAB => local_dir.x.max(0.) * 0.9 + local_dir.z.max(0.) * 0.85,
                    _ => 0.,
                };
                let score = dir_bias + jitter;
                if score > best_score {
                    best_score = score;
                    best_bit = bit;
                }
            }
            if best_bit == 0 {
                break;
            }
            self.bits |= best_bit;
        }

        // Engine damage from rear-aspect hits, heavy missile blasts, or deep hull damage.
        let rear_hit = local_dir.z > 0.35;
        if hp <= 38. || (hp <= 62. && (heavy || rear_hit)) {
            self.bits |= bits::ENGINE;
        }
        // Hydraulic line hits from heavy blasts or critical hull damage.
        if hp <= 24. || (hp <= 46. && heavy) {
            self.bits |= bits::HYDRAULICS;
        }

        self.bits & !before
    }

    /// Progressively restore damaged subsystems and sheared surfaces during base/airfield repairs.
    pub fn repair(&mut self, health: f32) {
        self.integrity = (health / HEALTH).clamp(0., 1.);
        if health >= 97. {
            self.bits = 0;
            return;
        }
        if health >= 45. {
            self.bits &= !bits::HYDRAULICS;
        }
        if health >= 65. {
            self.bits &= !bits::ENGINE;
        }
        let max_missing = [78_f32, 56., 34., 16.].iter().filter(|&&t| health <= t).count() as u32;
        while (self.bits & bits::SURFACES).count_ones() > max_missing {
            // Restore one surface at a time, starting with tips so balance recovers early.
            if let Some(&bit) = ALL_SURFACES.iter().find(|&&b| self.bits & b != 0) {
                self.bits &= !bit;
            } else {
                break;
            }
        }
    }

    /// Compute flight-model modifiers from the current damage state.
    /// `fbw_authority` in `0.5..=1.0` controls how well the jet's flight computer trims out asymmetry.
    #[must_use]
    pub fn effects(self, fbw_authority: f32) -> DamageEffects {
        let hull_loss = (1. - self.integrity).clamp(0., 1.);
        let left_tip = f32::from(u8::from(self.has(bits::LEFT_TIP)));
        let right_tip = f32::from(u8::from(self.has(bits::RIGHT_TIP)));
        let left_fin = f32::from(u8::from(self.has(bits::LEFT_FIN)));
        let right_fin = f32::from(u8::from(self.has(bits::RIGHT_FIN)));
        let left_stab = f32::from(u8::from(self.has(bits::LEFT_STAB)));
        let right_stab = f32::from(u8::from(self.has(bits::RIGHT_STAB)));
        let engine = f32::from(u8::from(self.has(bits::ENGINE)));
        let hyd = f32::from(u8::from(self.has(bits::HYDRAULICS)));

        let tips_lost = left_tip + right_tip;
        let fins_lost = left_fin + right_fin;
        let stabs_lost = left_stab + right_stab;
        let total_surfaces = tips_lost + fins_lost + stabs_lost;

        // Missing wingtips cut total lift and aspect ratio, while torn fuselage adds drag.
        let lift_scale = (1. - 0.12 * tips_lost - 0.06 * hull_loss).clamp(0.68, 1.);
        let induced_scale = 1. + 0.24 * tips_lost + 0.08 * stabs_lost;
        let drag_extra = 0.045 * total_surfaces + 0.10 * hull_loss;

        // Asymmetric wingtip loss creates roll torque toward the broken wing.
        // Modern digital FBW trims out ~55-68% of it so the jet stays fightable, yet unmistakably crippled.
        let uncompensated = 1. - 0.62 * fbw_authority.clamp(0.4, 1.);
        let raw_tip_imbalance = right_tip - left_tip; // +1 = right tip missing -> rolls right wing down
        let roll_asymmetry = raw_tip_imbalance * 0.42 * uncompensated;

        // Rolling *away* from a missing wingtip is sluggish; rolling into it stays brisk.
        let roll_left = (1. - 0.28 * right_tip - 0.12 * left_tip - 0.16 * hyd).clamp(0.48, 1.);
        let roll_right = (1. - 0.28 * left_tip - 0.12 * right_tip - 0.16 * hyd).clamp(0.48, 1.);

        // Stabilizer & hydraulic damage degrades pitch authority and couples roll under hard pulls.
        let pitch_authority = (1. - 0.17 * stabs_lost - 0.14 * hyd - 0.06 * hull_loss).clamp(0.55, 1.);
        let pitch_roll_couple = (right_stab - left_stab) * 0.24 * uncompensated;

        // Tailfin loss cuts weathercock keel stability & yaw damping (Dutch-roll wobble).
        let yaw_stability = (1. - 0.34 * fins_lost).clamp(0.28, 1.);
        let yaw_authority = (1. - 0.30 * fins_lost - 0.18 * hyd).clamp(0.32, 1.);

        // Propulsion & hydraulics.
        let thrust_scale = (1. - 0.22 * engine - 0.12 * hull_loss).clamp(0.62, 1.);
        let boost_scale = (1. - 0.42 * engine - 0.15 * smooth(0.4, 0.85, hull_loss)).clamp(0.35, 1.);
        let actuator_scale = (1. - 0.38 * hyd - 0.10 * hull_loss).clamp(0.50, 1.);

        // Continuous structural buffet and engine sputter intensity.
        let buffet = (0.18 * total_surfaces + 0.35 * hull_loss + 0.20 * engine).clamp(0., 1.);
        let sputter_chance = (0.65 * engine + 0.45 * smooth(0.55, 0.90, hull_loss)).clamp(0., 1.);

        DamageEffects {
            lift_scale,
            drag_extra,
            induced_scale,
            roll_asymmetry,
            roll_left,
            roll_right,
            pitch_authority,
            pitch_roll_couple,
            yaw_stability,
            yaw_authority,
            thrust_scale,
            boost_scale,
            actuator_scale,
            buffet,
            sputter_chance,
        }
    }

    /// Short, cockpit-ready caution banner for newly broken parts/subsystems.
    #[must_use]
    pub fn callout(newly_broken: u8) -> Option<&'static str> {
        if newly_broken & bits::LEFT_TIP != 0 {
            Some("LEFT WINGTIP SHEARED  -  ROLL DRIFT")
        } else if newly_broken & bits::RIGHT_TIP != 0 {
            Some("RIGHT WINGTIP SHEARED  -  ROLL DRIFT")
        } else if newly_broken & (bits::LEFT_FIN | bits::RIGHT_FIN) != 0 {
            Some("TAIL FIN LOST  -  YAW UNSTABLE")
        } else if newly_broken & (bits::LEFT_STAB | bits::RIGHT_STAB) != 0 {
            Some("STABILIZER HIT  -  PITCH DEGRADED")
        } else if newly_broken & bits::ENGINE != 0 {
            Some("ENGINE DAMAGED  -  THRUST LOSS")
        } else if newly_broken & bits::HYDRAULICS != 0 {
            Some("HYDRAULICS HIT  -  SLUGGISH CONTROLS")
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::*;

    #[test]
    fn directional_hits_prefer_the_struck_side_and_repair_restores_all() {
        let mut dmg = Damage::PRISTINE;
        // Strike squarely from the right side across first threshold.
        let added = dmg.inflict(vec3(1., 0., 0.), 70., false, 42);
        assert_ne!(added & (bits::RIGHT_TIP | bits::RIGHT_STAB | bits::RIGHT_FIN), 0, "{added:#b}");
        assert_eq!(dmg.lost_surfaces(), 1);
        assert_eq!(dmg.visual_mask(), u16::from(dmg.bits & bits::SURFACES) << 4);

        // Heavy missile hit from behind damages engine & additional parts.
        let added2 = dmg.inflict(vec3(0., 0., 1.), 30., true, 99);
        assert!(dmg.has(bits::ENGINE), "rear heavy hit should damage engine");
        assert!(dmg.has(bits::HYDRAULICS), "heavy hit at 30% hp should damage hydraulics");
        assert_ne!(added2, 0);
        assert_eq!(dmg.lost_surfaces(), 3);

        // Repairs restore everything smoothly.
        dmg.repair(70.);
        assert!(!dmg.has(bits::HYDRAULICS));
        assert!(!dmg.has(bits::ENGINE));
        assert!(dmg.lost_surfaces() <= 1);
        dmg.repair(100.);
        assert_eq!(dmg.bits, 0);
        assert!(!dmg.any());
    }

    #[test]
    fn missing_wingtip_produces_asymmetric_roll_and_extra_drag() {
        let clean = Damage::PRISTINE.effects(0.9);
        let mut right_gone = Damage::PRISTINE;
        right_gone.bits = bits::RIGHT_TIP;
        right_gone.integrity = 0.72;
        let hurt = right_gone.effects(0.9);
        assert!(hurt.roll_asymmetry > 0.1, "missing right tip should pull right wing down: {}", hurt.roll_asymmetry);
        assert!(hurt.lift_scale < clean.lift_scale);
        assert!(hurt.induced_scale > clean.induced_scale);
        assert!(hurt.drag_extra > clean.drag_extra);
        assert!(hurt.roll_left < hurt.roll_right, "rolling away from damaged wing should be harder");
    }
}
