use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::catalog::{PowerDef, UnitId};
use crate::domain::combat::CombatHits;
use crate::domain::stack::{UnitStack, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::structure::{apply_bombing_damage, bombing_damage_cap, has_bombing_target};
use crate::random::{roll_d6, roll_hits};

use super::CombatError;
use super::casualties;

pub enum SbrRaidStep {
    FacilityAaaCasualties,
    Complete,
}

/// Begin a strategic bombing raid: facility AA only (ground-stack AAA does not participate).
pub fn begin_raid(state: &mut GameState<'_>) -> Result<SbrRaidStep, CombatError> {
    let battle_stacks = state.active_battle_stacks_owned()?;
    let current_power = state.current_power();
    if facility_aaa_can_fire(&battle_stacks, current_power) {
        let hits = roll_facility_aaa(&battle_stacks, &mut state.rng_seed, current_power);
        if hits > 0 {
            state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?.defender_hits = facility_aaa_hits_to_combat_hits(hits);
            return Ok(SbrRaidStep::FacilityAaaCasualties);
        }
    }
    apply_structure_damage(state)?;
    Ok(SbrRaidStep::Complete)
}

/// Apply bomber casualties from facility AA; caller ends the battle afterward.
pub fn apply_aaa_casualties<'a>(
    state: &mut GameState<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &crate::domain::stack::LayeredUnitStacks<'a>,
) -> Result<(), CombatError> {
    casualties::apply_aaa(state, battle_stacks, casualties)?;
    apply_structure_damage(state)
}

/// Roll industrial damage from surviving raiders and write `StructurePlacement.damage`.
pub fn apply_structure_damage(state: &mut GameState<'_>) -> Result<(), CombatError> {
    let (territory, battle_stacks) = {
        let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        (battle.territory, state.active_battle_stacks_owned()?)
    };

    let Some(mut placement) = state.structure_at(territory.id) else {
        return Err(CombatError::InvalidBombingTarget(territory.id));
    };
    if !has_bombing_target(placement) {
        return Err(CombatError::InvalidBombingTarget(territory.id));
    }

    let current_power = state.current_power();
    let hits = roll_bombing_damage(&battle_stacks, &mut state.rng_seed, current_power);
    let cap = bombing_damage_cap(placement, territory.ipc_value);
    apply_bombing_damage(&mut placement, hits, cap);
    state.structures.insert(territory, placement);
    Ok(())
}

fn raiding_bomber_count(stacks: &[UnitStack<'_>], attacker: PowerDef<'_>) -> u16 {
    stacks.filter_units(attacker & UnitAbilityTag::StrategicBomber).count_units()
}

fn facility_aaa_can_fire(stacks: &[UnitStack<'_>], attacker: PowerDef<'_>) -> bool {
    raiding_bomber_count(stacks, attacker) > 0
}

/// Industrial-complex AA during a strategic bombing raid: one die per raiding strategic bomber.
/// Ground-stack AAA does not participate.
fn roll_facility_aaa(stacks: &[UnitStack<'_>], seed: &mut u64, attacker: PowerDef<'_>) -> u16 {
    let bombers = raiding_bomber_count(stacks, attacker);
    roll_hits(seed, bombers, 1)
}

fn roll_bombing_damage(stacks: &[UnitStack<'_>], seed: &mut u64, attacker: PowerDef<'_>) -> u16 {
    let mut hits = 0u16;
    for stack in stacks.filter_units(attacker & UnitAbilityTag::StrategicBomber) {
        for _ in 0..stack.count {
            hits = hits.saturating_add(roll_d6(seed) as u16);
        }
    }
    hits
}

/// Hits from facility AA apply only to raiding air units (AAA casualty phase).
///
/// TODO(docs/backlog/backend/facility-aaa-combat-hits.md): replace UnitId(0) sentinel with an
/// explicit non-unit CombatHits source for industrial AA.
fn facility_aaa_hits_to_combat_hits(hits: u16) -> CombatHits {
    let mut combat_hits = CombatHits::default();
    if hits > 0 {
        // No firer unit for industrial AA; assignment is air-only via AAA phase validation.
        *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
    }
    combat_hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::wire_stack_new;
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::{CatalogResolved, PowerId, UnitDef, UnitId};
    use crate::domain::stack::{AbilityState, UnitStack};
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
        let mut seed = 0u64;
        let mut probe = 0u64;
        roll_hits(&mut probe, 5, 1);
        roll_facility_aaa(&stacks, &mut seed, attacker);
        assert_eq!(seed, probe);
    }

    #[test]
    fn seed_3_facility_aaa_misses_and_bomber_scores_damage() {
        let loaded = sbr_ruleset();
        let stacks = vec![bomber_stack(&loaded, 1)];
        let attacker = PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(RED)));
        let mut seed = 3u64;
        assert_eq!(roll_facility_aaa(&stacks, &mut seed, attacker), 0);
        assert_eq!(roll_bombing_damage(&stacks, &mut seed, attacker), 2);
    }
}
