use super::MovementError;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, BoardPlacements, MoveAction, UnitMove, UnitStack, UnitStackSlice, cargo_matches};
use crate::domain::state::GameState;
use crate::domain::territory_status;
use std::collections::BTreeMap;

/// Ally guest Load XOR Unload on a same-alliance carrier (1942 2e p.19 / p.30).
///
/// Caller must already know the moving stack is not the active power (`check_stack_ownership`).
pub fn validate_carrier_control<'a>(current: PowerDef<'a>, unit_move: &UnitMove<'a>) -> Result<(), MovementError> {
    let carrier = &unit_move.stack;
    debug_assert_ne!(carrier.power.id, current.id);

    let has_load = unit_move.path().iter().any(|step| matches!(step, MoveAction::Load { .. }));
    let has_unload = unit_move.path().iter().any(|step| matches!(step, MoveAction::Unload(_)));
    if !has_load && !has_unload {
        return Err(MovementError::ForeignStack { unit: carrier.unit.id });
    }
    if carrier.power.alliance != current.alliance {
        return Err(MovementError::ForeignCarrier);
    }
    if unit_move.traveled() {
        return Err(MovementError::NotCarrierOwner);
    }
    // Guest cargo boards on the owner's turn and offloads on a later turn — not both at once.
    if has_load && has_unload {
        return Err(MovementError::AllyCarrierSameTurnLoadUnload);
    }
    Ok(())
}

pub fn validate_only_one_unload_step<'a>(path: &[MoveAction<'a>]) -> Result<(), MovementError> {
    let unload_steps = path.iter().filter(|step| matches!(step, MoveAction::Unload(_)));
    if unload_steps.count() > 1 {
        return Err(MovementError::MultipleUnloadSteps);
    }
    Ok(())
}

pub fn validate_unloading_to_hostile_land<'a>(
    control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    current: PowerDef<'a>,
    path: &[MoveAction<'a>],
) -> Result<(), MovementError> {
    let unloads_to_hostile = path
        .iter()
        .filter_map(|step| match step {
            MoveAction::Unload(step) => Some(step),
            _ => None,
        })
        .any(|territory| territory_status::owner(control, territory.id).is_some_and(|owner| owner.alliance != current.alliance));
    if unloads_to_hostile {
        Ok(())
    } else {
        Err(MovementError::HostileUnloadRequired)
    }
}

/// During combat move, load/unload steps are only valid on an amphibious assault path
/// (one that includes an unload to hostile or neutral land).
pub fn validate_combat_transport_path<'a>(
    control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    current: PowerDef<'a>,
    path: &[MoveAction<'a>],
    phase: TurnPhase,
) -> Result<(), MovementError> {
    if phase != TurnPhase::CombatMove {
        return Ok(());
    }
    let has_transport_steps = path.iter().any(|step| matches!(step, MoveAction::Load { .. } | MoveAction::Unload(_)));
    if !has_transport_steps {
        return Ok(());
    }
    validate_unloading_to_hostile_land(control, current, path)?;
    Ok(())
}

pub fn validate_load_step<'a>(
    control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    placements: &BoardPlacements<'a>,
    current: PowerDef<'a>,
    topology: &BoardTopology<'_>,
    at: TerritoryDef<'a>,
    carrier: &UnitStack<'a>,
    land_from: TerritoryDef<'a>,
    cargo: &UnitStack<'a>,
    _phase: TurnPhase,
) -> Result<(), MovementError> {
    if !carrier.unit.has_ability(UnitAbilityTag::MoveLoading) {
        return Err(MovementError::NoMoveLoading { unit: carrier.unit.id });
    }
    if carrier.unit.cargo_profile().is_none() {
        return Err(MovementError::NonCarrierUnit { unit: carrier.unit.id });
    }
    if land_from.kind != TerritoryKind::Land {
        return Err(MovementError::NotLandTerritory { territory: land_from.id });
    }
    if !topology.is_adjacent(at.id, land_from.id) {
        return Err(MovementError::LandNotAdjacent { at: at.id, land: land_from.id });
    }
    if !territory_status::is_territory_friendly(control, placements, at, current) {
        return Err(MovementError::LoadInNonFriendlySea { territory: at.id });
    }
    if carrier.power.alliance != current.alliance {
        return Err(MovementError::ForeignCarrier);
    }
    if cargo.power.id != current.id {
        return Err(MovementError::ForeignCargo);
    }
    if cargo.moved {
        return Err(MovementError::UnitAlreadyMoved { unit: cargo.unit.id });
    }
    let land_stacks = placements.stacks_in(land_from.id);
    if !land_stacks.iter().any(|existing| existing.same_identity(cargo)) {
        return Err(MovementError::CargoNotPresent {
            territory: land_from.id,
            unit: cargo.unit.id,
        });
    }
    let profile = carrier.unit.cargo_profile().ok_or(MovementError::NonCarrierUnit { unit: carrier.unit.id })?;
    let mut merged = carrier.abilities.cargo.as_ref().ok_or(MovementError::NonCarrierUnit { unit: carrier.unit.id })?.clone();
    merged.merge(cargo.clone());
    if !cargo_matches(profile, &merged) {
        return Err(MovementError::InvalidCargoComposition);
    }
    Ok(())
}

pub fn apply_load_step<'a>(
    board: &mut BoardPlacements<'a>,
    carrier: &mut UnitStack<'a>,
    land_from: TerritoryDef<'a>,
    cargo: &UnitStack<'a>,
) -> Result<(), MovementError> {
    board.take_stack(land_from.id, cargo)?;
    let hold = carrier.abilities.cargo.as_mut().ok_or(MovementError::NonCarrierUnit { unit: carrier.unit.id })?;
    hold.merge(cargo.clone());
    Ok(())
}

pub fn validate_unload_step<'a>(
    control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    current: PowerDef<'a>,
    topology: &BoardTopology<'_>,
    at: TerritoryDef<'a>,
    carrier: &UnitStack<'a>,
    land_to: TerritoryDef<'a>,
    phase: TurnPhase,
) -> Result<(), MovementError> {
    if !carrier.unit.has_ability(UnitAbilityTag::MoveLoading) {
        return Err(MovementError::NoMoveLoading { unit: carrier.unit.id });
    }
    if carrier.unit.cargo_profile().is_none() {
        return Err(MovementError::NonCarrierUnit { unit: carrier.unit.id });
    }
    if land_to.kind != TerritoryKind::Land {
        return Err(MovementError::NotLandTerritory { territory: land_to.id });
    }
    if !topology.is_adjacent(at.id, land_to.id) {
        return Err(MovementError::LandNotAdjacent { at: at.id, land: land_to.id });
    }
    if carrier.power.alliance != current.alliance {
        return Err(MovementError::ForeignCarrier);
    }
    let cargo = carrier.abilities.cargo.as_ref().filter(|cargo| !cargo.is_empty()).ok_or(MovementError::EmptyCargo)?;
    let has_own = cargo.iter().any(|stack| stack.power.id == current.id);
    if !has_own {
        return Err(MovementError::ForeignCargo);
    }
    match phase {
        TurnPhase::CombatMove => {
            if territory_status::owner(control, land_to.id).is_some_and(|owner| owner.alliance != current.alliance) {
                Ok(())
            } else {
                Err(MovementError::UnloadToNonHostileInCombat { territory: land_to.id })
            }
        }
        TurnPhase::NoncombatMove => {
            if territory_status::owner(control, land_to.id).is_some_and(|owner| owner.alliance == current.alliance) {
                Ok(())
            } else {
                Err(MovementError::UnloadToNonFriendlyInNoncombat { territory: land_to.id })
            }
        }
        _ => Err(MovementError::InvalidLoadPhase),
    }
}

pub fn apply_unload_step<'a>(
    board: &mut BoardPlacements<'a>,
    current: PowerDef<'a>,
    carrier: &mut UnitStack<'a>,
    land_to: TerritoryDef<'a>,
    phase: TurnPhase,
) -> Result<(), MovementError> {
    let hold = carrier.abilities.cargo.as_mut().ok_or(MovementError::EmptyCargo)?;
    if hold.is_empty() {
        return Err(MovementError::EmptyCargo);
    }
    let unload_stacks = hold.filter_units(current).collect_stacks();
    let ally_stacks = hold.filter_units(!current).collect_stacks();
    if unload_stacks.is_empty() {
        return Err(MovementError::ForeignCargo);
    }
    *hold = ally_stacks;
    let layer = match phase {
        TurnPhase::CombatMove => BoardLayer::Beaches,
        TurnPhase::NoncombatMove => BoardLayer::Default,
        _ => return Err(MovementError::InvalidLoadPhase),
    };
    for stack in unload_stacks.iter() {
        board.add_stack_to_layer(layer, land_to, stack.clone().with_moved(true))?;
    }
    Ok(())
}

/// Materialize announced combat unloads into `land` from `turn_history.combat_unloads`.
///
/// Only carriers named by those stored moves (power + unit, up to recorded count) unload their
/// remaining own-power cargo onto [`BoardLayer::Beaches`]. Idempotent when cargo is already gone.
pub fn materialize_amphibious_unloads_for_land<'a>(state: &mut GameState<'a>, land: TerritoryDef<'a>) -> Result<(), MovementError> {
    if !state.turn_history.materialized_combat_unload_lands.insert(land.id) {
        return Ok(());
    }
    let current = state.current_power();
    let moves: Vec<_> = state
        .turn_history
        .combat_unloads
        .iter()
        .filter(|unit_move| unit_move.unloads_with_location().any(|(_, unload_land)| unload_land.id == land.id))
        .cloned()
        .collect();
    for unit_move in moves {
        for (sea, unload_land) in unit_move.unloads_with_location() {
            if unload_land.id != land.id {
                continue;
            }
            let mut remaining = unit_move.stack.count;
            while remaining > 0 {
                let Some(carrier) = state
                    .board
                    .stacks_in(sea.id)
                    .iter()
                    .find(|stack| {
                        stack.power.id == unit_move.stack.power.id
                            && stack.unit.id == unit_move.stack.unit.id
                            && stack.abilities.cargo.as_ref().is_some_and(|cargo| cargo.iter().any(|hold| hold.power.id == current.id))
                    })
                    .cloned()
                else {
                    break;
                };
                let mut one = carrier.clone();
                one.count = 1;
                state.board.take_stack(sea.id, &one)?;
                apply_unload_step(&mut state.board, current, &mut one, land, TurnPhase::CombatMove)?;
                state.board.add_stack(sea, one)?;
                remaining = remaining.saturating_sub(1);
            }
        }
    }
    state.board.consolidate_stacks();
    Ok(())
}

/// Reserved for edition-specific load constraints.
pub fn validate_load_context() {}

/// Adjacent land territories where `carrier` at `at` can load at least one cargo unit.
pub fn legal_load_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    at: TerritoryId,
    carrier: &UnitStack<'a>,
    phase: TurnPhase,
) -> Vec<TerritoryId> {
    if !matches!(phase, TurnPhase::CombatMove | TurnPhase::NoncombatMove) {
        return Vec::new();
    }
    if !carrier.unit.has_ability(UnitAbilityTag::MoveLoading) || carrier.unit.cargo_profile().is_none() {
        return Vec::new();
    }
    if !board.has_territory(at) {
        return Vec::new();
    }
    let at_def = board.territory(at);
    let mut lands = Vec::new();
    for &land in board.neighbors(at) {
        if land.kind != TerritoryKind::Land {
            continue;
        }
        let has_loadable = state.board.stacks_in(land.id).iter().any(|stack| {
            let mut probe = stack.clone();
            probe.count = 1;
            validate_load_step(&state.control, &state.board, state.current_power(), board, at_def, carrier, land, &probe, phase).is_ok()
        });
        if has_loadable {
            lands.push(land.id);
        }
    }
    lands
}

/// Adjacent land territories where `carrier` at `at` can unload in `phase`.
pub fn legal_unload_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    at: TerritoryId,
    carrier: &UnitStack<'a>,
    phase: TurnPhase,
) -> Vec<TerritoryId> {
    if !matches!(phase, TurnPhase::CombatMove | TurnPhase::NoncombatMove) {
        return Vec::new();
    }
    if !carrier.unit.has_ability(UnitAbilityTag::MoveLoading) || carrier.unit.cargo_profile().is_none() {
        return Vec::new();
    }
    if !board.has_territory(at) {
        return Vec::new();
    }
    let at_def = board.territory(at);
    let mut lands = Vec::new();
    for &land in board.neighbors(at) {
        if validate_unload_step(&state.control, state.current_power(), board, at_def, carrier, land, phase).is_ok() {
            lands.push(land.id);
        }
    }
    lands
}

/// Land stacks that can embark onto `carrier` at `at` from `land`, with `count` set to the
/// maximum loadable amount of that identity alone (given current hold).
pub fn legal_load_cargo<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    at: TerritoryId,
    land: TerritoryId,
    carrier: &UnitStack<'a>,
    phase: TurnPhase,
) -> Vec<UnitStack<'a>> {
    use crate::domain::stack::cargo_remaining_capacity_for_unit;

    if !matches!(phase, TurnPhase::CombatMove | TurnPhase::NoncombatMove) {
        return Vec::new();
    }
    let Some(profile) = carrier.unit.cargo_profile() else {
        return Vec::new();
    };
    let Some(hold) = carrier.abilities.cargo.as_ref() else {
        return Vec::new();
    };
    if !board.has_territory(at) || !board.has_territory(land) {
        return Vec::new();
    }
    let at_def = board.territory(at);
    let land_def = board.territory(land);

    let mut out = Vec::new();
    for stack in state.board.stacks_in(land) {
        let capacity = cargo_remaining_capacity_for_unit(profile, hold, stack.unit.id);
        let max = stack.count.min(capacity);
        if max == 0 {
            continue;
        }
        let mut probe = stack.clone();
        probe.count = max;
        if validate_load_step(
            &state.control,
            &state.board,
            state.current_power(),
            board,
            at_def,
            carrier,
            land_def,
            &probe,
            phase,
        )
        .is_ok()
        {
            out.push(probe);
        }
    }
    out
}

/// Whether `carrier`'s hold plus `additions` still matches its cargo profile.
pub fn carrier_can_accept_cargoes<'a>(carrier: &UnitStack<'a>, additions: &[UnitStack<'a>]) -> bool {
    let Some(profile) = carrier.unit.cargo_profile() else {
        return false;
    };
    let Some(hold) = carrier.abilities.cargo.as_ref() else {
        return false;
    };
    let mut merged = hold.clone();
    for add in additions {
        merged.merge(add.clone());
    }
    cargo_matches(profile, &merged)
}
