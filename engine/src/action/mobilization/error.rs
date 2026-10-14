use std::fmt;

use crate::domain::api::openapi_gen::{
    MobilizationError as ApiMobilizationError, MobilizationErrorDomainMismatch, MobilizationErrorExceedsMobilizeCapacity,
    MobilizationErrorInvalidMobilizeDestination, MobilizationErrorInvalidStructurePlacement, MobilizationErrorNoMobilizeStructure,
    MobilizationErrorNoSeaLanding, MobilizationErrorNotControlledSinceTurnStart, MobilizationErrorPurchaseMismatch, MobilizationErrorStructurePurchaseMismatch,
    MobilizationErrorUnitCountOverflow, MobilizationErrorUnownedPlacement,
};
use crate::domain::catalog::{CatalogStrings, TerritoryId, UnitId};

#[derive(Clone, Debug, Eq, PartialEq, o2o::o2o)]
#[from_owned(ApiMobilizationError)]
#[owned_into(ApiMobilizationError)]
pub enum MobilizationError {
    #[pattern(ApiMobilizationError::MobilizationErrorNoMobilizeStructure(MobilizationErrorNoMobilizeStructure { territory }))]
    #[into(ApiMobilizationError::MobilizationErrorNoMobilizeStructure(MobilizationErrorNoMobilizeStructure { territory: f0.get() }))]
    NoMobilizeStructure(#[from(TerritoryId::new(territory))] TerritoryId),
    #[pattern(ApiMobilizationError::MobilizationErrorExceedsMobilizeCapacity(MobilizationErrorExceedsMobilizeCapacity { territory, count, cap }))]
    #[into(ApiMobilizationError::MobilizationErrorExceedsMobilizeCapacity(MobilizationErrorExceedsMobilizeCapacity {
        territory: territory.get(),
        count,
        cap,
    }))]
    ExceedsMobilizeCapacity {
        #[from(TerritoryId::new(territory))]
        territory: TerritoryId,
        count: u16,
        cap: u16,
    },
    #[pattern(ApiMobilizationError::MobilizationErrorInvalidMobilizeDestination(MobilizationErrorInvalidMobilizeDestination {
        factory,
        destination,
    }))]
    #[into(ApiMobilizationError::MobilizationErrorInvalidMobilizeDestination(MobilizationErrorInvalidMobilizeDestination {
        factory: factory.get(),
        destination: destination.get(),
    }))]
    InvalidMobilizeDestination {
        #[from(TerritoryId::new(factory))]
        factory: TerritoryId,
        #[from(TerritoryId::new(destination))]
        destination: TerritoryId,
    },
    #[pattern(ApiMobilizationError::MobilizationErrorPurchaseMismatch(MobilizationErrorPurchaseMismatch {}))]
    #[into(ApiMobilizationError::MobilizationErrorPurchaseMismatch(MobilizationErrorPurchaseMismatch {}))]
    PurchaseMismatch,
    #[pattern(ApiMobilizationError::MobilizationErrorStructurePurchaseMismatch(MobilizationErrorStructurePurchaseMismatch {}))]
    #[into(ApiMobilizationError::MobilizationErrorStructurePurchaseMismatch(MobilizationErrorStructurePurchaseMismatch {}))]
    StructurePurchaseMismatch,
    #[pattern(ApiMobilizationError::MobilizationErrorInvalidStructurePlacement(MobilizationErrorInvalidStructurePlacement {
        territory,
        reason,
    }))]
    #[into(ApiMobilizationError::MobilizationErrorInvalidStructurePlacement(MobilizationErrorInvalidStructurePlacement {
        territory: territory.get(),
        reason,
    }))]
    InvalidStructurePlacement {
        #[from(TerritoryId::new(territory))]
        territory: TerritoryId,
        reason: String,
    },
    #[pattern(ApiMobilizationError::MobilizationErrorUnownedPlacement(MobilizationErrorUnownedPlacement { territory }))]
    #[into(ApiMobilizationError::MobilizationErrorUnownedPlacement(MobilizationErrorUnownedPlacement { territory: f0.get() }))]
    UnownedPlacement(#[from(TerritoryId::new(territory))] TerritoryId),
    #[pattern(ApiMobilizationError::MobilizationErrorNotControlledSinceTurnStart(MobilizationErrorNotControlledSinceTurnStart { territory }))]
    #[into(ApiMobilizationError::MobilizationErrorNotControlledSinceTurnStart(MobilizationErrorNotControlledSinceTurnStart { territory: f0.get() }))]
    NotControlledSinceTurnStart(#[from(TerritoryId::new(territory))] TerritoryId),
    #[pattern(ApiMobilizationError::MobilizationErrorDomainMismatch(MobilizationErrorDomainMismatch { unit, territory }))]
    #[into(ApiMobilizationError::MobilizationErrorDomainMismatch(MobilizationErrorDomainMismatch {
        unit: unit.get(),
        territory: territory.get(),
    }))]
    DomainMismatch {
        #[from(UnitId::new(unit))]
        unit: UnitId,
        #[from(TerritoryId::new(territory))]
        territory: TerritoryId,
    },
    #[pattern(ApiMobilizationError::MobilizationErrorNoSeaLanding(MobilizationErrorNoSeaLanding { territory, unit }))]
    #[into(ApiMobilizationError::MobilizationErrorNoSeaLanding(MobilizationErrorNoSeaLanding {
        territory: territory.get(),
        unit: unit.get(),
    }))]
    NoSeaLanding {
        #[from(TerritoryId::new(territory))]
        territory: TerritoryId,
        #[from(UnitId::new(unit))]
        unit: UnitId,
    },
    #[pattern(ApiMobilizationError::MobilizationErrorUnitCountOverflow(MobilizationErrorUnitCountOverflow {}))]
    #[into(ApiMobilizationError::MobilizationErrorUnitCountOverflow(MobilizationErrorUnitCountOverflow {}))]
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
            Self::PurchaseMismatch => "placements do not match mobilization zone".to_string(),
            Self::StructurePurchaseMismatch => "structure placements do not match mobilization-zone structures".to_string(),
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
                write!(f, "placements do not match mobilization zone")
            }
            Self::StructurePurchaseMismatch => write!(f, "structure placements do not match mobilization-zone structures"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::MobilizationError as ApiMobilizationError;

    #[test]
    fn mobilization_error_wire_round_trips_through_every_variant() {
        let cases = [
            MobilizationError::NoMobilizeStructure(TerritoryId::new(1)),
            MobilizationError::ExceedsMobilizeCapacity {
                territory: TerritoryId::new(1),
                count: 5,
                cap: 3,
            },
            MobilizationError::InvalidMobilizeDestination {
                factory: TerritoryId::new(1),
                destination: TerritoryId::new(2),
            },
            MobilizationError::PurchaseMismatch,
            MobilizationError::StructurePurchaseMismatch,
            MobilizationError::InvalidStructurePlacement {
                territory: TerritoryId::new(1),
                reason: "bad".to_string(),
            },
            MobilizationError::UnownedPlacement(TerritoryId::new(1)),
            MobilizationError::NotControlledSinceTurnStart(TerritoryId::new(1)),
            MobilizationError::DomainMismatch {
                unit: UnitId::new(0),
                territory: TerritoryId::new(1),
            },
            MobilizationError::NoSeaLanding {
                territory: TerritoryId::new(1),
                unit: UnitId::new(0),
            },
            MobilizationError::UnitCountOverflow,
        ];
        for case in cases {
            let wire: ApiMobilizationError = case.clone().into();
            let json = serde_json::to_string(&wire).unwrap();
            let wire: ApiMobilizationError = serde_json::from_str(&json).unwrap();
            assert_eq!(MobilizationError::from(wire), case);
        }
    }
}
