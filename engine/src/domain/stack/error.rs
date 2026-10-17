use std::fmt;

use crate::domain::catalog::UnitId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StackError {
    /// Stacks differ in power, unit, abilities, or movement state, or either carries non-empty
    /// cargo, and cannot be merged.
    Incompatible,
    /// Not enough units in the stack to subtract.
    Insufficient { have: u16, need: u16 },
    /// The unit has no catalog ability matching the accessor asked for it (e.g. asking an
    /// infantry stack for its fuel, or a non-carrier for its cargo hold).
    AbilityNotPresent { unit: UnitId },
}

impl fmt::Display for StackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incompatible => write!(f, "incompatible unit stacks"),
            Self::Insufficient { have, need } => {
                write!(f, "insufficient units in stack: need {need}, have {have}")
            }
            Self::AbilityNotPresent { unit } => write!(f, "unit `{unit}` has no catalog ability matching the accessor asked for it"),
        }
    }
}

impl std::error::Error for StackError {}
