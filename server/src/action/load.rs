use crate::action::error::NextPhaseError;
use crate::action::movement::MovementError;
use crate::action::phase::TurnPhase;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::cargo::cargo_matches;
use crate::domain::catalog::TerritoryDef;
use crate::domain::stack::{MoveAction, UnitStack};
use crate::domain::state::GameState;

pub fn validate_only_one_unload_step<'a>(path: &[MoveAction<'a>]) -> Result<(), MovementError> {
    let unload_steps = path.iter().filter(|step| matches!(step, MoveAction::Unload(_)));
    if unload_steps.count() > 1 {
        return Err(MovementError::MultipleUnloadSteps);
    }
    Ok(())
}

pub fn validate_unloading_to_hostile_land<'a>(state: &GameState<'a>, path: &[MoveAction<'a>]) -> Result<(), MovementError> {
    let mut unloads = path.iter().filter(|step| matches!(step, MoveAction::Unload(_)));
    while let Some(MoveAction::Unload(territory)) = unloads.next() {
        if !state.is_territory_hostile(*territory, state.current_power()) {
            return Err(MovementError::HostileUnloadRequired);
        }
    }
    Ok(())
}

/// During combat move, load/unload steps are only valid on an amphibious assault path
/// (one that includes an unload to hostile or neutral land).
pub fn validate_combat_transport_path<'a>(state: &GameState<'a>, path: &[MoveAction<'a>], phase: TurnPhase) -> Result<(), MovementError> {
    if phase != TurnPhase::CombatMove {
        return Ok(());
    }
    let has_transport_steps = path.iter().any(|step| matches!(step, MoveAction::Load { .. } | MoveAction::Unload(_)));
    if !has_transport_steps {
        return Ok(());
    }
    let has_hostile_unload = path.iter().any(|step| {
        let MoveAction::Unload(territory) = step else {
            return false;
        };
        !is_friendly_land(state, *territory)
    });
    if !has_hostile_unload {
        return Err(MovementError::HostileUnloadRequired);
    }
    Ok(())
}

pub(crate) fn is_friendly_land(state: &GameState<'_>, territory: TerritoryDef<'_>) -> bool {
    territory.kind == TerritoryKind::Land && state.owner(territory.id).is_some_and(|owner| owner.alliance == state.current_power().alliance)
}

pub fn validate_load_step<'a>(
    state: &GameState<'a>,
    board: &BoardTopology,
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
    if !board.neighbors(at.id).contains(&land_from.id) {
        return Err(MovementError::LandNotAdjacent { at: at.id, land: land_from.id });
    }
    if !is_friendly_land(state, land_from) {
        return Err(MovementError::LoadFromNonFriendlyLand { territory: land_from.id });
    }
    if cargo.power.id != state.current_power().id {
        return Err(MovementError::ForeignCargo);
    }
    if cargo.moved {
        return Err(MovementError::UnitAlreadyMoved { unit: cargo.unit.id });
    }
    let land_stacks = state.stacks_in(land_from.id);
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
    state: &mut GameState<'a>,
    carrier: &mut UnitStack<'a>,
    land_from: TerritoryDef<'a>,
    cargo: &UnitStack<'a>,
) -> Result<(), NextPhaseError> {
    state.take_stack(land_from.id, cargo)?;
    let hold = carrier.abilities.cargo.as_mut().ok_or(MovementError::NonCarrierUnit { unit: carrier.unit.id })?;
    hold.merge(cargo.clone());
    Ok(())
}

pub fn validate_unload_step<'a>(
    state: &GameState<'a>,
    board: &BoardTopology,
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
    if !board.neighbors(at.id).contains(&land_to.id) {
        return Err(MovementError::LandNotAdjacent { at: at.id, land: land_to.id });
    }
    let cargo = carrier.abilities.cargo.as_ref().filter(|cargo| !cargo.is_empty()).ok_or(MovementError::EmptyCargo)?;
    for stack in cargo.iter() {
        if stack.power.id != state.current_power().id {
            return Err(MovementError::ForeignCargo);
        }
    }
    match phase {
        TurnPhase::CombatMove => {
            if is_friendly_land(state, land_to) {
                return Err(MovementError::UnloadToFriendlyInCombat { territory: land_to.id });
            }
        }
        TurnPhase::NoncombatMove => {
            if !is_friendly_land(state, land_to) {
                return Err(MovementError::UnloadToHostileInNoncombat { territory: land_to.id });
            }
        }
        _ => return Err(MovementError::InvalidLoadPhase),
    }
    Ok(())
}

pub fn apply_unload_step<'a>(state: &mut GameState<'a>, carrier: &mut UnitStack<'a>, land_to: TerritoryDef<'a>) -> Result<(), NextPhaseError> {
    let hold = carrier.abilities.cargo.as_mut().ok_or(MovementError::EmptyCargo)?;
    if hold.is_empty() {
        return Err(MovementError::EmptyCargo.into());
    }
    let unloaded = std::mem::take(hold);
    for stack in unloaded.iter() {
        state.add_stack(land_to, stack.clone().with_moved(true))?;
    }
    Ok(())
}

/// Reserved for edition-specific load constraints.
pub fn validate_load_context() {}
