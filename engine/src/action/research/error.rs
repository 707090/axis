use std::fmt;

use crate::domain::catalog::CatalogStrings;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResearchError {
    /// `dice_count * dice_cost` overflowed `u16`.
    CostOverflow,
    InsufficientIpc {
        need: u16,
        have: u16,
    },
    /// Chart index is outside `optional_rules.research.charts`.
    InvalidChart {
        chart: u16,
        n_charts: u16,
    },
}

impl ResearchError {
    pub fn format_with_strings(&self, _strings: &CatalogStrings) -> String {
        self.to_string()
    }
}

impl fmt::Display for ResearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CostOverflow => write!(f, "research cost overflow"),
            Self::InsufficientIpc { need, have } => write!(f, "insufficient IPC for research: need {need}, have {have}"),
            Self::InvalidChart { chart, n_charts } => write!(f, "invalid research chart {chart} (configured charts: {n_charts})"),
        }
    }
}

impl std::error::Error for ResearchError {}
