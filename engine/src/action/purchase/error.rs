use std::fmt;

use crate::domain::catalog::{Catalogs, StructureId, TerritoryId, structure_name, territory_name};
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
}

impl PurchaseError {
    pub fn format_with_catalogs(&self, catalogs: &Catalogs) -> String {
        match self {
            Self::CostOverflow => "purchase cost overflow".to_string(),
            Self::InsufficientIpc { need, have } => format!("insufficient IPC: need {need}, have {have}"),
            Self::ForeignPlacement => "stacks must belong to the active power".to_string(),
            Self::NonEmptyCargo => "carrier stacks must have empty cargo".to_string(),
            Self::InvalidStructureRepair { territory, structure, reason } => format!(
                "invalid structure repair for `{}` in `{}`: {reason}",
                structure_name(catalogs, *structure),
                territory_name(catalogs, *territory)
            ),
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
        }
    }
}

impl std::error::Error for PurchaseError {}
