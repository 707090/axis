use std::fmt;

use crate::domain::catalog::{CatalogStrings, StructureId, TerritoryId, structure_name, territory_name};
use crate::domain::structure::StructureRepairReason;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PurchaseError {
    /// Combined IPC cost overflowed `u16`.
    CostOverflow,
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
    /// Total unit count exceeds sum of IC deploy capacities.
    ExceedsDeployCapacity {
        count: u16,
        cap: u16,
    },
    /// Sea unit count exceeds capacity of coastal ICs.
    ExceedsSeaDeployCapacity {
        count: u16,
        cap: u16,
    },
    /// Unit count overflowed `u16` while summing stacks.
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
                structure_name(strings, *structure),
                territory_name(strings, *territory)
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
