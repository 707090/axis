use std::fmt;

use crate::domain::api::openapi_gen::{
    PurchaseError as ApiPurchaseError, PurchaseErrorCostOverflow, PurchaseErrorExceedsDeployCapacity, PurchaseErrorExceedsSeaDeployCapacity,
    PurchaseErrorForeignPlacement, PurchaseErrorInsufficientIpc, PurchaseErrorInvalidStructureRepair, PurchaseErrorNonEmptyCargo,
    PurchaseErrorUnitCountOverflow,
};
use crate::domain::catalog::{CatalogStrings, StructureId, TerritoryId};
use crate::domain::structure::StructureRepairReason;

#[derive(Clone, Debug, Eq, PartialEq, o2o::o2o)]
#[from_owned(ApiPurchaseError)]
#[owned_into(ApiPurchaseError)]
pub enum PurchaseError {
    /// Combined IPC cost overflowed `u16`.
    #[pattern(ApiPurchaseError::PurchaseErrorCostOverflow(PurchaseErrorCostOverflow {}))]
    #[into(ApiPurchaseError::PurchaseErrorCostOverflow(PurchaseErrorCostOverflow {}))]
    CostOverflow,
    #[pattern(ApiPurchaseError::PurchaseErrorInsufficientIpc(PurchaseErrorInsufficientIpc { need, have }))]
    #[into(ApiPurchaseError::PurchaseErrorInsufficientIpc(PurchaseErrorInsufficientIpc { need, have }))]
    InsufficientIpc { need: u16, have: u16 },
    /// Stacks must belong to the active power.
    #[pattern(ApiPurchaseError::PurchaseErrorForeignPlacement(PurchaseErrorForeignPlacement {}))]
    #[into(ApiPurchaseError::PurchaseErrorForeignPlacement(PurchaseErrorForeignPlacement {}))]
    ForeignPlacement,
    /// Carrier stacks must have empty cargo.
    #[pattern(ApiPurchaseError::PurchaseErrorNonEmptyCargo(PurchaseErrorNonEmptyCargo {}))]
    #[into(ApiPurchaseError::PurchaseErrorNonEmptyCargo(PurchaseErrorNonEmptyCargo {}))]
    NonEmptyCargo,
    #[pattern(ApiPurchaseError::PurchaseErrorInvalidStructureRepair(PurchaseErrorInvalidStructureRepair { territory, structure, reason }))]
    #[into(ApiPurchaseError::PurchaseErrorInvalidStructureRepair(PurchaseErrorInvalidStructureRepair {
        territory: territory.get(),
        structure: structure.get(),
        reason: reason.into(),
    }))]
    InvalidStructureRepair {
        #[from(TerritoryId::new(territory))]
        territory: TerritoryId,
        #[from(StructureId::new(structure))]
        structure: StructureId,
        #[from(reason.into())]
        reason: StructureRepairReason,
    },
    /// Total unit count exceeds sum of IC deploy capacities.
    #[pattern(ApiPurchaseError::PurchaseErrorExceedsDeployCapacity(PurchaseErrorExceedsDeployCapacity { count, cap }))]
    #[into(ApiPurchaseError::PurchaseErrorExceedsDeployCapacity(PurchaseErrorExceedsDeployCapacity { count, cap }))]
    ExceedsDeployCapacity { count: u16, cap: u16 },
    /// Sea unit count exceeds capacity of coastal ICs.
    #[pattern(ApiPurchaseError::PurchaseErrorExceedsSeaDeployCapacity(PurchaseErrorExceedsSeaDeployCapacity { count, cap }))]
    #[into(ApiPurchaseError::PurchaseErrorExceedsSeaDeployCapacity(PurchaseErrorExceedsSeaDeployCapacity { count, cap }))]
    ExceedsSeaDeployCapacity { count: u16, cap: u16 },
    /// Unit count overflowed `u16` while summing stacks.
    #[pattern(ApiPurchaseError::PurchaseErrorUnitCountOverflow(PurchaseErrorUnitCountOverflow {}))]
    #[into(ApiPurchaseError::PurchaseErrorUnitCountOverflow(PurchaseErrorUnitCountOverflow {}))]
    UnitCountOverflow,
}

impl PurchaseError {
    pub fn format_with_strings(&self, strings: &CatalogStrings) -> String {
        match self {
            Self::CostOverflow => "purchase cost overflow".to_string(),
            Self::InsufficientIpc { need, have } => format!("insufficient IPC: need {need}, have {have}"),
            Self::ForeignPlacement => "stacks must belong to the active power".to_string(),
            Self::NonEmptyCargo => "carrier stacks must have empty cargo".to_string(),
            Self::InvalidStructureRepair { territory, structure, reason } => format!(
                "invalid structure repair for `{}` in `{}`: {reason}",
                strings.structure_name(*structure),
                strings.territory_name(*territory)
            ),
            Self::ExceedsDeployCapacity { count, cap } => format!("purchase exceeds deploy capacity: {count} units, cap {cap}"),
            Self::ExceedsSeaDeployCapacity { count, cap } => format!("purchase exceeds sea deploy capacity: {count} sea units, cap {cap}"),
            Self::UnitCountOverflow => "purchase unit count overflow".to_string(),
        }
    }
}

impl fmt::Display for PurchaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CostOverflow => write!(f, "purchase cost overflow"),
            Self::InsufficientIpc { need, have } => {
                write!(f, "insufficient IPC: need {need}, have {have}")
            }
            Self::ForeignPlacement => write!(f, "stacks must belong to the active power"),
            Self::NonEmptyCargo => write!(f, "carrier stacks must have empty cargo"),
            Self::InvalidStructureRepair { territory, structure, reason } => write!(f, "invalid structure repair for `{structure}` in `{territory}`: {reason}"),
            Self::ExceedsDeployCapacity { count, cap } => write!(f, "purchase exceeds deploy capacity: {count} units, cap {cap}"),
            Self::ExceedsSeaDeployCapacity { count, cap } => write!(f, "purchase exceeds sea deploy capacity: {count} sea units, cap {cap}"),
            Self::UnitCountOverflow => write!(f, "purchase unit count overflow"),
        }
    }
}

impl std::error::Error for PurchaseError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::PurchaseError as ApiPurchaseError;
    use crate::domain::structure::StructureRepairReason;

    #[test]
    fn purchase_error_wire_round_trips_through_every_variant() {
        let cases = [
            PurchaseError::CostOverflow,
            PurchaseError::InsufficientIpc { need: 5, have: 2 },
            PurchaseError::ForeignPlacement,
            PurchaseError::NonEmptyCargo,
            PurchaseError::InvalidStructureRepair {
                territory: TerritoryId::new(1),
                structure: StructureId::new(0),
                reason: StructureRepairReason::NoStructure,
            },
            PurchaseError::ExceedsDeployCapacity { count: 5, cap: 3 },
            PurchaseError::ExceedsSeaDeployCapacity { count: 5, cap: 3 },
            PurchaseError::UnitCountOverflow,
        ];
        for case in cases {
            let wire: ApiPurchaseError = case.clone().into();
            let json = serde_json::to_string(&wire).unwrap();
            let wire: ApiPurchaseError = serde_json::from_str(&json).unwrap();
            assert_eq!(PurchaseError::from(wire), case);
        }
    }
}
