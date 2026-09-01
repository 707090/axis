use std::fmt;

use crate::action::MovementError;
use crate::domain::catalog::{PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::ruleset::ValidateError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerritoryKeyContext {
    UnitSetup,
    StructureSetup,
    UnitStackPlacements,
    StructureMobilizationPlacements,
}

impl fmt::Display for TerritoryKeyContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnitSetup => write!(f, "unit setup"),
            Self::StructureSetup => write!(f, "structure setup"),
            Self::UnitStackPlacements => write!(f, "unit stack placements"),
            Self::StructureMobilizationPlacements => write!(f, "structure mobilization placements"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConvertError {
    UnknownPower(PowerId),
    UnknownUnit(UnitId),
    UnknownTerritory(TerritoryId),
    UnknownStructure(StructureId),
    InvalidStructureRepairKey(String),
    EmptyMovementPath,
    MovementPathTooLong,
    InvalidTerritoryKey { key: String, context: TerritoryKeyContext },
    HistoryLenOverflow,
    NonCarrierLoadUnload { unit: UnitId },
    InvalidWire(String),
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
            Self::HistoryLenOverflow => write!(f, "history_len exceeds u64"),
            Self::NonCarrierLoadUnload { unit } => write!(f, "unit `{unit}` is not a cargo carrier"),
            Self::InvalidWire(message) => write!(f, "invalid wire action: {message}"),
        }
    }
}

impl std::error::Error for ConvertError {}
