use std::fmt;

use crate::domain::api::convert::ConvertError;
use crate::domain::api::openapi_gen::{Territory, Unit};
use crate::domain::catalog::{Catalogs, TerritoryId, UnitId, territory_name, unit_name};

use super::combat::CombatError;
use super::mobilization::MobilizationError;
use super::movement::MovementError;
use super::purchase::PurchaseError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NextPhaseError {
    WrongPhase {
        expected: super::phase::TurnPhase,
        got: super::phase::TurnPhase,
    },
    DomainMismatch {
        unit: Unit,
        territory: Territory,
    },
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
    Combat(CombatError),
    Convert(ConvertError),
    /// Malformed or invalid wire payload at runtime (e.g. SBR target validation).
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

impl From<CombatError> for NextPhaseError {
    fn from(err: CombatError) -> Self {
        Self::Combat(err)
    }
}

impl From<ConvertError> for NextPhaseError {
    fn from(err: ConvertError) -> Self {
        Self::Convert(err)
    }
}

impl NextPhaseError {
    pub fn format_with_catalogs(&self, catalogs: &Catalogs) -> String {
        match self {
            Self::WrongPhase { expected, got } => format!("wrong phase action: expected {expected:?}, got {got:?}"),
            Self::DomainMismatch { unit, territory } => format!("unit `{}` cannot occupy territory `{}` due to domain mismatch", unit.name, territory.name()),
            Self::InsufficientUnits { territory, unit, need, have } => format!(
                "insufficient `{}` in `{}`: need {need}, have {have}",
                unit_name(catalogs, *unit),
                territory_name(catalogs, *territory)
            ),
            Self::MovementError(err) => err.format_with_catalogs(catalogs),
            Self::Mobilization(err) => err.format_with_catalogs(catalogs),
            Self::Purchase(err) => err.format_with_catalogs(catalogs),
            Self::UnitCountOverflow => "unit stack count overflow".to_string(),
            Self::Combat(err) => err.format_with_catalogs(catalogs),
            Self::Convert(err) => err.format_with_catalogs(catalogs),
            Self::InvalidWire(message) => format!("invalid wire action: {message}"),
        }
    }
}

impl fmt::Display for NextPhaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongPhase { expected, got } => {
                write!(f, "wrong phase action: expected {expected:?}, got {got:?}")
            }
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::InsufficientUnits { territory, unit, need, have } => write!(f, "insufficient `{unit}` in `{territory}`: need {need}, have {have}"),
            Self::MovementError(err) => err.fmt(f),
            Self::Mobilization(err) => err.fmt(f),
            Self::Purchase(err) => err.fmt(f),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
            Self::Combat(err) => err.fmt(f),
            Self::Convert(err) => err.fmt(f),
            Self::InvalidWire(message) => write!(f, "invalid wire action: {message}"),
        }
    }
}

impl std::error::Error for NextPhaseError {}
