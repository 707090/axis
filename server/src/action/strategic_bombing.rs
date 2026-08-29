use super::casualties;
use super::error::NextPhaseError;
use crate::domain::stack::UnitStack;
use crate::domain::state::GameState;
use crate::domain::strategic_bombing::{
    facility_aaa_can_fire, facility_aaa_hits_to_combat_hits, roll_bombing_damage, roll_facility_aaa,
};
use crate::domain::structure::{apply_bombing_damage, bombing_damage_cap, has_bombing_target};

pub enum SbrRaidStep {
    FacilityAaaCasualties,
    Complete,
}

/// Begin a strategic bombing raid: facility AA only (ground-stack AAA does not participate).
pub fn begin_raid(state: &mut GameState<'_>) -> Result<SbrRaidStep, NextPhaseError> {
    let battle_stacks = state.active_battle_stacks_owned()?;
    let current_power = state.current_power();
    if facility_aaa_can_fire(&battle_stacks, current_power) {
        let hits = roll_facility_aaa(&battle_stacks, &mut state.rng_seed, current_power);
        if hits > 0 {
            state
                .active_battle
                .as_mut()
                .ok_or(NextPhaseError::NoActiveBattle)?
                .defender_hits = facility_aaa_hits_to_combat_hits(hits);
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
    casualties: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    casualties::apply_attacker(state, battle_stacks, casualties)?;
    apply_structure_damage(state)
}

/// Roll industrial damage from surviving raiders and write `StructurePlacement.damage`.
pub fn apply_structure_damage(state: &mut GameState<'_>) -> Result<(), NextPhaseError> {
    let (territory, battle_stacks) = {
        let battle = state
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        (battle.territory, state.active_battle_stacks_owned()?)
    };

    let Some(mut placement) = state.structure_at(territory.id) else {
        return Err(NextPhaseError::InvalidWire(format!(
            "territory `{}` has no structure to bomb",
            territory.id
        )));
    };
    if !has_bombing_target(placement) {
        return Err(NextPhaseError::InvalidWire(format!(
            "structure at territory `{}` is not a bombing target",
            territory.id
        )));
    }

    let current_power = state.current_power();
    let hits = roll_bombing_damage(&battle_stacks, &mut state.rng_seed, current_power);
    let cap = bombing_damage_cap(placement, territory.ipc_value);
    apply_bombing_damage(&mut placement, hits, cap);
    state.structures.insert(territory, placement);
    Ok(())
}
