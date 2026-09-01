use std::fmt;

use crate::domain::api::openapi_gen::{Territory, Unit};
use crate::domain::catalog::TerritoryId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MobilizationError {
    NoMobilizeStructure(TerritoryId),
    ExceedsMobilizeCapacity { territory: TerritoryId, count: u16, cap: u16 },
    PurchaseMismatch,
    StructurePurchaseMismatch,
    InvalidStructurePlacement { territory: TerritoryId, reason: String },
    UnownedPlacement(TerritoryId),
    DomainMismatch { unit: Unit, territory: Territory },
    UnitCountOverflow,
}

impl fmt::Display for MobilizationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMobilizeStructure(territory) => write!(f, "territory `{territory}` has no industrial complex for mobilization"),
            Self::ExceedsMobilizeCapacity { territory, count, cap } => write!(f, "mobilization in `{territory}` places {count} units but cap is {cap}"),
            Self::PurchaseMismatch => {
                write!(f, "placements do not match pending purchases")
            }
            Self::StructurePurchaseMismatch => write!(f, "structure placements do not match pending structure purchases"),
            Self::InvalidStructurePlacement { territory, reason } => {
                write!(f, "invalid structure placement in `{territory}`: {reason}")
            }
            Self::UnownedPlacement(territory) => {
                write!(f, "cannot place on unowned or foreign territory `{territory}`")
            }
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
        }
    }
}

impl std::error::Error for MobilizationError {}
