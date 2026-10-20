//! G40 tech modifier facade (option 3).
//!
//! Combat, movement, purchase, and collect-income call sites use these helpers and never branch on
//! tech ids themselves. Well-known [`ids`] must match the tech catalog entries used in research
//! charts / fixtures so each modifier attaches to the correct breakthrough.
//!
//! Unit stat modifiers (Super Subs, Jet Fighters attack, Long-Range Aircraft, Improved Shipyards)
//! are data-driven via [`UnitAbilityStatAdjustment`](crate::domain::api::openapi_gen::UnitAbilityStatAdjustment)
//! abilities gated with `requires_tech`. [`effective_stats`] sums those active deltas onto base
//! [`CombatStats`](crate::domain::api::openapi_gen::CombatStats).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use super::api::openapi_gen::{CombatStats, StructureCap, UnitAbilityBase, UnitAbilityStatAdjustments, UnitAbilityTag};
use super::catalog::{PowerId, TechId, Unit};
use super::stack::BattleSide;
use crate::random::GameRng;

/// Well-known tech catalog ids for Chart-1 / Chart-2 modifier techs.
///
/// Research charts and fixtures that want these effects must use the same numeric ids.
pub mod ids {
    use super::TechId;

    pub const JET_FIGHTERS: TechId = TechId(0);
    pub const SUPER_SUBMARINES: TechId = TechId(1);
    pub const LONG_RANGE_AIRCRAFT: TechId = TechId(2);
    pub const IMPROVED_SHIPYARDS: TechId = TechId(3);
    pub const HEAVY_BOMBERS: TechId = TechId(4);
    pub const RADAR: TechId = TechId(5);
    /// Chart 1 — War Bonds (Collect Income bonus die).
    pub const WAR_BONDS: TechId = TechId(6);
    /// Increased Factory Production (G40 Chart 1). Mobilize caps gain +20% rounded up
    /// (`n + n.div_ceil(5)`), matching G40 minor 3→4 / major 10→12; structure repairs
    /// are half price. Bombing damage caps are unchanged.
    pub const INCREASED_FACTORY_PRODUCTION: TechId = TechId(7);
    /// Chart 2 — Rockets (airbase rocket attacks during Conduct Combat).
    pub const ROCKETS: TechId = TechId(8);
    /// Improved Mechanized Infantry — mech Blitz and tank→mech Support (data-driven via
    /// `requires_tech` on unit abilities; reserved id, not used by facade helpers).
    pub const IMPROVED_MECHANIZED_INFANTRY: TechId = TechId(11);
}

/// How many dice feed a single hit/damage outcome.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RollPolicy {
    /// One d6 per unit.
    Single,
    /// Two d6 per unit; keep the more favorable face (see module docs).
    BestOfTwo,
}

/// Owned tech set for `power`, or an empty set when the power has none.
pub fn owned_techs(techs: &BTreeMap<PowerId, BTreeSet<TechId>>, power: PowerId) -> &BTreeSet<TechId> {
    static EMPTY: OnceLock<BTreeSet<TechId>> = OnceLock::new();
    techs.get(&power).unwrap_or_else(|| EMPTY.get_or_init(BTreeSet::new))
}

pub fn power_owns(techs: &BTreeMap<PowerId, BTreeSet<TechId>>, power: PowerId, tech: TechId) -> bool {
    owned_techs(techs, power).contains(&tech)
}

fn apply_stat_delta(base: u16, delta: i32) -> u16 {
    let sum = i32::from(base).saturating_add(delta);
    if sum <= 0 {
        0
    } else if sum >= i32::from(u16::MAX) {
        u16::MAX
    } else {
        sum as u16
    }
}

fn i64_delta(delta: Option<i64>) -> i32 {
    match delta {
        None => 0,
        Some(d) => i32::try_from(d).unwrap_or(if d < 0 { i32::MIN } else { i32::MAX }),
    }
}

/// Apply signed [`UnitAbilityStatAdjustments`] deltas onto base [`CombatStats`].
///
/// Multiple adjustments are summed per field; each resulting field is floored at 0.
pub fn adjust_stats(stats: CombatStats, adjustments: impl IntoIterator<Item = UnitAbilityStatAdjustments>) -> CombatStats {
    let mut attack = 0i32;
    let mut defense = 0i32;
    let mut movement = 0i32;
    let mut cost = 0i32;
    let mut aaa_fire = 0i32;
    let mut sbr_attack = 0i32;
    let mut sbr_defense = 0i32;
    for adj in adjustments {
        attack = attack.saturating_add(i64_delta(adj.attack));
        defense = defense.saturating_add(i64_delta(adj.defense));
        movement = movement.saturating_add(i64_delta(adj.movement));
        cost = cost.saturating_add(i64_delta(adj.cost));
        aaa_fire = aaa_fire.saturating_add(i64_delta(adj.aaa_fire));
        sbr_attack = sbr_attack.saturating_add(i64_delta(adj.sbr_attack));
        sbr_defense = sbr_defense.saturating_add(i64_delta(adj.sbr_defense));
    }
    CombatStats {
        attack: apply_stat_delta(stats.attack, attack),
        defense: apply_stat_delta(stats.defense, defense),
        movement: apply_stat_delta(stats.movement, movement),
        cost: apply_stat_delta(stats.cost, cost),
        aaa_fire: apply_stat_delta(stats.aaa_fire, aaa_fire),
        sbr_attack: apply_stat_delta(stats.sbr_attack, sbr_attack),
        sbr_defense: apply_stat_delta(stats.sbr_defense, sbr_defense),
    }
}

fn active_stat_adjustments<'a>(unit: &'a Unit, owned: &'a BTreeSet<TechId>) -> impl Iterator<Item = UnitAbilityStatAdjustments> + 'a {
    unit.abilities.iter().filter_map(move |entry| {
        // TODO: https://trello.com/c/83FKlq5Q — suppressor stubbed (`|_| false`); no UnitStatAdjustment
        // currently uses `suppressed_by`, but a future tech-gated+suppressible adjustment would be ignored.
        if !entry.is_active(|_| false, owned) {
            return None;
        }
        match entry.base() {
            UnitAbilityBase::UnitAbilityStatAdjustment(adj) => Some(adj.stats),
            _ => None,
        }
    })
}

/// Combat/purchase stats after summing every active UnitStatAdjustment on `unit`.
pub fn effective_stats(unit: &Unit, owned: &BTreeSet<TechId>) -> CombatStats {
    adjust_stats(unit.stats, active_stat_adjustments(unit, owned))
}

/// Combat roll policy for one firer on `side`. Heavy Bombers apply only when attacking.
pub fn attack_roll_policy(unit: &Unit, side: BattleSide, owned: &BTreeSet<TechId>) -> RollPolicy {
    if side == BattleSide::Attacker && owned.contains(&ids::HEAVY_BOMBERS) && unit.has_ability(UnitAbilityTag::StrategicBomber) {
        RollPolicy::BestOfTwo
    } else {
        RollPolicy::Single
    }
}

/// SBR industrial-damage roll policy for the raiding power.
pub fn sbr_damage_roll_policy(owned: &BTreeSet<TechId>) -> RollPolicy {
    if owned.contains(&ids::HEAVY_BOMBERS) {
        RollPolicy::BestOfTwo
    } else {
        RollPolicy::Single
    }
}

/// Mobilize capacity after Increased Factory Production (damage caps are not boosted).
///
/// All resolved caps (constant or IPC-scaled) gain +20% rounded up:
/// `n + n.div_ceil(5)`. That matches G40 minor 3→4 and major 10→12, and applies
/// the same rule to arbitrary constants and territory-IPC values.
pub fn boosted_mobilize_cap(cap: &StructureCap, territory_ipc: u16, owned: &BTreeSet<TechId>) -> u16 {
    let base = cap.resolve(territory_ipc);
    if owned.contains(&ids::INCREASED_FACTORY_PRODUCTION) {
        base.saturating_add(base.div_ceil(5))
    } else {
        base
    }
}

/// IPC cost to repair `points` of structure damage. Increased Factory Production
/// is half price: 2 damage per 1 IPC (`points.div_ceil(2)`).
pub fn structure_repair_ipc_cost(points: u16, owned: &BTreeSet<TechId>) -> u16 {
    if owned.contains(&ids::INCREASED_FACTORY_PRODUCTION) {
        points.div_ceil(2)
    } else {
        points
    }
}

/// Extra IPCs from War Bonds during Collect Income: one raw d6 face when owned, else 0.
///
/// Not a combat hit threshold and not Low Luck — always the die face (`1..=6`). Does not call
/// [`GameRng::begin_batch`] when War Bonds is not owned.
pub fn war_bonds_bonus_ipc(owned: &BTreeSet<TechId>, rng: &mut dyn GameRng) -> u16 {
    if !owned.contains(&ids::WAR_BONDS) {
        return 0;
    }
    let _ = rng.begin_batch();
    u16::from(rng.roll_d6())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::{self, Unit as WireUnit, UnitAbility};
    use crate::domain::catalog::UnitId;
    use crate::domain::catalog::test::{UNIT_BOMBER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_SUBMARINE};
    use crate::domain::rules::Rules;
    use crate::domain::rules::test::GameConfigBuilder;

    fn catalogs_with(units: impl IntoIterator<Item = WireUnit>) -> openapi_gen::GameConfig {
        GameConfigBuilder::new("tech-facade").alliance().power(0u16, 40).units(units).land(2, 0u16).expect_build("tech-facade")
    }

    fn unit<'a>(rules: &'a Rules, id: u16) -> &'a Unit {
        rules.expect_unit(UnitId::new(id))
    }

    #[test]
    fn jets_raise_fighter_attack_to_four() {
        let game_config = catalogs_with([UNIT_FIGHTER.clone()]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let fighter = unit(&rules, 0);
        let owned = BTreeSet::from([ids::JET_FIGHTERS]);
        let stats = effective_stats(fighter, &owned);
        assert_eq!(stats.attack, 4);
        assert_eq!(stats.defense, fighter.stats.defense);
    }

    #[test]
    fn jets_do_not_raise_bomber_attack() {
        let game_config = catalogs_with([UNIT_BOMBER.clone()]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let bomber = unit(&rules, 0);
        let owned = BTreeSet::from([ids::JET_FIGHTERS]);
        assert_eq!(effective_stats(bomber, &owned).attack, bomber.stats.attack);
    }

    #[test]
    fn super_subs_raise_submersible_attack_to_three() {
        let game_config = catalogs_with([UNIT_SUBMARINE.clone()]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let sub = unit(&rules, 0);
        let owned = BTreeSet::from([ids::SUPER_SUBMARINES]);
        assert_eq!(effective_stats(sub, &owned).attack, 3);
    }

    #[test]
    fn long_range_adds_one_air_movement() {
        let game_config = catalogs_with([UNIT_FIGHTER.clone(), UNIT_INFANTRY.clone()]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let fighter = unit(&rules, 0);
        let infantry = unit(&rules, 1);
        let owned = BTreeSet::from([ids::LONG_RANGE_AIRCRAFT]);
        assert_eq!(effective_stats(fighter, &owned).movement, fighter.stats.movement + 1);
        assert_eq!(effective_stats(infantry, &owned).movement, infantry.stats.movement);
    }

    #[test]
    fn heavy_bombers_best_of_two_only_when_attacking() {
        let game_config = catalogs_with([UNIT_BOMBER.clone()]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let bomber = unit(&rules, 0);
        let owned = BTreeSet::from([ids::HEAVY_BOMBERS]);
        assert_eq!(attack_roll_policy(bomber, BattleSide::Attacker, &owned), RollPolicy::BestOfTwo);
        assert_eq!(attack_roll_policy(bomber, BattleSide::Defender, &owned), RollPolicy::Single);
        assert_eq!(sbr_damage_roll_policy(&owned), RollPolicy::BestOfTwo);
    }

    #[test]
    fn shipyards_apply_configured_discount() {
        use crate::domain::catalog::test::{UNIT_DESTROYER, UNIT_TRANSPORT};

        let destroyer = {
            let mut u = UNIT_DESTROYER.clone();
            u.abilities.push(UnitAbility::stat_adjustment_cost(-2, ids::IMPROVED_SHIPYARDS.get()));
            u
        };
        let transport = {
            let mut u = UNIT_TRANSPORT.clone();
            u.abilities.push(UnitAbility::stat_adjustment_cost(-3, ids::IMPROVED_SHIPYARDS.get()));
            u
        };
        let game_config = GameConfigBuilder::new("shipyards").alliance().power(0u16, 40).units([destroyer, transport]).land(2, 0u16).expect_build("shipyards");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let destroyer = unit(&rules, 0);
        let owned = BTreeSet::from([ids::IMPROVED_SHIPYARDS]);
        assert_eq!(effective_stats(destroyer, &owned).cost, destroyer.stats.cost - 2);
        assert_eq!(effective_stats(destroyer, &BTreeSet::new()).cost, destroyer.stats.cost);
    }

    #[test]
    fn jets_raise_fighter_sbr_attack_and_defense() {
        let game_config = catalogs_with([UNIT_FIGHTER.clone()]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let fighter = unit(&rules, 0);
        assert_eq!(fighter.stats.sbr_attack, 1);
        assert_eq!(fighter.stats.sbr_defense, 2);
        let owned = BTreeSet::from([ids::JET_FIGHTERS]);
        let stats = effective_stats(fighter, &owned);
        assert_eq!(stats.sbr_attack, 2);
        assert_eq!(stats.sbr_defense, 3);
        assert_eq!(effective_stats(fighter, &BTreeSet::new()).sbr_attack, 1);
        assert_eq!(effective_stats(fighter, &BTreeSet::new()).sbr_defense, 2);
    }

    #[test]
    fn radar_raises_aaa_fire() {
        use crate::domain::catalog::test::UNIT_AAA;

        let game_config = catalogs_with([UNIT_AAA.clone()]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let aaa = unit(&rules, 0);
        assert_eq!(aaa.stats.aaa_fire, 1);
        let owned = BTreeSet::from([ids::RADAR]);
        assert_eq!(effective_stats(aaa, &owned).aaa_fire, 2);
        assert_eq!(effective_stats(aaa, &BTreeSet::new()).aaa_fire, 1);
    }

    #[test]
    fn increased_factory_production_boosts_mobilize_caps_twenty_percent_rounding_up() {
        let owned = BTreeSet::from([ids::INCREASED_FACTORY_PRODUCTION]);
        // Constant: G40 minor/major and arbitrary values.
        assert_eq!(boosted_mobilize_cap(&StructureCap::constant(3), 8, &owned), 4);
        assert_eq!(boosted_mobilize_cap(&StructureCap::constant(10), 2, &owned), 12);
        assert_eq!(boosted_mobilize_cap(&StructureCap::constant(6), 8, &owned), 8);
        assert_eq!(boosted_mobilize_cap(&StructureCap::constant(20), 2, &owned), 24);
        assert_eq!(boosted_mobilize_cap(&StructureCap::constant(3), 8, &BTreeSet::new()), 3);
        // IPC-scaled resolved values use the same +20% ceil.
        assert_eq!(boosted_mobilize_cap(&StructureCap::territory_ipc(), 1, &owned), 2);
        assert_eq!(boosted_mobilize_cap(&StructureCap::territory_ipc(), 3, &owned), 4);
        assert_eq!(boosted_mobilize_cap(&StructureCap::territory_ipc(), 4, &owned), 5);
        assert_eq!(boosted_mobilize_cap(&StructureCap::territory_ipc(), 5, &owned), 6);
        assert_eq!(boosted_mobilize_cap(&StructureCap::territory_ipc(), 8, &owned), 10);
        assert_eq!(boosted_mobilize_cap(&StructureCap::double_territory_ipc(), 4, &owned), 10);
        assert_eq!(boosted_mobilize_cap(&StructureCap::territory_ipc(), 3, &BTreeSet::new()), 3);
    }

    #[test]
    fn increased_factory_production_halves_structure_repair_ipc() {
        let owned = BTreeSet::from([ids::INCREASED_FACTORY_PRODUCTION]);
        assert_eq!(structure_repair_ipc_cost(0, &owned), 0);
        assert_eq!(structure_repair_ipc_cost(1, &owned), 1);
        assert_eq!(structure_repair_ipc_cost(2, &owned), 1);
        assert_eq!(structure_repair_ipc_cost(3, &owned), 2);
        assert_eq!(structure_repair_ipc_cost(4, &owned), 2);
        assert_eq!(structure_repair_ipc_cost(5, &BTreeSet::new()), 5);
        assert_eq!(structure_repair_ipc_cost(2, &BTreeSet::new()), 2);
    }

    #[test]
    fn war_bonds_rolls_face_when_owned_else_zero() {
        use crate::random::test::TestGameRng;

        let mut rng = TestGameRng::new();
        rng.constant(4);
        assert_eq!(war_bonds_bonus_ipc(&BTreeSet::new(), &mut rng), 0);
        // Without ownership, forcing must not be consumed (no begin_batch / roll).
        assert_eq!(war_bonds_bonus_ipc(&BTreeSet::from([ids::WAR_BONDS]), &mut rng), 4);
        rng.constant(6);
        assert_eq!(war_bonds_bonus_ipc(&BTreeSet::from([ids::WAR_BONDS]), &mut rng), 6);
    }
}
