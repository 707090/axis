use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StackError {
    /// Stacks differ in power, unit, abilities, or movement state and cannot be merged.
    Incompatible,
    /// Not enough units in the stack to subtract.
    Insufficient { have: u16, need: u16 },
}

impl fmt::Display for StackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incompatible => write!(f, "incompatible unit stacks"),
            Self::Insufficient { have, need } => {
                write!(f, "insufficient units in stack: need {need}, have {have}")
            }
        }
    }
}

impl std::error::Error for StackError {}
