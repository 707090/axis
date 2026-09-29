use std::fmt;

use crate::domain::catalog::{CatalogStrings, TerritoryId, UnitId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MobilizationError {
    NoMobilizeStructure(TerritoryId),
    ExceedsMobilizeCapacity { territory: TerritoryId, count: u16, cap: u16 },
    InvalidMobilizeDestination { factory: TerritoryId, destination: TerritoryId },
    PurchaseMismatch,
    StructurePurchaseMismatch,
    InvalidStructurePlacement { territory: TerritoryId, reason: String },
    UnownedPlacement(TerritoryId),
    NotControlledSinceTurnStart(TerritoryId),
    DomainMismatch { unit: UnitId, territory: TerritoryId },
    NoSeaLanding { territory: TerritoryId, unit: UnitId },
    UnitCountOverflow,
}

impl MobilizationError {
    pub fn format_with_strings(&self, strings: &CatalogStrings) -> String {
        match self {
            Self::NoMobilizeStructure(territory) => format!("territory `{}` has no industrial complex for mobilization", strings.territory_name(*territory)),
            Self::ExceedsMobilizeCapacity { territory, count, cap } => {
                format!("mobilization in `{}` places {count} units but cap is {cap}", strings.territory_name(*territory))
            }
            Self::InvalidMobilizeDestination { factory, destination } => format!(
                "cannot mobilize from `{}` into `{}`",
                strings.territory_name(*factory),
                strings.territory_name(*destination)
            ),
            Self::PurchaseMismatch => "placements do not match pending purchases".to_string(),
            Self::StructurePurchaseMismatch => "structure placements do not match pending structure purchases".to_string(),
            Self::InvalidStructurePlacement { territory, reason } => {
                format!("invalid structure placement in `{}`: {reason}", strings.territory_name(*territory))
            }
            Self::UnownedPlacement(territory) => {
                format!("cannot place on unowned or foreign territory `{}`", strings.territory_name(*territory))
            }
            Self::NotControlledSinceTurnStart(territory) => {
                format!(
                    "territory `{}` was not controlled by the active power since turn start",
                    strings.territory_name(*territory)
                )
            }
            Self::DomainMismatch { unit, territory } => format!(
                "unit `{}` cannot occupy territory `{}` due to domain mismatch",
                strings.unit_name(*unit),
                strings.territory_name(*territory)
            ),
            Self::NoSeaLanding { territory, unit } => format!(
                "cannot mobilize `{}` into sea zone `{}` without carrier deck space",
                strings.unit_name(*unit),
                strings.territory_name(*territory)
            ),
            Self::UnitCountOverflow => "unit stack count overflow".to_string(),
        }
    }
}

impl fmt::Display for MobilizationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMobilizeStructure(territory) => write!(f, "territory `{territory}` has no industrial complex for mobilization"),
            Self::ExceedsMobilizeCapacity { territory, count, cap } => write!(f, "mobilization in `{territory}` places {count} units but cap is {cap}"),
            Self::InvalidMobilizeDestination { factory, destination } => {
                write!(f, "cannot mobilize from `{factory}` into `{destination}`")
            }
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
            Self::NotControlledSinceTurnStart(territory) => {
                write!(f, "territory `{territory}` was not controlled by the active power since turn start")
            }
            Self::DomainMismatch { unit, territory } => {
                write!(f, "unit `{unit}` cannot occupy territory `{territory}` due to domain mismatch")
            }
            Self::NoSeaLanding { territory, unit } => {
                write!(f, "cannot mobilize `{unit}` into sea zone `{territory}` without carrier deck space")
            }
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
        }
    }
}

impl std::error::Error for MobilizationError {}
