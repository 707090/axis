use std::fmt;

use crate::action::MovementError;
use crate::domain::catalog::{Catalogs, PowerId, StructureId, TerritoryId, UnitId, power_name, structure_name, territory_name, unit_name};
use crate::domain::ruleset::ValidateError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
    GameStateBoardSubmerged,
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
            Self::GameStateBoardSubmerged => write!(f, "game state board.submerged"),
            Self::GameStateStructures => write!(f, "game state structures"),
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

    pub(crate) fn from_movement_wire(catalogs: &Catalogs, err: MovementError) -> Self {
        match err {
            MovementError::NonCarrierUnit { unit } => Self::NonCarrierLoadUnload { unit },
            MovementError::InvalidPath => Self::InvalidWire("invalid movement path".to_string()),
            other => Self::InvalidWire(format!("invalid unit move: {}", other.format_with_catalogs(catalogs))),
        }
    }
}

impl ConvertError {
    pub fn format_with_catalogs(&self, catalogs: &Catalogs) -> String {
        match self {
            Self::UnknownPower(id) => format!("unknown power `{}`", power_name(catalogs, *id)),
            Self::UnknownUnit(id) => format!("unknown unit type `{}`", unit_name(catalogs, *id)),
            Self::UnknownTerritory(id) => format!("unknown territory `{}`", territory_name(catalogs, *id)),
            Self::UnknownStructure(id) => format!("unknown structure `{}`", structure_name(catalogs, *id)),
            Self::InvalidStructureRepairKey(key) => format!("invalid structure repair key `{key}`"),
            Self::EmptyMovementPath => "movement path must include at least one action".to_string(),
            Self::MovementPathTooLong => "movement path is too long".to_string(),
            Self::InvalidTerritoryKey { key, context } => format!("invalid territory id key `{key}` in {context}"),
            Self::HistoryLenOverflow => "history_len exceeds u64".to_string(),
            Self::NonCarrierLoadUnload { unit } => format!("unit `{}` is not a cargo carrier", unit_name(catalogs, *unit)),
            Self::InvalidWire(message) => format!("invalid wire action: {message}"),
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
