#[cfg(feature = "trace")]
pub(crate) mod trace;

use std::collections::{BTreeMap, BTreeSet};

use crate::action::movement::BombardSelection;
use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::openapi_gen::{DiceMode, UnitAbilityTag};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Power, PowerId, TechId, TerritoryId};
use crate::domain::combat::{BattleSide, roll_aaa as combat_roll_aaa, roll_bombard as domain_roll_bombard, roll_side};
use crate::domain::rules::Rules;
use crate::domain::stack::{UnitStack, UnitStackSlice};
use crate::domain::tech::{effective_stats, owned_techs, sbr_damage_roll_policy};
use crate::random::{GameRng, roll_damage_die, roll_hits};

/// Roll AAA opening fire if eligible. Returns `true` when the attacker must select casualties.
pub fn roll_aaa(
    rules: &Rules,
    battle: &mut ActiveBattle,
    battle_stacks: &[UnitStack],
    attacker: Power,
    rng: &mut dyn GameRng,
    mode: &DiceMode,
    techs: &BTreeMap<PowerId, BTreeSet<TechId>>,
) -> bool {
    let seed = rng.begin_batch();
    let hits = combat_roll_aaa(rules, battle_stacks, rng, attacker, mode, techs);
    let has_hits = !hits.is_empty();
    battle.roll_seed = Some(seed);
    battle.defender_hits = hits;
    #[cfg(feature = "trace")]
    {
        use crate::domain::combat::CombatHits;
        let slots = trace::aaa_slots(rules, battle_stacks, attacker, techs);
        trace::emit_batch("aaa", seed, mode, slots, &CombatHits::default(), &battle.defender_hits);
    }
    has_hits
}

/// Roll shore-bombardment opening fire for the attacker's `SelectBombardment` assignment.
/// Returns `true` when the defender must select casualties.
pub fn roll_bombard(rules: &Rules, battle: &mut ActiveBattle, selections: &[BombardSelection], rng: &mut dyn GameRng, mode: &DiceMode) -> bool {
    let ships: Vec<(UnitStack, u16)> = selections
        .iter()
        .filter_map(|selection| selection.stack.unit.resolve(&rules).bombard_attack().map(|attack| (selection.stack.clone(), attack)))
        .collect();
    if ships.is_empty() {
        return false;
    }
    let seed = rng.begin_batch();
    let hits = domain_roll_bombard(&ships, rng, mode);
    let has_hits = !hits.is_empty();
    battle.roll_seed = Some(seed);
    battle.attacker_hits = hits;
    #[cfg(feature = "trace")]
    {
        use crate::domain::combat::CombatHits;
        let slots = trace::bombard_slots(&ships);
        trace::emit_batch("bombard", seed, mode, slots, &battle.attacker_hits, &CombatHits::default());
    }
    has_hits
}

/// Roll attacker and defender hits for the given stacks, storing results on the active battle.
///
/// Caller must pass only the stacks that should fire this roll.
///
/// Both sides fire inside one batch: the defender's return fire is simultaneous, so it must not be
/// separately predictable from the attacker's.
///
/// `purpose` labels the batch for play-trace (`first_strike`, `general`, …).
pub fn roll_and_store_hits(
    rules: &Rules,
    battle: &mut ActiveBattle,
    battle_stacks: &[UnitStack],
    current_power: PowerId,
    rng: &mut dyn GameRng,
    mode: &DiceMode,
    techs: &BTreeMap<PowerId, BTreeSet<TechId>>,
    #[cfg_attr(not(feature = "trace"), allow(unused_variables))] purpose: &'static str,
) {
    let seed = rng.begin_batch();
    let attacker_hits = roll_side(rules, battle_stacks, rng, current_power, BattleSide::Attacker, mode, techs);
    let defender_hits = roll_side(rules, battle_stacks, rng, current_power, BattleSide::Defender, mode, techs);
    battle.roll_seed = Some(seed);
    battle.attacker_hits = attacker_hits;
    battle.defender_hits = defender_hits;
    #[cfg(feature = "trace")]
    {
        let mut slots = trace::side_slots(rules, battle_stacks, current_power, BattleSide::Attacker, techs);
        slots.extend(trace::side_slots(rules, battle_stacks, current_power, BattleSide::Defender, techs));
        trace::emit_batch(purpose, seed, mode, slots, &battle.attacker_hits, &battle.defender_hits);
    }
}

fn raiding_bomber_count(rules: &Rules, stacks: &[UnitStack], attacker: PowerId) -> u16 {
    stacks.filter_units(rules, attacker & UnitAbilityTag::StrategicBomber).count_units()
}

/// Industrial-complex AA during a strategic bombing raid: one die per raiding strategic bomber.
/// Ground-stack AAA does not participate. Threshold is the max effective `aaa_fire` among catalog
/// AntiAircraft units for the defending power's owned techs (Radar via UnitStatAdjustment).
pub(crate) fn roll_facility_aaa(
    rules: &Rules,
    stacks: &[UnitStack],
    rng: &mut dyn GameRng,
    attacker: PowerId,
    defender: PowerId,
    mode: &DiceMode,
    techs: &BTreeMap<PowerId, BTreeSet<TechId>>,
) -> u16 {
    let bombers = raiding_bomber_count(rules, stacks, attacker);
    let owned = owned_techs(techs, defender);
    let threshold =
        rules.iter_units().filter(|unit| unit.has_ability(UnitAbilityTag::AntiAircraft)).map(|unit| effective_stats(unit, owned).aaa_fire).max().unwrap_or(0);
    roll_hits(rng, bombers, threshold, mode)
}

/// One d6 of industrial damage per surviving raiding strategic bomber.
///
/// With Heavy Bombers, each bomber keeps the higher of two faces.
pub(crate) fn roll_bombing_damage(
    rules: &Rules,
    stacks: &[UnitStack],
    rng: &mut dyn GameRng,
    attacker: PowerId,
    techs: &BTreeMap<PowerId, BTreeSet<TechId>>,
) -> u16 {
    let policy = sbr_damage_roll_policy(owned_techs(techs, attacker));
    let mut hits = 0u16;
    for stack in stacks.filter_units(rules, attacker & UnitAbilityTag::StrategicBomber) {
        for _ in 0..stack.count {
            hits = hits.saturating_add(roll_damage_die(rng, policy));
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use crate::domain::rules::test::GameConfigBuilder;

    use super::*;
    use crate::domain::api::convert::test::wire_stack_new;
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::UnitId;
    use crate::domain::catalog::test::{HIT, MISS, UNIT_BOMBER, alliances_axis_allies, powers_red_blue};
    use crate::domain::stack::UnitStack;
    use crate::domain::structure::test::industrial_complex;
    use crate::random::test::TestGameRng;

    const RED: PowerId = PowerId(0);
    const BLUE: PowerId = PowerId(1);
    const BOMBER: UnitId = UnitId(0);
    const HOME_A: TerritoryId = TerritoryId(0);
    const HOME_B: TerritoryId = TerritoryId(1);

    fn bomber_stack(game_config: &GameConfig, count: u16) -> UnitStack {
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        UnitStack::new(*RED.resolve(&rules), BOMBER.resolve(&rules).clone(), count)
    }

    fn sbr_config() -> GameConfig {
        use crate::domain::catalog::test::UNIT_AAA;

        GameConfigBuilder::new("sbr-rolls")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            // AAA catalog entry supplies facility AA `aaa_fire` (and Radar adjustment).
            .units([&UNIT_BOMBER, &UNIT_AAA])
            .catalog_territories(vec![Territory::land(3, RED), Territory::land(2, BLUE)])
            .catalog_structures(vec![industrial_complex()])
            .edges([(HOME_A, HOME_B)])
            .stacks([(HOME_A, wire_stack_new(RED, BOMBER, 1))])
            .structure_placements([(HOME_B, 0u16)])
            .expect_build("sbr-rolls ruleset")
    }

    #[test]
    fn facility_aaa_rolls_one_die_per_bomber() {
        let game_config = sbr_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let stacks = vec![bomber_stack(&game_config, 5)];
        let attacker = RED;
        let defender = BLUE;
        let mut rng = TestGameRng::new();
        rng.begin_batch();

        rng.constant(HIT);
        assert_eq!(
            roll_facility_aaa(&rules, &stacks, &mut rng, attacker, defender, &DiceMode::Normal, &BTreeMap::new()),
            5
        );
        rng.constant(MISS);
        assert_eq!(
            roll_facility_aaa(&rules, &stacks, &mut rng, attacker, defender, &DiceMode::Normal, &BTreeMap::new()),
            0
        );
    }

    #[test]
    fn radar_raises_facility_aaa_threshold_for_defender() {
        use crate::domain::tech::ids;
        use std::collections::BTreeSet;

        let game_config = sbr_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let stacks = vec![bomber_stack(&game_config, 1)];
        let attacker = RED;
        let defender = BLUE;
        let defender_radar = BTreeMap::from([(defender, BTreeSet::from([ids::RADAR]))]);
        let attacker_radar = BTreeMap::from([(attacker, BTreeSet::from([ids::RADAR]))]);
        let mut rng = TestGameRng::new();
        rng.begin_batch();

        // Face 2: Radar on the facility defender hits; without Radar (or only on the raider) it misses.
        rng.constant(2);
        assert_eq!(
            roll_facility_aaa(&rules, &stacks, &mut rng, attacker, defender, &DiceMode::Normal, &defender_radar),
            1
        );
        rng.constant(2);
        assert_eq!(
            roll_facility_aaa(&rules, &stacks, &mut rng, attacker, defender, &DiceMode::Normal, &BTreeMap::new()),
            0
        );
        rng.constant(2);
        assert_eq!(
            roll_facility_aaa(&rules, &stacks, &mut rng, attacker, defender, &DiceMode::Normal, &attacker_radar),
            0
        );
        // Face 1 still hits without Radar.
        rng.constant(HIT);
        assert_eq!(
            roll_facility_aaa(&rules, &stacks, &mut rng, attacker, defender, &DiceMode::Normal, &BTreeMap::new()),
            1
        );
    }

    #[test]
    fn bombing_damage_sums_one_die_per_bomber() {
        let game_config = sbr_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let stacks = vec![bomber_stack(&game_config, 3)];
        let attacker = RED;
        let mut rng = TestGameRng::new();
        rng.begin_batch();

        rng.constant(MISS);
        assert_eq!(roll_bombing_damage(&rules, &stacks, &mut rng, attacker, &BTreeMap::new()), 18);
        rng.constant(HIT);
        assert_eq!(roll_bombing_damage(&rules, &stacks, &mut rng, attacker, &BTreeMap::new()), 3);
    }

    #[test]
    fn heavy_bombers_sbr_damage_keeps_higher_face() {
        use crate::domain::tech::ids;
        use std::collections::BTreeSet;

        let game_config = sbr_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let stacks = vec![bomber_stack(&game_config, 1)];
        let attacker = RED;
        let techs = BTreeMap::from([(attacker, BTreeSet::from([ids::HEAVY_BOMBERS]))]);
        let mut rng = TestGameRng::new();
        rng.begin_batch();

        // Faces 1 then 6 → Heavy Bombers keep max (6); without tech only the first face is used.
        rng.force_rolls_cycling([HIT, MISS]);
        assert_eq!(roll_bombing_damage(&rules, &stacks, &mut rng, attacker, &techs), u16::from(MISS));
        rng.force_rolls_cycling([HIT, MISS]);
        assert_eq!(roll_bombing_damage(&rules, &stacks, &mut rng, attacker, &BTreeMap::new()), u16::from(HIT));
    }
}
