use std::fmt;

use crate::domain::api::openapi_gen::{Territory, Unit};
use crate::domain::catalog::{PowerId, TerritoryId, UnitId};

use super::mobilization::MobilizationError;
use super::movement::MovementError;
use super::phase::BattleKind;
use super::purchase::PurchaseError;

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
    UnknownTerritory(TerritoryId),
    DomainMismatch {
        unit: Unit,
        territory: Territory,
    },
    UnownedPlacement(TerritoryId),
    InvalidStructurePlacement {
        territory: TerritoryId,
        reason: String,
    },
    UnknownStructure(crate::domain::catalog::StructureId),
    InsufficientUnits {
        territory: TerritoryId,
        unit: UnitId,
        need: u16,
        have: u16,
    },
    MovementError(MovementError),
    Mobilization(MobilizationError),
    Purchase(PurchaseError),
    UnitCountOverflow,
    NotContested(TerritoryId),
    AmphibiousMustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
    },
    SbrMustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
    },
    UnknownPower(PowerId),
    NoActiveBattle,
    BadCasualties,
    /// A transport was chosen as a casualty while other warships could still absorb hits.
    TransportBeforeWarship,
    InvalidSubmerge,
    InvalidRetreat(TerritoryId),
    /// Malformed OpenAPI wire payload (e.g. non-numeric mobilization territory key).
    InvalidWire(String),
}

impl From<MovementError> for NextPhaseError {
    fn from(err: MovementError) -> Self {
        match err {
            MovementError::InsufficientUnits { territory, unit, need, have } => Self::InsufficientUnits { territory, unit, need, have },
            other => Self::MovementError(other),
        }
    }
}

impl From<MobilizationError> for NextPhaseError {
    fn from(err: MobilizationError) -> Self {
        Self::Mobilization(err)
    }
}

impl From<PurchaseError> for NextPhaseError {
    fn from(err: PurchaseError) -> Self {
        Self::Purchase(err)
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
                write!(f, "cost overflow for unit `{0}`: {count}. Total cost for units is too high", unit.name)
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
            Self::InvalidStructurePlacement { territory, reason } => {
                write!(f, "invalid structure placement in `{territory}`: {reason}")
            }
            Self::UnknownStructure(id) => write!(f, "unknown structure `{id}`"),
            Self::InsufficientUnits { territory, unit, need, have } => write!(f, "insufficient `{unit}` in `{territory}`: need {need}, have {have}"),
            Self::MovementError(err) => err.fmt(f),
            Self::Mobilization(err) => err.fmt(f),
            Self::Purchase(err) => err.fmt(f),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
            Self::NotContested(territory) => {
                write!(f, "territory `{territory}` is not a pending battle")
            }
            Self::AmphibiousMustResolveFirst { territory, kind } => {
                write!(f, "cannot resolve {kind:?} battle in `{territory}` while amphibious assaults remain")
            }
            Self::SbrMustResolveFirst { territory, kind } => write!(f, "cannot resolve {kind:?} battle in `{territory}` while strategic bombing raids remain"),
            Self::UnknownPower(id) => write!(f, "unknown power `{id}`"),
            Self::NoActiveBattle => write!(f, "no active battle"),
            Self::BadCasualties => write!(f, "invalid casualty selection"),
            Self::TransportBeforeWarship => write!(f, "transports must be taken as casualties after all other warships"),
            Self::InvalidSubmerge => write!(f, "invalid submerge selection"),
            Self::InvalidRetreat(territory) => {
                write!(f, "invalid retreat destination `{territory}`")
            }
            Self::InvalidWire(message) => write!(f, "invalid wire action: {message}"),
        }
    }
}

impl std::error::Error for NextPhaseError {}

pub(crate) fn resolve_catalog_err(err: crate::domain::ruleset::ValidateError) -> NextPhaseError {
    match err {
        crate::domain::ruleset::ValidateError::UnknownPower(id) => NextPhaseError::UnknownPower(id),
        crate::domain::ruleset::ValidateError::UnknownUnit(id) => NextPhaseError::UnknownUnit(id),
        crate::domain::ruleset::ValidateError::UnknownTerritory(id) => NextPhaseError::UnknownTerritory(id),
        crate::domain::ruleset::ValidateError::UnknownStructure(id) => NextPhaseError::UnknownStructure(id),
        crate::domain::ruleset::ValidateError::InvalidStructureRepairKey(key) => NextPhaseError::InvalidWire(format!("invalid structure repair key `{key}`")),
        other => unreachable!("unexpected catalog lookup error: {other}"),
    }
}
