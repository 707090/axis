use crate::action::error::{LoadError, NextPhaseError};
use crate::action::phase::TurnPhase;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::cargo::{cargo_matches, cargo_profile};
use crate::domain::catalog::TerritoryDef;
use crate::domain::stack::{MoveAction, UnitStack};
use crate::domain::state::GameState;

/// During combat move, load/unload steps are only valid on an amphibious assault path
/// (one that includes an unload to hostile or neutral land).
pub fn validate_combat_transport_path<'a>(
    state: &GameState<'a>,
    path: &[MoveAction<'a>],
    phase: TurnPhase,
) -> Result<(), LoadError> {
    if phase != TurnPhase::CombatMove {
        return Ok(());
    }
    let has_transport_steps = path
        .iter()
        .any(|step| matches!(step, MoveAction::Load { .. } | MoveAction::Unload(_)));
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
        return Err(LoadError::HostileUnloadRequired);
    }
    Ok(())
}

pub(crate) fn is_friendly_land(state: &GameState<'_>, territory: TerritoryDef<'_>) -> bool {
    territory.kind == TerritoryKind::Land
        && state
            .owner(territory.id)
            .is_some_and(|owner| owner.alliance == state.current_power().alliance)
}

fn is_land_territory(territory: TerritoryDef<'_>) -> bool {
    territory.kind == TerritoryKind::Land
}

fn is_land_adjacent(board: &BoardTopology, at: TerritoryDef<'_>, land: TerritoryDef<'_>) -> bool {
    board.neighbors(at.id).contains(&land.id)
}

fn require_move_loading(stack: &UnitStack<'_>) -> Result<(), LoadError> {
    if stack.unit.has_ability(UnitAbilityTag::MoveLoading) {
        Ok(())
    } else {
        Err(LoadError::NoMoveLoading {
            unit: stack.unit.id,
        })
    }
}

fn require_cargo_profile<'a>(
    stack: &'a UnitStack<'a>,
) -> Result<&'a crate::domain::api::openapi_gen::UnitAbilityCargo, LoadError> {
    cargo_profile(stack.unit.abilities).ok_or(LoadError::NonCarrierUnit {
        unit: stack.unit.id,
    })
}

pub fn validate_load_step<'a>(
    state: &GameState<'a>,
    board: &BoardTopology,
    at: TerritoryDef<'a>,
    carrier: &UnitStack<'a>,
    land_from: TerritoryDef<'a>,
    cargo: &UnitStack<'a>,
    _phase: TurnPhase,
) -> Result<(), LoadError> {
    require_move_loading(carrier)?;
    require_cargo_profile(carrier)?;
    if !is_land_territory(land_from) {
        return Err(LoadError::NotLandTerritory {
            territory: land_from.id,
        });
    }
    if !is_land_adjacent(board, at, land_from) {
        return Err(LoadError::LandNotAdjacent {
            at: at.id,
            land: land_from.id,
        });
    }
    if !is_friendly_land(state, land_from) {
        return Err(LoadError::LoadFromNonFriendlyLand {
            territory: land_from.id,
        });
    }
    if cargo.power.id != state.current_power().id {
        return Err(LoadError::ForeignCargo);
    }
    if cargo.moved {
        return Err(LoadError::UnitAlreadyMoved {
            unit: cargo.unit.id,
        });
    }
    let land_stacks = state.stacks_in(land_from.id);
    if !land_stacks
        .iter()
        .any(|existing| existing.same_identity(cargo))
    {
        return Err(LoadError::CargoNotPresent {
            territory: land_from.id,
            unit: cargo.unit.id,
        });
    }
    let profile = require_cargo_profile(carrier)?;
    let mut merged = carrier
        .abilities
        .cargo
        .as_ref()
        .ok_or(LoadError::NonCarrierUnit {
            unit: carrier.unit.id,
        })?
        .clone();
    merged.merge(cargo.clone());
    if !cargo_matches(profile, &merged) {
        return Err(LoadError::InvalidCargoComposition);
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
    let hold = carrier
        .abilities
        .cargo
        .as_mut()
        .ok_or(LoadError::NonCarrierUnit {
            unit: carrier.unit.id,
        })?;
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
) -> Result<(), LoadError> {
    require_move_loading(carrier)?;
    require_cargo_profile(carrier)?;
    if !is_land_territory(land_to) {
        return Err(LoadError::NotLandTerritory {
            territory: land_to.id,
        });
    }
    if !is_land_adjacent(board, at, land_to) {
        return Err(LoadError::LandNotAdjacent {
            at: at.id,
            land: land_to.id,
        });
    }
    let cargo = carrier
        .abilities
        .cargo
        .as_ref()
        .filter(|cargo| !cargo.is_empty())
        .ok_or(LoadError::EmptyCargo)?;
    for stack in cargo.iter() {
        if stack.power.id != state.current_power().id {
            return Err(LoadError::ForeignCargo);
        }
    }
    match phase {
        TurnPhase::CombatMove => {
            if is_friendly_land(state, land_to) {
                return Err(LoadError::UnloadToFriendlyInCombat {
                    territory: land_to.id,
                });
            }
        }
        TurnPhase::NoncombatMove => {
            if !is_friendly_land(state, land_to) {
                return Err(LoadError::UnloadToHostileInNoncombat {
                    territory: land_to.id,
                });
            }
        }
        _ => return Err(LoadError::InvalidLoadPhase),
    }
    Ok(())
}

pub fn apply_unload_step<'a>(
    state: &mut GameState<'a>,
    carrier: &mut UnitStack<'a>,
    land_to: TerritoryDef<'a>,
) -> Result<(), NextPhaseError> {
    let hold = carrier
        .abilities
        .cargo
        .as_mut()
        .ok_or(LoadError::EmptyCargo)?;
    if hold.is_empty() {
        return Err(LoadError::EmptyCargo.into());
    }
    let unloaded = std::mem::take(hold);
    for stack in unloaded.iter() {
        state.add_stack(land_to, stack.clone().with_moved(true))?;
    }
    Ok(())
}

/// Reserved for edition-specific load constraints.
pub fn validate_load_context() {}
