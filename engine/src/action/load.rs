use crate::action::movement::MovementError;
use crate::action::phase::TurnPhase;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::cargo::cargo_matches;
use crate::domain::catalog::{CatalogResolved, Catalogs, TerritoryDef, TerritoryId};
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
    let unloads_to_hostile = path
        .iter()
        .filter_map(|step| match step {
            MoveAction::Unload(step) => Some(step),
            _ => None,
        })
        .any(|territory| state.is_territory_hostile(*territory, state.current_power()));
    if unloads_to_hostile {
        Ok(())
    } else {
        Err(MovementError::HostileUnloadRequired)
    }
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
    validate_unloading_to_hostile_land(state, path)?;
    Ok(())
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
    if state.is_territory_hostile(land_from, state.current_power()) {
        return Err(MovementError::LoadFromNonFriendlyLand { territory: land_from.id });
    }
    if cargo.power.id != state.current_power().id {
        return Err(MovementError::ForeignCargo);
    }
    if cargo.moved {
        return Err(MovementError::UnitAlreadyMoved { unit: cargo.unit.id });
    }
    let land_stacks = state.board.stacks_in(land_from.id);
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
) -> Result<(), MovementError> {
    state.board.take_stack(land_from.id, cargo)?;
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
    let is_hostile = state.is_territory_hostile(land_to, state.current_power());
    match (phase, is_hostile) {
        (TurnPhase::CombatMove, true) | (TurnPhase::NoncombatMove, false) => Ok(()),
        (TurnPhase::CombatMove, false) => Err(MovementError::UnloadToFriendlyInCombat { territory: land_to.id }),
        (TurnPhase::NoncombatMove, true) => Err(MovementError::UnloadToHostileInNoncombat { territory: land_to.id }),
        _ => Err(MovementError::InvalidLoadPhase),
    }
}

pub fn apply_unload_step<'a>(state: &mut GameState<'a>, carrier: &mut UnitStack<'a>, land_to: TerritoryDef<'a>, phase: TurnPhase) -> Result<(), MovementError> {
    let hold = carrier.abilities.cargo.as_mut().ok_or(MovementError::EmptyCargo)?;
    if hold.is_empty() {
        return Err(MovementError::EmptyCargo);
    }
    let unloaded = std::mem::take(hold);
    let layer = match phase {
        TurnPhase::CombatMove => crate::domain::BoardLayer::Beaches,
        TurnPhase::NoncombatMove => crate::domain::BoardLayer::Default,
        _ => return Err(MovementError::InvalidLoadPhase),
    };
    for stack in unloaded.iter() {
        state.board.add_stack_to_layer(layer, land_to, stack.clone().with_moved(true))?;
    }
    Ok(())
}

/// Reserved for edition-specific load constraints.
pub fn validate_load_context() {}

/// Adjacent land territories where `carrier` at `at` can load at least one cargo unit.
pub fn legal_load_destinations<'a>(
    state: &GameState<'a>,
    catalogs: &Catalogs,
    board: &BoardTopology,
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
    let at_def = TerritoryDef::expect_from_wire(catalogs, &(at));
    let mut lands = Vec::new();
    for &land_id in board.neighbors(at) {
        let land = TerritoryDef::expect_from_wire(catalogs, &(land_id));
        if land.kind != TerritoryKind::Land {
            continue;
        }
        let has_loadable = state.board.stacks_in(land_id).iter().any(|stack| {
            let mut probe = stack.clone();
            probe.count = 1;
            validate_load_step(state, board, at_def, carrier, land, &probe, phase).is_ok()
        });
        if has_loadable {
            lands.push(land_id);
        }
    }
    lands
}

/// Adjacent land territories where `carrier` at `at` can unload in `phase`.
pub fn legal_unload_destinations<'a>(
    state: &GameState<'a>,
    catalogs: &Catalogs,
    board: &BoardTopology,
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
    let at_def = TerritoryDef::expect_from_wire(catalogs, &(at));
    let mut lands = Vec::new();
    for &land_id in board.neighbors(at) {
        let land = TerritoryDef::expect_from_wire(catalogs, &(land_id));
        if validate_unload_step(state, board, at_def, carrier, land, phase).is_ok() {
            lands.push(land_id);
        }
    }
    lands
}

/// Land stacks that can embark onto `carrier` at `at` from `land`, with `count` set to the
/// maximum loadable amount of that identity alone (given current hold).
pub fn legal_load_cargo<'a>(
    state: &GameState<'a>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    at: TerritoryId,
    land: TerritoryId,
    carrier: &UnitStack<'a>,
    phase: TurnPhase,
) -> Vec<UnitStack<'a>> {
    use crate::domain::cargo::cargo_remaining_capacity_for_unit;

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
    let at_def = TerritoryDef::expect_from_wire(catalogs, &(at));
    let land_def = TerritoryDef::expect_from_wire(catalogs, &(land));

    let mut out = Vec::new();
    for stack in state.board.stacks_in(land) {
        let capacity = cargo_remaining_capacity_for_unit(profile, hold, stack.unit.id);
        let max = stack.count.min(capacity);
        if max == 0 {
            continue;
        }
        let mut probe = stack.clone();
        probe.count = max;
        if validate_load_step(state, board, at_def, carrier, land_def, &probe, phase).is_ok() {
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
