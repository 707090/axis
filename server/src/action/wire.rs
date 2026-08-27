//! OpenAPI wire payloads → catalog ID DTOs used at the resolve boundary.

use crate::dto::stack::{
    AircraftStackIds, CarrierStackIds, GenericStackIds, PlacedUnitStacksIds, UnitMoveIds,
    UnitMovementIds, UnitStackIds, UnitStacksIds,
};
use crate::ids::{PowerId, TerritoryId, UnitId};
use crate::openapi_gen;

use super::error::NextPhaseError;

fn territory_id(value: openapi_gen::TerritoryId) -> TerritoryId {
    TerritoryId::new(value)
}

fn unit_id(value: openapi_gen::UnitId) -> UnitId {
    UnitId::new(value)
}

fn power_id(value: openapi_gen::PowerId) -> PowerId {
    PowerId::new(value)
}

fn generic_stack_ids(stack: &openapi_gen::GenericStack) -> GenericStackIds {
    GenericStackIds {
        power: power_id(stack.power),
        unit: unit_id(stack.unit),
        count: stack.count,
        moved: stack.moved.unwrap_or(false),
    }
}

pub fn unit_stack_ids(stack: &openapi_gen::UnitStack) -> Result<UnitStackIds, NextPhaseError> {
    Ok(match stack {
        openapi_gen::UnitStack::UnitStackGeneric(stack) => UnitStackIds::Generic(GenericStackIds {
            power: power_id(stack.power),
            unit: unit_id(stack.unit),
            count: stack.count,
            moved: stack.moved.unwrap_or(false),
        }),
        openapi_gen::UnitStack::UnitStackCarrier(stack) => UnitStackIds::Carrier(CarrierStackIds {
            power: power_id(stack.power),
            unit: unit_id(stack.unit),
            cargo: unit_stacks_ids(&stack.cargo)?,
            moved: stack.moved.unwrap_or(false),
        }),
        openapi_gen::UnitStack::UnitStackAircraft(stack) => {
            UnitStackIds::Aircraft(AircraftStackIds {
                stack: generic_stack_ids(&stack.stack),
                fuel: stack.fuel,
            })
        }
    })
}

pub fn unit_stacks_ids(stacks: &openapi_gen::UnitStacks) -> Result<UnitStacksIds, NextPhaseError> {
    let mut out = Vec::with_capacity(stacks.len());
    for stack in stacks {
        out.push(unit_stack_ids(stack)?);
    }
    Ok(UnitStacksIds::from_vec(out))
}

pub fn unit_move_ids(mv: &openapi_gen::UnitMove) -> UnitMoveIds {
    UnitMoveIds {
        path: mv.path.iter().copied().map(territory_id).collect(),
        unit: unit_id(mv.unit),
        count: mv.count,
    }
}

pub fn unit_movement_ids(movement: &openapi_gen::UnitMovement) -> UnitMovementIds {
    UnitMovementIds {
        moves: movement.moves.iter().map(unit_move_ids).collect(),
    }
}

pub fn combat_move_ids(action: &openapi_gen::PhaseActionCombatMove) -> UnitMovementIds {
    unit_movement_ids(&openapi_gen::UnitMovement {
        moves: action.moves.clone(),
    })
}

pub fn noncombat_move_ids(action: &openapi_gen::PhaseActionNoncombatMove) -> UnitMovementIds {
    unit_movement_ids(&openapi_gen::UnitMovement {
        moves: action.moves.clone(),
    })
}

pub fn placed_stacks_ids(
    action: &openapi_gen::PhaseActionMobilization,
) -> Result<PlacedUnitStacksIds, NextPhaseError> {
    let mut placements = PlacedUnitStacksIds::new();
    for (key, stacks) in &action.placements.additional_properties {
        let territory = key.parse::<u16>().map_err(|_| {
            NextPhaseError::InvalidWire(format!(
                "invalid territory id key `{key}` in mobilization placements"
            ))
        })?;
        placements.insert(territory_id(territory), unit_stacks_ids(stacks)?);
    }
    Ok(placements)
}
