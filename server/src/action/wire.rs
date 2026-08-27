//! OpenAPI wire payloads → catalog ID DTOs at the resolve boundary.

use crate::api_convert;
use crate::dto::stack::PlacedUnitStacksIds;
use crate::openapi_gen;

use super::error::NextPhaseError;

pub fn placed_stacks_ids(
    action: &openapi_gen::PhaseActionMobilization,
) -> Result<PlacedUnitStacksIds, NextPhaseError> {
    api_convert::placed_stacks_from_openapi(&action.placements)
        .map_err(|err| NextPhaseError::InvalidWire(err.to_string()))
}
