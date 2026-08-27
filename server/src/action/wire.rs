//! OpenAPI wire payloads → catalog ID DTOs used at the resolve boundary.

use crate::api_convert;
use crate::dto::stack::{
    PlacedUnitStacksIds, UnitMoveIds, UnitMovementIds, UnitStackIds, UnitStacksIds,
};
use crate::openapi_gen;

use super::error::NextPhaseError;

pub fn unit_stack_ids(stack: &openapi_gen::UnitStack) -> Result<UnitStackIds, NextPhaseError> {
    Ok(api_convert::unit_stack_from_openapi(stack))
}

pub fn unit_stacks_ids(stacks: &openapi_gen::UnitStacks) -> Result<UnitStacksIds, NextPhaseError> {
    Ok(api_convert::unit_stacks_from_openapi(stacks))
}

pub fn unit_move_ids(mv: &openapi_gen::UnitMove) -> UnitMoveIds {
    api_convert::unit_move_from_openapi(mv)
}

pub fn unit_movement_ids(movement: &openapi_gen::UnitMovement) -> UnitMovementIds {
    api_convert::unit_movement_from_openapi(movement)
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
    api_convert::placed_stacks_from_openapi(&action.placements)
        .map_err(|err| NextPhaseError::InvalidWire(err.to_string()))
}
