use crate::domain::api::openapi_gen::{DiceMode, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::UnitId;
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatHits;
use crate::domain::phase::{SbrRaidStep, TurnPhase};
use crate::domain::stack::{BattleSide, BoardLayer, UnitMoves, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::structure::{apply_bombing_damage, bombing_damage_cap, has_bombing_target};
use crate::random::{CombatRng, roll_hits};
use std::collections::BTreeSet;

use super::roll::{roll_bombing_damage, roll_facility_aaa};
use crate::domain::combat::CombatError;

/// Validate Commit Interceptors `Move` orders: same-territory empty paths into
/// `structure_airspace`, acting power's BomberInterceptor stacks on pending SBR territories.
pub fn validate_for_commit_interceptors<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    movement: &UnitMoves<'a>,
    escorts_allowed: bool,
) -> Result<(), CombatError> {
    let TurnPhase::CommitInterceptors { power: acting_id } = state.phase else {
        return Err(CombatError::InvalidUnitMovement);
    };
    let Some(acting) = state.powers_needing_sbr_interceptor_commit(escorts_allowed).into_iter().find(|power| power.id == acting_id) else {
        return Err(CombatError::InvalidUnitMovement);
    };

    let pending_sbr: BTreeSet<_> =
        state.pending_battles(board).into_iter().filter(|battle| battle.kind == BattleKind::StrategicBombing).map(|battle| battle.territory).collect();

    let mut scratch = state.board.layer(BoardLayer::Default).clone();
    for unit_move in &movement.moves {
        if unit_move.destination_layer != BoardLayer::StructureAirspace {
            return Err(CombatError::InvalidUnitMovement);
        }
        if !unit_move.path().is_empty() {
            return Err(CombatError::InvalidUnitMovement);
        }
        if !pending_sbr.contains(&unit_move.origin.id) {
            return Err(CombatError::NotContested(unit_move.origin.id));
        }
        if unit_move.stack.power.id != acting.id {
            return Err(CombatError::NonActingPowerUnits);
        }
        if !unit_move.stack.unit.has_ability(UnitAbilityTag::BomberInterceptor) {
            return Err(CombatError::InvalidUnitMovement);
        }
        let Some(default_stacks) = scratch.get_mut(&unit_move.origin.id) else {
            return Err(CombatError::InvalidUnitMovement);
        };
        default_stacks.take_unit(&unit_move.stack).map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    Ok(())
}

/// Begin a strategic bombing raid (air duel when escorts rule is on, then facility AA).
/// Returns `None` when the raid finished (structure damage applied / bombers retreated).
pub fn begin_raid(state: &mut GameState<'_>, escorts_allowed: bool, dice_mode: &DiceMode, rng: &mut dyn CombatRng) -> Result<Option<SbrRaidStep>, CombatError> {
    if escorts_allowed {
        let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        let battle_stacks = state.board.stacks_in_airspace(battle.territory.id);
        let attacker = state.current_power();
        let interceptor_count = battle_stacks.filter_units(BattleSide::defending(attacker) & UnitAbilityTag::BomberInterceptor).count_units();
        if interceptor_count > 0 {
            return start_air_duel_attacker_fire(state, dice_mode, rng);
        }
        let escorts: Vec<_> = state.board.stacks_in_airspace(battle.territory.id).filter_units(attacker & UnitAbilityTag::BomberEscort).cloned().collect();
        state
            .board
            .transfer_stacks_board_layer(battle.territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
            .map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    facility_aaa_or_complete(state, dice_mode, rng)
}

/// After defender intercept casualties: roll interceptor return fire @2, then withdraw/AA.
pub fn after_defender_intercept_casualties(
    state: &mut GameState<'_>,
    dice_mode: &DiceMode,
    rng: &mut dyn CombatRng,
) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let territory = battle.territory;
    let battle_stacks = state.board.stacks_in_airspace(territory.id);
    let attacker = state.current_power();
    let interceptor_count = battle_stacks.filter_units(BattleSide::defending(attacker) & UnitAbilityTag::BomberInterceptor).count_units();
    if interceptor_count == 0 {
        let escorts: Vec<_> = state.board.stacks_in_airspace(territory.id).filter_units(attacker & UnitAbilityTag::BomberEscort).cloned().collect();
        state
            .board
            .transfer_stacks_board_layer(territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
            .map_err(|_| CombatError::InvalidUnitMovement)?;
        return facility_aaa_or_complete(state, dice_mode, rng);
    }
    let seed = rng.begin_batch();
    let hits = roll_hits(rng, interceptor_count, 2, dice_mode);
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
    let escorts: Vec<_> = state.board.stacks_in_airspace(territory.id).filter_units(attacker & UnitAbilityTag::BomberEscort).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    facility_aaa_or_complete(state, dice_mode, rng)
}

/// After attacker intercept casualties: withdraw escorts and continue to facility AA.
pub fn after_attacker_intercept_casualties(
    state: &mut GameState<'_>,
    dice_mode: &DiceMode,
    rng: &mut dyn CombatRng,
) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let territory = battle.territory;
    let attacker = state.current_power();
    let escorts: Vec<_> = state.board.stacks_in_airspace(territory.id).filter_units(attacker & UnitAbilityTag::BomberEscort).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    facility_aaa_or_complete(state, dice_mode, rng)
}

fn start_air_duel_attacker_fire(state: &mut GameState<'_>, dice_mode: &DiceMode, rng: &mut dyn CombatRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let battle_stacks = state.board.stacks_in_airspace(battle.territory.id);
    let attacker = state.current_power();
    // Abilities already gated which units may enter structure airspace as raiders.
    let raider_count = battle_stacks.filter_units(attacker).count_units();
    let seed = rng.begin_batch();
    let hits = roll_hits(rng, raider_count, 1, dice_mode);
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

fn facility_aaa_or_complete(state: &mut GameState<'_>, dice_mode: &DiceMode, rng: &mut dyn CombatRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let battle_stacks = state.board.stacks_in_airspace(battle.territory.id);
    let current_power = state.current_power();
    let num_bombers = battle_stacks.filter_units(current_power & UnitAbilityTag::StrategicBomber).count_units();
    if num_bombers > 0 {
        let seed = rng.begin_batch();
        let hits = roll_facility_aaa(&battle_stacks, rng, current_power, dice_mode);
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
pub fn apply_structure_damage(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<(), CombatError> {
    let (territory, battle_stacks) = {
        let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        (battle.territory, state.board.stacks_in_airspace(battle.territory.id).to_vec())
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
    let bombers: Vec<_> = state.board.stacks_in_airspace(territory.id).filter_units(current_power & UnitAbilityTag::StrategicBomber).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, bombers)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    Ok(())
}
