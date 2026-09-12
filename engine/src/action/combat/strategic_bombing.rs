use crate::domain::stack::UnitStack;
use crate::domain::state::GameState;
use crate::domain::strategic_bombing::{facility_aaa_can_fire, facility_aaa_hits_to_combat_hits, roll_bombing_damage, roll_facility_aaa};
use crate::domain::structure::{apply_bombing_damage, bombing_damage_cap, has_bombing_target};
use crate::random::CombatRng;

use super::CombatError;
use super::casualties;

pub enum SbrRaidStep {
    FacilityAaaCasualties,
    Complete,
}

/// Begin a strategic bombing raid: facility AA only (ground-stack AAA does not participate).
pub fn begin_raid(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<SbrRaidStep, CombatError> {
    let battle_stacks = state.active_battle_stacks_owned()?;
    let current_power = state.current_power();
    if facility_aaa_can_fire(&battle_stacks, current_power) {
        let seed = rng.begin_batch();
        let hits = roll_facility_aaa(&battle_stacks, rng, current_power);
        let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        battle.roll_seed = Some(seed);
        if hits > 0 {
            battle.defender_hits = facility_aaa_hits_to_combat_hits(hits);
            return Ok(SbrRaidStep::FacilityAaaCasualties);
        }
    }
    apply_structure_damage(state, rng)?;
    Ok(SbrRaidStep::Complete)
}

/// Apply bomber casualties from facility AA; caller ends the battle afterward.
pub fn apply_aaa_casualties<'a>(
    state: &mut GameState<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &crate::domain::stack::LayeredUnitStacks<'a>,
    rng: &mut dyn CombatRng,
) -> Result<(), CombatError> {
    let current_power = state.current_power();
    let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
    casualties::apply_aaa(&mut state.board, battle, current_power, battle_stacks, casualties)?;
    apply_structure_damage(state, rng)
}

/// Roll industrial damage from surviving raiders and write `StructurePlacement.damage`.
pub fn apply_structure_damage(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<(), CombatError> {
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
    let seed = rng.begin_batch();
    let hits = roll_bombing_damage(&battle_stacks, rng, current_power);
    state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?.roll_seed = Some(seed);
    let cap = bombing_damage_cap(placement, territory.ipc_value);
    apply_bombing_damage(&mut placement, hits, cap);
    state.structures.insert(territory, placement);
    Ok(())
}
