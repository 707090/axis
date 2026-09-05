use std::fmt;

use crate::domain::api::openapi_gen::{Territory, Unit};
use crate::domain::catalog::{Catalogs, TerritoryId, territory_name};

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
    DomainMismatch { unit: Unit, territory: Territory },
    NoSeaLanding { territory: TerritoryId, unit: Unit },
    UnitCountOverflow,
}

impl MobilizationError {
    pub fn format_with_catalogs(&self, catalogs: &Catalogs) -> String {
        match self {
            Self::NoMobilizeStructure(territory) => format!(
                "territory `{}` has no industrial complex for mobilization",
                territory_name(catalogs, *territory)
            ),
            Self::ExceedsMobilizeCapacity { territory, count, cap } => format!(
                "mobilization in `{}` places {count} units but cap is {cap}",
                territory_name(catalogs, *territory)
            ),
            Self::InvalidMobilizeDestination { factory, destination } => format!(
                "cannot mobilize from `{}` into `{}`",
                territory_name(catalogs, *factory),
                territory_name(catalogs, *destination)
            ),
            Self::PurchaseMismatch => "placements do not match pending purchases".to_string(),
            Self::StructurePurchaseMismatch => "structure placements do not match pending structure purchases".to_string(),
            Self::InvalidStructurePlacement { territory, reason } => {
                format!("invalid structure placement in `{}`: {reason}", territory_name(catalogs, *territory))
            }
            Self::UnownedPlacement(territory) => {
                format!("cannot place on unowned or foreign territory `{}`", territory_name(catalogs, *territory))
            }
            Self::NotControlledSinceTurnStart(territory) => {
                format!(
                    "territory `{}` was not controlled by the active power since turn start",
                    territory_name(catalogs, *territory)
                )
            }
            Self::DomainMismatch { unit, territory } => format!("unit `{}` cannot occupy territory `{}` due to domain mismatch", unit.name, territory.name()),
            Self::NoSeaLanding { territory, unit } => format!(
                "cannot mobilize `{}` into sea zone `{}` without carrier deck space",
                unit.name,
                territory_name(catalogs, *territory)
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
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::NoSeaLanding { territory, unit } => {
                write!(f, "cannot mobilize `{0}` into sea zone `{territory}` without carrier deck space", unit.name)
            }
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
        }
    }
}

impl std::error::Error for MobilizationError {}
