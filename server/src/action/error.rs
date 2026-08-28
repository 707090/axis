use std::fmt;

use crate::api_convert::wire_stack_unit;
use crate::catalog::{PowerId, TerritoryId, UnitId};
use crate::dto::stack::UnitMoveIds;
use crate::territory::Territory;
use crate::unit::Unit;

use super::phase::BattleKind;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MovementError {
    DomainMismatch {
        unit: Unit,
        territory: Territory,
    },
    InvalidPath,
    NotAdjacent {
        from: TerritoryId,
        to: TerritoryId,
    },
    NotAllyControlled(TerritoryId),
    HostileSurfaceWarships(TerritoryId),
    InvalidCombatDestination(TerritoryId),
    ExceedsMovement {
        unit_move: UnitMoveIds,
        movement_limit: u16,
    },
    NonGenericStack,
    AlreadyMoved {
        territory: TerritoryId,
        unit: UnitId,
    },
}

impl fmt::Display for MovementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::InvalidPath => write!(f, "invalid movement path"),
            Self::NotAdjacent { from, to } => {
                write!(f, "territories `{from}` and `{to}` are not adjacent")
            }
            Self::NotAllyControlled(territory) => {
                write!(f, "territory `{territory}` is not controlled by an ally")
            }
            Self::HostileSurfaceWarships(territory) => write!(
                f,
                "territory `{territory}` contains hostile surface warships"
            ),
            Self::InvalidCombatDestination(territory) => write!(
                f,
                "territory `{territory}` is not a valid combat move destination"
            ),
            Self::ExceedsMovement {
                unit_move,
                movement_limit,
            } => write!(
                f,
                "unit `{0}` path has {1} hops but movement limit is {movement_limit}",
                wire_stack_unit(&unit_move.stack),
                unit_move.path.len() - 1
            ),
            Self::NonGenericStack => {
                write!(f, "only generic stacks can move in this phase")
            }
            Self::AlreadyMoved { territory, unit } => {
                write!(
                    f,
                    "unit `{unit}` in `{territory}` has already moved this turn"
                )
            }
        }
    }
}

impl std::error::Error for MovementError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NextPhaseError {
    WrongPhase {
        expected: super::phase::TurnPhase,
        got: super::phase::TurnPhase,
    },
    UnknownUnit(UnitId),
    CostOverflow {
        unit: Unit,
        count: u16,
    },
    InsufficientIpc {
        need: u16,
        have: u16,
    },
    UnknownTerritory(TerritoryId),
    DomainMismatch {
        unit: Unit,
        territory: Territory,
    },
    UnownedPlacement(TerritoryId),
    /// Stacks must belong to the active power.
    ForeignPlacement,
    /// Carrier stacks must have empty cargo.
    NonEmptyCargo,
    PurchaseMismatch,
    InsufficientUnits {
        territory: TerritoryId,
        unit: UnitId,
        need: u16,
        have: u16,
    },
    MovementError(MovementError),
    UnitCountOverflow,
    NotContested(TerritoryId),
    AmphibiousMustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
    },
    UnknownPower(PowerId),
    NoActiveBattle,
    BadCasualties,
    InvalidSubmerge,
    InvalidRetreat(TerritoryId),
    /// Malformed OpenAPI wire payload (e.g. non-numeric mobilization territory key).
    InvalidWire(String),
}

impl From<MovementError> for NextPhaseError {
    fn from(err: MovementError) -> Self {
        Self::MovementError(err)
    }
}

impl fmt::Display for NextPhaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongPhase { expected, got } => {
                write!(f, "wrong phase action: expected {expected:?}, got {got:?}")
            }
            Self::UnknownUnit(id) => write!(f, "unknown unit type `{id}`"),
            Self::CostOverflow { unit, count } => {
                write!(
                    f,
                    "cost overflow for unit `{0}`: {count}. Total cost for units is too high",
                    unit.name
                )
            }
            Self::InsufficientIpc { need, have } => {
                write!(f, "insufficient IPC: need {need}, have {have}")
            }
            Self::UnknownTerritory(id) => write!(f, "unknown territory `{id}`"),
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::UnownedPlacement(id) => {
                write!(f, "cannot place on unowned or foreign territory `{id}`")
            }
            Self::ForeignPlacement => {
                write!(f, "stacks must belong to the active power")
            }
            Self::NonEmptyCargo => {
                write!(f, "carrier stacks must have empty cargo")
            }
            Self::PurchaseMismatch => {
                write!(f, "placements do not match pending purchases")
            }
            Self::InsufficientUnits {
                territory,
                unit,
                need,
                have,
            } => write!(
                f,
                "insufficient `{unit}` in `{territory}`: need {need}, have {have}"
            ),
            Self::MovementError(err) => err.fmt(f),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
            Self::NotContested(territory) => {
                write!(f, "territory `{territory}` is not a pending battle")
            }
            Self::AmphibiousMustResolveFirst { territory, kind } => write!(
                f,
                "cannot resolve {kind:?} battle in `{territory}` while amphibious assaults remain"
            ),
            Self::UnknownPower(id) => write!(f, "unknown power `{id}`"),
            Self::NoActiveBattle => write!(f, "no active battle"),
            Self::BadCasualties => write!(f, "invalid casualty selection"),
            Self::InvalidSubmerge => write!(f, "invalid submerge selection"),
            Self::InvalidRetreat(territory) => {
                write!(f, "invalid retreat destination `{territory}`")
            }
            Self::InvalidWire(message) => write!(f, "invalid wire action: {message}"),
        }
    }
}

impl std::error::Error for NextPhaseError {}

pub(crate) fn resolve_catalog_err(err: crate::ruleset::ValidateError) -> NextPhaseError {
    match err {
        crate::ruleset::ValidateError::UnknownPower(id) => NextPhaseError::UnknownPower(id),
        crate::ruleset::ValidateError::UnknownUnit(id) => NextPhaseError::UnknownUnit(id),
        crate::ruleset::ValidateError::UnknownTerritory(id) => NextPhaseError::UnknownTerritory(id),
        other => unreachable!("unexpected catalog lookup error: {other}"),
    }
}
