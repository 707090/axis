use std::fmt;

use crate::action::MovementError;
use crate::domain::api::openapi_gen::{
    ConvertError as ApiConvertError, ConvertErrorEmptyMovementPath, ConvertErrorInvalidStructureRepairKey, ConvertErrorInvalidTerritoryKey,
    ConvertErrorInvalidWire, ConvertErrorMovementPathTooLong, ConvertErrorNonCarrierLoadUnload, ConvertErrorUnknownPower, ConvertErrorUnknownStructure,
    ConvertErrorUnknownTerritory, ConvertErrorUnknownUnit, TerritoryKeyContext as ApiTerritoryKeyContext,
};
use crate::domain::catalog::{CatalogStrings, PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::ruleset::ValidateError;

#[derive(Clone, Copy, Debug, Eq, PartialEq, o2o::o2o)]
#[map(ApiTerritoryKeyContext)]
pub enum TerritoryKeyContext {
    UnitSetup,
    StructureSetup,
    UnitStackPlacements,
    StructureMobilizationPlacements,
    TurnHistoryControl,
    TurnHistoryAttackSources,
    GameStateControl,
    GameStateBoardDefault,
    GameStateBoardAirspace,
    GameStateBoardBeaches,
    GameStateBoardRetreated,
    GameStateStructures,
}

impl fmt::Display for TerritoryKeyContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnitSetup => write!(f, "unit setup"),
            Self::StructureSetup => write!(f, "structure setup"),
            Self::UnitStackPlacements => write!(f, "unit stack placements"),
            Self::StructureMobilizationPlacements => write!(f, "structure mobilization placements"),
            Self::TurnHistoryControl => write!(f, "turn history control_at_turn_start"),
            Self::TurnHistoryAttackSources => write!(f, "turn history combat_attack_sources"),
            Self::GameStateControl => write!(f, "game state control"),
            Self::GameStateBoardDefault => write!(f, "game state board.default"),
            Self::GameStateBoardAirspace => write!(f, "game state board.structure_airspace"),
            Self::GameStateBoardBeaches => write!(f, "game state board.beaches"),
            Self::GameStateBoardRetreated => write!(f, "game state board.retreated"),
            Self::GameStateStructures => write!(f, "game state structures"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, o2o::o2o)]
#[from_owned(ApiConvertError)]
#[owned_into(ApiConvertError)]
pub enum ConvertError {
    #[pattern(ApiConvertError::ConvertErrorUnknownPower(ConvertErrorUnknownPower { power }))]
    #[into(ApiConvertError::ConvertErrorUnknownPower(ConvertErrorUnknownPower { power: f0.get() }))]
    UnknownPower(#[from(PowerId::new(power))] PowerId),
    #[pattern(ApiConvertError::ConvertErrorUnknownUnit(ConvertErrorUnknownUnit { unit }))]
    #[into(ApiConvertError::ConvertErrorUnknownUnit(ConvertErrorUnknownUnit { unit: f0.get() }))]
    UnknownUnit(#[from(UnitId::new(unit))] UnitId),
    #[pattern(ApiConvertError::ConvertErrorUnknownTerritory(ConvertErrorUnknownTerritory { territory }))]
    #[into(ApiConvertError::ConvertErrorUnknownTerritory(ConvertErrorUnknownTerritory { territory: f0.get() }))]
    UnknownTerritory(#[from(TerritoryId::new(territory))] TerritoryId),
    #[pattern(ApiConvertError::ConvertErrorUnknownStructure(ConvertErrorUnknownStructure { structure }))]
    #[into(ApiConvertError::ConvertErrorUnknownStructure(ConvertErrorUnknownStructure { structure: f0.get() }))]
    UnknownStructure(#[from(StructureId::new(structure))] StructureId),
    #[pattern(ApiConvertError::ConvertErrorInvalidStructureRepairKey(ConvertErrorInvalidStructureRepairKey { key }))]
    #[into(ApiConvertError::ConvertErrorInvalidStructureRepairKey(ConvertErrorInvalidStructureRepairKey { key: f0 }))]
    InvalidStructureRepairKey(#[from(key)] String),
    #[pattern(ApiConvertError::ConvertErrorEmptyMovementPath(ConvertErrorEmptyMovementPath {}))]
    #[into(ApiConvertError::ConvertErrorEmptyMovementPath(ConvertErrorEmptyMovementPath {}))]
    EmptyMovementPath,
    #[pattern(ApiConvertError::ConvertErrorMovementPathTooLong(ConvertErrorMovementPathTooLong {}))]
    #[into(ApiConvertError::ConvertErrorMovementPathTooLong(ConvertErrorMovementPathTooLong {}))]
    MovementPathTooLong,
    #[pattern(ApiConvertError::ConvertErrorInvalidTerritoryKey(ConvertErrorInvalidTerritoryKey { key, context }))]
    #[into(ApiConvertError::ConvertErrorInvalidTerritoryKey(ConvertErrorInvalidTerritoryKey { key, context: context.into() }))]
    InvalidTerritoryKey {
        key: String,
        #[from(context.into())]
        context: TerritoryKeyContext,
    },
    #[pattern(ApiConvertError::ConvertErrorNonCarrierLoadUnload(ConvertErrorNonCarrierLoadUnload { unit }))]
    #[into(ApiConvertError::ConvertErrorNonCarrierLoadUnload(ConvertErrorNonCarrierLoadUnload { unit: unit.get() }))]
    NonCarrierLoadUnload {
        #[from(UnitId::new(unit))]
        unit: UnitId,
    },
    #[pattern(ApiConvertError::ConvertErrorInvalidWire(ConvertErrorInvalidWire { message }))]
    #[into(ApiConvertError::ConvertErrorInvalidWire(ConvertErrorInvalidWire { message: f0 }))]
    InvalidWire(#[from(message)] String),
}

impl ConvertError {
    pub(crate) fn from_validate(err: ValidateError) -> Self {
        match err {
            ValidateError::UnknownPower(id) => Self::UnknownPower(id),
            ValidateError::UnknownUnit(id) => Self::UnknownUnit(id),
            ValidateError::UnknownTerritory(id) => Self::UnknownTerritory(id),
            ValidateError::UnknownStructure(id) => Self::UnknownStructure(id),
            ValidateError::InvalidStructureRepairKey(key) => Self::InvalidStructureRepairKey(key),
            other => unreachable!("unexpected catalog lookup error at wire boundary: {other}"),
        }
    }

    pub(crate) fn from_movement_wire(err: MovementError) -> Self {
        match err {
            MovementError::NonCarrierUnit { unit } => Self::NonCarrierLoadUnload { unit },
            MovementError::InvalidPath => Self::InvalidWire("invalid movement path".to_string()),
            other => Self::InvalidWire(format!("invalid unit move: {other}")),
        }
    }
}

impl ConvertError {
    pub fn format_with_strings(&self, strings: &CatalogStrings) -> String {
        match self {
            Self::NonCarrierLoadUnload { unit } => {
                format!("unit `{}` is not a cargo carrier", strings.unit_name(*unit))
            }
            other => other.to_string(),
        }
    }
}

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPower(id) => write!(f, "unknown power `{id}`"),
            Self::UnknownUnit(id) => write!(f, "unknown unit type `{id}`"),
            Self::UnknownTerritory(id) => write!(f, "unknown territory `{id}`"),
            Self::UnknownStructure(id) => write!(f, "unknown structure `{id}`"),
            Self::InvalidStructureRepairKey(key) => write!(f, "invalid structure repair key `{key}`"),
            Self::EmptyMovementPath => write!(f, "movement path must include at least one action"),
            Self::MovementPathTooLong => write!(f, "movement path is too long"),
            Self::InvalidTerritoryKey { key, context } => write!(f, "invalid territory id key `{key}` in {context}"),
            Self::NonCarrierLoadUnload { unit } => write!(f, "unit `{unit}` is not a cargo carrier"),
            Self::InvalidWire(message) => write!(f, "invalid wire action: {message}"),
        }
    }
}

impl std::error::Error for ConvertError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_error_wire_round_trips_through_every_variant() {
        let cases = [
            ConvertError::UnknownPower(PowerId::new(0)),
            ConvertError::UnknownUnit(UnitId::new(0)),
            ConvertError::UnknownTerritory(TerritoryId::new(1)),
            ConvertError::UnknownStructure(StructureId::new(0)),
            ConvertError::InvalidStructureRepairKey("bad".to_string()),
            ConvertError::EmptyMovementPath,
            ConvertError::MovementPathTooLong,
            ConvertError::InvalidTerritoryKey {
                key: "bad".to_string(),
                context: TerritoryKeyContext::UnitSetup,
            },
            ConvertError::NonCarrierLoadUnload { unit: UnitId::new(0) },
            ConvertError::InvalidWire("bad".to_string()),
        ];
        for case in cases {
            let wire: ApiConvertError = case.clone().into();
            let json = serde_json::to_string(&wire).unwrap();
            let wire: ApiConvertError = serde_json::from_str(&json).unwrap();
            assert_eq!(ConvertError::from(wire), case);
        }
    }
}
