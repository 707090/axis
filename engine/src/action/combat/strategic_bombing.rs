use crate::domain::api::openapi_gen::{BombingTargetSource, DiceMode, UnitAbilityTag};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::UnitId;
use crate::domain::combat::CombatHits;
use crate::domain::phase::SbrRaidStep;
use crate::domain::stack::{BattleSide, BoardLayer, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::tech::{effective_stats, owned_techs};
use crate::random::{GameRng, roll_hits};

use super::roll::{roll_bombing_damage, roll_facility_aaa};
use crate::domain::combat::CombatError;

/// Begin a strategic bombing raid (air duel when escorts rule is on, then facility AA).
/// Returns `None` when the raid finished (structure damage applied / bombers retreated).
pub fn begin_raid(state: &mut GameState, escorts_allowed: bool, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    if escorts_allowed {
        let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        let battle_stacks = state.board.stacks_in_airspace(battle.territory);
        let attacker = state.current_power();
        let interceptor_count = battle_stacks.filter_units(&state.rules, BattleSide::defending(attacker.id) & UnitAbilityTag::BomberInterceptor).count_units();
        if interceptor_count > 0 {
            return start_air_duel_attacker_fire(state, dice_mode, rng);
        }
        let territory = *battle.territory.resolve(&state.rules);
        let escorts: Vec<_> =
            state.board.stacks_in_airspace(territory.id).filter_units(&state.rules, attacker & UnitAbilityTag::BomberEscort).cloned().collect();
        state
            .board
            .transfer_stacks_board_layer(&state.rules, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
            .map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    facility_aaa_or_complete(state, dice_mode, rng)
}

/// After defender intercept casualties: roll interceptor return fire (per-unit `sbr_defense`), then withdraw/AA.
pub fn after_defender_intercept_casualties(state: &mut GameState, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let territory = *battle.territory.resolve(&state.rules);
    let battle_stacks = state.board.stacks_in_airspace(territory.id);
    let attacker = state.current_power();
    let interceptors: Vec<_> =
        battle_stacks.filter_units(&state.rules, BattleSide::defending(attacker.id) & UnitAbilityTag::BomberInterceptor).cloned().collect();
    if interceptors.is_empty() {
        let escorts: Vec<_> =
            state.board.stacks_in_airspace(territory.id).filter_units(&state.rules, attacker & UnitAbilityTag::BomberEscort).cloned().collect();
        state
            .board
            .transfer_stacks_board_layer(&state.rules, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
            .map_err(|_| CombatError::InvalidUnitMovement)?;
        return facility_aaa_or_complete(state, dice_mode, rng);
    }
    let seed = rng.begin_batch();
    let mut hits = 0u16;
    for stack in &interceptors {
        let unit = stack.unit.resolve(&state.rules);
        let threshold = effective_stats(unit, owned_techs(&state.techs, stack.power)).sbr_defense;
        hits = hits.saturating_add(roll_hits(rng, stack.count, threshold, dice_mode));
    }
    let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
    battle.roll_seed = Some(seed);
    if hits > 0 {
        let mut combat_hits = CombatHits::default();
        // TODO: UnitId 0 sentinel is a code smell — no firer unit for air-duel / facility AA;
        // assignment is side-scoped via the SBR casualty phase, not firer identity.
        *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
        battle.defender_hits = combat_hits;
        return Ok(Some(SbrRaidStep::AttackerCasualties));
    }
    battle.defender_hits.clear();
    let escorts: Vec<_> = state.board.stacks_in_airspace(territory.id).filter_units(&state.rules, attacker & UnitAbilityTag::BomberEscort).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(&state.rules, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    facility_aaa_or_complete(state, dice_mode, rng)
}

/// After attacker intercept casualties: withdraw escorts and continue to facility AA.
pub fn after_attacker_intercept_casualties(state: &mut GameState, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let territory = *battle.territory.resolve(&state.rules);
    let attacker = state.current_power();
    let escorts: Vec<_> = state.board.stacks_in_airspace(territory.id).filter_units(&state.rules, attacker & UnitAbilityTag::BomberEscort).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(&state.rules, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    facility_aaa_or_complete(state, dice_mode, rng)
}

fn start_air_duel_attacker_fire(state: &mut GameState, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let battle_stacks = state.board.stacks_in_airspace(battle.territory);
    let attacker = state.current_power();
    // Abilities already gated which units may enter structure airspace as raiders.
    let raiders: Vec<_> = battle_stacks.filter_units(&state.rules, attacker).cloned().collect();
    let seed = rng.begin_batch();
    let mut hits = 0u16;
    for stack in &raiders {
        let unit = stack.unit.resolve(&state.rules);
        let threshold = effective_stats(unit, owned_techs(&state.techs, stack.power)).sbr_attack;
        hits = hits.saturating_add(roll_hits(rng, stack.count, threshold, dice_mode));
    }
    let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
    battle.roll_seed = Some(seed);
    if hits > 0 {
        let mut combat_hits = CombatHits::default();
        // TODO: UnitId 0 sentinel is a code smell — no firer unit for air-duel / facility AA;
        // assignment is side-scoped via the SBR casualty phase, not firer identity.
        *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
        battle.attacker_hits = combat_hits;
        return Ok(Some(SbrRaidStep::DefenderCasualties));
    }
    battle.attacker_hits.clear();
    after_defender_intercept_casualties(state, dice_mode, rng)
}

fn facility_aaa_or_complete(state: &mut GameState, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let battle_stacks = state.board.stacks_in_airspace(battle.territory);
    let current_power = state.current_power;
    let defender = battle.defender_actor;
    let num_bombers = battle_stacks.filter_units(&state.rules, current_power & UnitAbilityTag::StrategicBomber).count_units();
    if num_bombers > 0 {
        let seed = rng.begin_batch();
        let hits = roll_facility_aaa(&state.rules, &battle_stacks, rng, current_power, defender, dice_mode, &state.techs);
        let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        battle.roll_seed = Some(seed);
        if hits > 0 {
            let mut combat_hits = CombatHits::default();
            // TODO: UnitId 0 sentinel is a code smell — no firer unit for industrial AA;
            // assignment is air-only via AAA phase validation.
            *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
            battle.defender_hits = combat_hits;
            return Ok(Some(SbrRaidStep::FacilityAaaCasualties));
        }
    }
    apply_structure_damage(state, rng)?;
    Ok(None)
}

/// Roll industrial damage from surviving bombers, then move them to Retreated.
pub fn apply_structure_damage(state: &mut GameState, rng: &mut dyn GameRng) -> Result<(), CombatError> {
    let (territory_id, battle_stacks) = {
        let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        (battle.territory, state.board.stacks_in_airspace(battle.territory).to_vec())
    };
    let territory = *territory_id.resolve(&state.rules);

    let Some(mut placement) = state.structure_at(territory_id) else {
        return Err(CombatError::InvalidBombingTarget(territory_id));
    };
    if !placement.is_bombing_target_for_source(&state.rules, BombingTargetSource::StrategicBombing) {
        return Err(CombatError::InvalidBombingTarget(territory_id));
    }
    let Some(cap) = placement.bombing_damage_cap(&state.rules, territory.ipc_value) else {
        return Err(CombatError::InvalidBombingTarget(territory_id));
    };

    let current_power = state.current_power;
    let seed = rng.begin_batch();
    let hits = roll_bombing_damage(&state.rules, &battle_stacks, rng, current_power, &state.techs);
    state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?.roll_seed = Some(seed);
    placement.apply_bombing_damage(hits, cap);
    state.structures.insert(territory_id, placement);
    let bombers: Vec<_> =
        state.board.stacks_in_airspace(territory_id).filter_units(&state.rules, current_power & UnitAbilityTag::StrategicBomber).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(&state.rules, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, bombers)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    Ok(())
}
