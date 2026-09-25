use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::catalog::UnitId;
use crate::domain::combat::CombatHits;
use crate::domain::stack::UnitStackSlice;
use crate::domain::state::GameState;
use crate::domain::structure::{apply_bombing_damage, bombing_damage_cap, has_bombing_target};
use crate::random::CombatRng;

use super::roll::{roll_bombing_damage, roll_facility_aaa};
use crate::domain::combat::CombatError;

pub enum SbrRaidStep {
    FacilityAaaCasualties,
    Complete,
}

/// Begin a strategic bombing raid: facility AA only (ground-stack AAA does not participate).
pub fn begin_raid(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<SbrRaidStep, CombatError> {
    let battle_stacks = state.active_battle_stacks_owned()?;
    let current_power = state.current_power();
    let num_bombers = battle_stacks.filter_units(current_power & UnitAbilityTag::StrategicBomber).count_units();
    if num_bombers > 0 {
        let seed = rng.begin_batch();
        let hits = roll_facility_aaa(&battle_stacks, rng, current_power, &state.dice_mode);
        let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        battle.roll_seed = Some(seed);
        if hits > 0 {
            let mut combat_hits = CombatHits::default();
            // No firer unit for industrial AA; assignment is air-only via AAA phase validation.
            *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;

            battle.defender_hits = combat_hits;
            return Ok(SbrRaidStep::FacilityAaaCasualties);
        }
    }
    apply_structure_damage(state, rng)?;
    Ok(SbrRaidStep::Complete)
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
