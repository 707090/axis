use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::catalog::UnitId;
use crate::domain::combat::CombatHits;
use crate::domain::stack::{BattleSide, BoardLayer, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::structure::{apply_bombing_damage, bombing_damage_cap, has_bombing_target};
use crate::random::{CombatRng, roll_hits};

use super::roll::{roll_bombing_damage, roll_facility_aaa};
use crate::domain::combat::CombatError;

pub enum SbrRaidStep {
    /// Attacker air fire scored hits; defender assigns interceptor casualties.
    DefenderCasualties,
    /// Interceptor return fire scored hits; attacker assigns escort/bomber casualties.
    AttackerCasualties,
    FacilityAaaCasualties,
    Complete,
}

/// Begin a strategic bombing raid (air duel when escorts rule is on, then facility AA).
pub fn begin_raid(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<SbrRaidStep, CombatError> {
    if state.sbr_escorts_interceptors {
        let battle_stacks = state.active_battle_stacks_owned()?;
        let attacker = state.current_power();
        let interceptor_count = battle_stacks.filter_units(BattleSide::defending(attacker) & UnitAbilityTag::BomberEscort).count_units();
        if interceptor_count > 0 {
            return start_air_duel_attacker_fire(state, rng);
        }
        withdraw_escorts(state)?;
    }
    facility_aaa_or_complete(state, rng)
}

/// After defender intercept casualties: roll interceptor return fire @2, then withdraw/AA.
pub fn after_defender_intercept_casualties(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<SbrRaidStep, CombatError> {
    let battle_stacks = state.active_battle_stacks_owned()?;
    let attacker = state.current_power();
    let interceptor_count = battle_stacks.filter_units(BattleSide::defending(attacker) & UnitAbilityTag::BomberEscort).count_units();
    if interceptor_count == 0 {
        withdraw_escorts(state)?;
        return facility_aaa_or_complete(state, rng);
    }
    let mode = state.dice_mode.clone();
    let seed = rng.begin_batch();
    let hits = roll_hits(rng, interceptor_count, 2, &mode);
    let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
    battle.roll_seed = Some(seed);
    if hits > 0 {
        let mut combat_hits = CombatHits::default();
        *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
        battle.defender_hits = combat_hits;
        return Ok(SbrRaidStep::AttackerCasualties);
    }
    battle.defender_hits.clear();
    withdraw_escorts(state)?;
    facility_aaa_or_complete(state, rng)
}

/// After attacker intercept casualties: withdraw escorts and continue to facility AA.
pub fn after_attacker_intercept_casualties(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<SbrRaidStep, CombatError> {
    withdraw_escorts(state)?;
    facility_aaa_or_complete(state, rng)
}

fn start_air_duel_attacker_fire(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<SbrRaidStep, CombatError> {
    let battle_stacks = state.active_battle_stacks_owned()?;
    let attacker = state.current_power();
    let raider_count = battle_stacks.filter_units(attacker & (UnitAbilityTag::StrategicBomber | UnitAbilityTag::BomberEscort)).count_units();
    let mode = state.dice_mode.clone();
    let seed = rng.begin_batch();
    let hits = roll_hits(rng, raider_count, 1, &mode);
    let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
    battle.roll_seed = Some(seed);
    if hits > 0 {
        let mut combat_hits = CombatHits::default();
        *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
        battle.attacker_hits = combat_hits;
        return Ok(SbrRaidStep::DefenderCasualties);
    }
    battle.attacker_hits.clear();
    after_defender_intercept_casualties(state, rng)
}

fn facility_aaa_or_complete(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<SbrRaidStep, CombatError> {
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
            *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
            battle.defender_hits = combat_hits;
            return Ok(SbrRaidStep::FacilityAaaCasualties);
        }
    }
    finish_raid_damage(state, rng)?;
    Ok(SbrRaidStep::Complete)
}

/// Roll industrial damage from surviving bombers, then move them to Retreated.
pub fn apply_structure_damage(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<(), CombatError> {
    finish_raid_damage(state, rng)
}

fn finish_raid_damage(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<(), CombatError> {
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
    retreat_surviving_bombers(state)?;
    Ok(())
}

/// Move surviving escort fighters from structure airspace onto the Retreated overlay.
pub fn withdraw_escorts(state: &mut GameState<'_>) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let territory = battle.territory;
    let attacker = state.current_power();
    let escorts: Vec<_> = state.board.stacks_in_airspace(territory.id).filter_units(attacker & UnitAbilityTag::BomberEscort).cloned().collect();
    for stack in escorts {
        state.board.transfer_board_layer(territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, stack).map_err(|_| CombatError::BadCasualties)?;
    }
    Ok(())
}

fn retreat_surviving_bombers(state: &mut GameState<'_>) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let territory = battle.territory;
    let attacker = state.current_power();
    let bombers: Vec<_> = state.board.stacks_in_airspace(territory.id).filter_units(attacker & UnitAbilityTag::StrategicBomber).cloned().collect();
    for stack in bombers {
        state.board.transfer_board_layer(territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, stack).map_err(|_| CombatError::BadCasualties)?;
    }
    Ok(())
}
