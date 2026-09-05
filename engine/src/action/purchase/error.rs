use std::fmt;

use crate::domain::api::openapi_gen::Unit;
use crate::domain::catalog::{Catalogs, StructureId, TerritoryId, structure_name, territory_name};
use crate::domain::purchases::PurchaseCostError;
use crate::domain::structure::StructureRepairReason;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PurchaseError {
    CostOverflow {
        unit: Unit,
        count: u16,
    },
    /// Aggregate IPC cost (units + structures + repairs) overflowed `u16`.
    CostSumOverflow,
    InsufficientIpc {
        need: u16,
        have: u16,
    },
    /// Stacks must belong to the active power.
    ForeignPlacement,
    /// Carrier stacks must have empty cargo.
    NonEmptyCargo,
    InvalidStructureRepair {
        territory: TerritoryId,
        structure: StructureId,
        reason: StructureRepairReason,
    },
    UnitCountOverflow,
}

impl From<PurchaseCostError> for PurchaseError {
    fn from(err: PurchaseCostError) -> Self {
        match err {
            PurchaseCostError::UnitCostOverflow { unit, count } => Self::CostOverflow { unit, count },
            PurchaseCostError::Overflow => Self::CostSumOverflow,
        }
    }
}

impl PurchaseError {
    pub fn format_with_catalogs(&self, catalogs: &Catalogs) -> String {
        match self {
            Self::CostOverflow { unit, count } => format!("cost overflow for unit `{}`: {count}. Total cost for units is too high", unit.name),
            Self::CostSumOverflow => "purchase cost overflow".to_string(),
            Self::InsufficientIpc { need, have } => format!("insufficient IPC: need {need}, have {have}"),
            Self::ForeignPlacement => "stacks must belong to the active power".to_string(),
            Self::NonEmptyCargo => "carrier stacks must have empty cargo".to_string(),
            Self::InvalidStructureRepair { territory, structure, reason } => format!(
                "invalid structure repair for `{}` in `{}`: {reason}",
                structure_name(catalogs, *structure),
                territory_name(catalogs, *territory)
            ),
            Self::UnitCountOverflow => "unit stack count overflow".to_string(),
        }
    }
}

impl fmt::Display for PurchaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CostOverflow { unit, count } => write!(f, "cost overflow for unit `{0}`: {count}. Total cost for units is too high", unit.name),
            Self::CostSumOverflow => write!(f, "purchase cost overflow"),
            Self::InsufficientIpc { need, have } => {
                write!(f, "insufficient IPC: need {need}, have {have}")
            }
            Self::ForeignPlacement => write!(f, "stacks must belong to the active power"),
            Self::NonEmptyCargo => write!(f, "carrier stacks must have empty cargo"),
            Self::InvalidStructureRepair { territory, structure, reason } => write!(f, "invalid structure repair for `{structure}` in `{territory}`: {reason}"),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
        }
    }
}

impl std::error::Error for PurchaseError {}
