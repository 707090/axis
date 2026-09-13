use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::catalog::PowerDef;
use crate::domain::combat::{BattleSide, bombard_eligible_ships, roll_aaa as combat_roll_aaa, roll_bombard as domain_roll_bombard, roll_side};
use crate::domain::stack::{UnitStack, UnitStackSlice};
use crate::domain::state::GameState;
use crate::random::{CombatRng, roll_hits};

use crate::domain::combat::CombatError;

/// Roll AAA opening fire if eligible. Returns `true` when the attacker must select casualties.
///
/// Caller must ensure an active battle exists.
pub fn roll_aaa(state: &mut GameState<'_>, battle_stacks: &[UnitStack<'_>], rng: &mut dyn CombatRng) -> Result<bool, CombatError> {
    let attacker = state.current_power();
    let seed = rng.begin_batch();
    let hits = combat_roll_aaa(battle_stacks, rng, attacker);
    let has_hits = !hits.is_empty();
    let battle = state.active_battle.as_mut().expect("roll_aaa requires active battle");
    battle.roll_seed = Some(seed);
    battle.defender_hits = hits;
    Ok(has_hits)
}

/// Roll shore-bombardment opening fire if eligible. Returns `true` when the defender must
/// select casualties.
///
/// Caller must ensure an active battle exists.
pub fn roll_bombard(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<bool, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    if state.turn_history.bombard_commitments_for(battle.territory.id).next().is_none() {
        return Ok(false);
    }
    let land = battle.territory.id;
    let ships = bombard_eligible_ships(state, land);
    let seed = rng.begin_batch();
    let hits = domain_roll_bombard(&ships, rng);
    let has_hits = !hits.is_empty();
    let battle = state.active_battle.as_mut().expect("checked above");
    battle.roll_seed = Some(seed);
    battle.attacker_hits = hits;
    Ok(has_hits)
}

/// Roll attacker and defender hits for the given stacks, storing results on the active battle.
///
/// Caller must ensure an active battle exists and pass only the stacks that should fire this roll.
///
/// Both sides fire inside one batch: the defender's return fire is simultaneous, so it must not be
/// separately predictable from the attacker's.
pub fn roll_and_store_hits(state: &mut GameState<'_>, battle_stacks: &[UnitStack<'_>], rng: &mut dyn CombatRng) -> Result<(), CombatError> {
    let current_power = state.current_power();
    let seed = rng.begin_batch();
    let attacker_hits = roll_side(battle_stacks, rng, current_power, BattleSide::Attacker);
    let defender_hits = roll_side(battle_stacks, rng, current_power, BattleSide::Defender);
    let battle = state.active_battle.as_mut().expect("roll_and_store_hits requires active battle");
    battle.roll_seed = Some(seed);
    battle.attacker_hits = attacker_hits;
    battle.defender_hits = defender_hits;
    Ok(())
}

fn raiding_bomber_count(stacks: &[UnitStack<'_>], attacker: PowerDef<'_>) -> u16 {
    stacks.filter_units(attacker & UnitAbilityTag::StrategicBomber).count_units()
}

/// Industrial-complex AA during a strategic bombing raid: one die per raiding strategic bomber.
/// Ground-stack AAA does not participate.
pub(crate) fn roll_facility_aaa(stacks: &[UnitStack<'_>], rng: &mut dyn CombatRng, attacker: PowerDef<'_>) -> u16 {
    let bombers = raiding_bomber_count(stacks, attacker);
    roll_hits(rng, bombers, 1)
}

/// One d6 of industrial damage per surviving raiding strategic bomber.
pub(crate) fn roll_bombing_damage(stacks: &[UnitStack<'_>], rng: &mut dyn CombatRng, attacker: PowerDef<'_>) -> u16 {
    let mut hits = 0u16;
    for stack in stacks.filter_units(attacker & UnitAbilityTag::StrategicBomber) {
        for _ in 0..stack.count {
            hits = hits.saturating_add(rng.roll_d6() as u16);
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::wire_stack_new;
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::{CatalogResolved, PowerId, UnitDef, UnitId};
    use crate::domain::stack::{AbilityState, UnitStack};
    use crate::random::TestCombatRng;
    use crate::test_support::industrial_complex;

    const AXIS: u16 = 0;
    const ALLIES: u16 = 1;
    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const BOMBER: u16 = 0;
    const HOME_A: u16 = 0;
    const HOME_B: u16 = 1;

    fn bomber_stack(loaded: &LoadedRuleset, count: u16) -> UnitStack<'_> {
        UnitStack {
            power: PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(RED))),
            unit: UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(BOMBER))),
            count,
            moved: false,
            abilities: AbilityState::default(),
        }
    }

    fn sbr_ruleset() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "sbr-rolls",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Bomber",
                UnitDomain::Air,
                CombatStats::new(4, 1, 6, 12),
                HitConstraint::Air,
                [UnitAbilityTag::StrategicBomber.into()],
            )],
            vec![Territory::land("Home A", 3, RED), Territory::land("Home B", 2, BLUE)],
            vec![industrial_complex()],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_new(RED, BOMBER, 1))],
            vec![(HOME_B, 0u16)],
        )
        .expect("sbr-rolls ruleset")
    }

    #[test]
    fn facility_aaa_rolls_one_die_per_bomber() {
        let loaded = sbr_ruleset();
        let stacks = vec![bomber_stack(&loaded, 5)];
        let attacker = PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(RED)));
        let mut rng = TestCombatRng::new();
        rng.begin_batch();

        rng.constant(1);
        assert_eq!(roll_facility_aaa(&stacks, &mut rng, attacker), 5);
        rng.constant(6);
        assert_eq!(roll_facility_aaa(&stacks, &mut rng, attacker), 0);
    }

    #[test]
    fn bombing_damage_sums_one_die_per_bomber() {
        let loaded = sbr_ruleset();
        let stacks = vec![bomber_stack(&loaded, 3)];
        let attacker = PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(RED)));
        let mut rng = TestCombatRng::new();
        rng.begin_batch();

        rng.constant(6);
        assert_eq!(roll_bombing_damage(&stacks, &mut rng, attacker), 18);
        rng.constant(1);
        assert_eq!(roll_bombing_damage(&stacks, &mut rng, attacker), 3);
    }
}
