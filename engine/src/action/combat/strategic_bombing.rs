use crate::domain::api::openapi_gen::{DiceMode, UnitAbilityTag};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::UnitId;
use crate::domain::combat::CombatHits;
use crate::domain::phase::SbrRaidStep;
use crate::domain::stack::{BattleSide, BoardLayer, UnitStackSlice};
use crate::domain::state::GameState;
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
        let interceptor_count =
            battle_stacks.filter_units(&state.catalogs, BattleSide::defending(attacker.id) & UnitAbilityTag::BomberInterceptor).count_units();
        if interceptor_count > 0 {
            return start_air_duel_attacker_fire(state, dice_mode, rng);
        }
        let territory = *battle.territory.resolve(&state.catalogs);
        let escorts: Vec<_> =
            state.board.stacks_in_airspace(territory.id).filter_units(&state.catalogs, attacker & UnitAbilityTag::BomberEscort).cloned().collect();
        state
            .board
            .transfer_stacks_board_layer(&state.catalogs, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
            .map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    facility_aaa_or_complete(state, dice_mode, rng)
}

/// After defender intercept casualties: roll interceptor return fire @2, then withdraw/AA.
pub fn after_defender_intercept_casualties(state: &mut GameState, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let territory = *battle.territory.resolve(&state.catalogs);
    let battle_stacks = state.board.stacks_in_airspace(territory.id);
    let attacker = state.current_power();
    let interceptor_count = battle_stacks.filter_units(&state.catalogs, BattleSide::defending(attacker.id) & UnitAbilityTag::BomberInterceptor).count_units();
    if interceptor_count == 0 {
        let escorts: Vec<_> =
            state.board.stacks_in_airspace(territory.id).filter_units(&state.catalogs, attacker & UnitAbilityTag::BomberEscort).cloned().collect();
        state
            .board
            .transfer_stacks_board_layer(&state.catalogs, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
            .map_err(|_| CombatError::InvalidUnitMovement)?;
        return facility_aaa_or_complete(state, dice_mode, rng);
    }
    let seed = rng.begin_batch();
    let hits = roll_hits(rng, interceptor_count, 2, dice_mode);
    let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
    battle.roll_seed = Some(seed);
    #[cfg(feature = "trace")]
    super::roll::emit_simple_roll_trace("interceptor_return", seed, dice_mode, interceptor_count, 2, attacker.id.get(), None);
    if hits > 0 {
        let mut combat_hits = CombatHits::default();
        // TODO: UnitId 0 sentinel is a code smell — no firer unit for air-duel / facility AA;
        // assignment is side-scoped via the SBR casualty phase, not firer identity.
        *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
        battle.defender_hits = combat_hits;
        #[cfg(feature = "trace")]
        crate::trace::emit_hits_stored("interceptor_return", &CombatHits::default(), &battle.defender_hits);
        return Ok(Some(SbrRaidStep::AttackerCasualties));
    }
    battle.defender_hits.clear();
    let escorts: Vec<_> =
        state.board.stacks_in_airspace(territory.id).filter_units(&state.catalogs, attacker & UnitAbilityTag::BomberEscort).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(&state.catalogs, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    facility_aaa_or_complete(state, dice_mode, rng)
}

/// After attacker intercept casualties: withdraw escorts and continue to facility AA.
pub fn after_attacker_intercept_casualties(state: &mut GameState, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let territory = *battle.territory.resolve(&state.catalogs);
    let attacker = state.current_power();
    let escorts: Vec<_> =
        state.board.stacks_in_airspace(territory.id).filter_units(&state.catalogs, attacker & UnitAbilityTag::BomberEscort).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(&state.catalogs, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, escorts)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    facility_aaa_or_complete(state, dice_mode, rng)
}

fn start_air_duel_attacker_fire(state: &mut GameState, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let battle_stacks = state.board.stacks_in_airspace(battle.territory);
    let attacker = state.current_power();
    // Abilities already gated which units may enter structure airspace as raiders.
    let raider_count = battle_stacks.filter_units(&state.catalogs, attacker).count_units();
    let seed = rng.begin_batch();
    let hits = roll_hits(rng, raider_count, 1, dice_mode);
    let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
    battle.roll_seed = Some(seed);
    #[cfg(feature = "trace")]
    super::roll::emit_simple_roll_trace("air_duel", seed, dice_mode, raider_count, 1, attacker.id.get(), None);
    if hits > 0 {
        let mut combat_hits = CombatHits::default();
        // TODO: UnitId 0 sentinel is a code smell — no firer unit for air-duel / facility AA;
        // assignment is side-scoped via the SBR casualty phase, not firer identity.
        *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
        battle.attacker_hits = combat_hits;
        #[cfg(feature = "trace")]
        crate::trace::emit_hits_stored("air_duel", &battle.attacker_hits, &CombatHits::default());
        return Ok(Some(SbrRaidStep::DefenderCasualties));
    }
    battle.attacker_hits.clear();
    after_defender_intercept_casualties(state, dice_mode, rng)
}

fn facility_aaa_or_complete(state: &mut GameState, dice_mode: &DiceMode, rng: &mut dyn GameRng) -> Result<Option<SbrRaidStep>, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let battle_stacks = state.board.stacks_in_airspace(battle.territory);
    let current_power = state.current_power;
    let num_bombers = battle_stacks.filter_units(&state.catalogs, current_power & UnitAbilityTag::StrategicBomber).count_units();
    if num_bombers > 0 {
        let seed = rng.begin_batch();
        let hits = roll_facility_aaa(&state.catalogs, &battle_stacks, rng, current_power, dice_mode);
        let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        battle.roll_seed = Some(seed);
        #[cfg(feature = "trace")]
        super::roll::emit_simple_roll_trace("facility_aaa", seed, dice_mode, num_bombers, 1, current_power.get(), None);
        if hits > 0 {
            let mut combat_hits = CombatHits::default();
            // TODO: UnitId 0 sentinel is a code smell — no firer unit for industrial AA;
            // assignment is air-only via AAA phase validation.
            *combat_hits.by_unit.entry(UnitId::new(0)).or_insert(0) += hits;
            battle.defender_hits = combat_hits;
            #[cfg(feature = "trace")]
            crate::trace::emit_hits_stored("facility_aaa", &CombatHits::default(), &battle.defender_hits);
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
    let territory = *territory_id.resolve(&state.catalogs);

    let Some(mut placement) = state.structure_at(territory_id) else {
        return Err(CombatError::InvalidBombingTarget(territory_id));
    };
    let Some(cap) = placement.bombing_damage_cap(&state.catalogs, territory.ipc_value) else {
        return Err(CombatError::InvalidBombingTarget(territory_id));
    };

    let current_power = state.current_power;
    let seed = rng.begin_batch();
    let hits = roll_bombing_damage(&state.catalogs, &battle_stacks, rng, current_power);
    state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?.roll_seed = Some(seed);
    #[cfg(feature = "trace")]
    {
        let bomber_count = battle_stacks.filter_units(&state.catalogs, current_power & UnitAbilityTag::StrategicBomber).count_units();
        // Bombing damage always rolls face 1..=6 (threshold unused); treat as threshold 6 for face count.
        super::roll::emit_simple_roll_trace("bombing_damage", seed, &DiceMode::Normal, bomber_count, 6, current_power.get(), None);
    }
    placement.apply_bombing_damage(hits, cap);
    state.structures.insert(territory_id, placement);
    let bombers: Vec<_> =
        state.board.stacks_in_airspace(territory_id).filter_units(&state.catalogs, current_power & UnitAbilityTag::StrategicBomber).cloned().collect();
    state
        .board
        .transfer_stacks_board_layer(&state.catalogs, territory, BoardLayer::StructureAirspace, BoardLayer::Retreated, bombers)
        .map_err(|_| CombatError::InvalidUnitMovement)?;
    Ok(())
}
