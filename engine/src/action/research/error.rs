use std::fmt;

use crate::domain::api::openapi_gen::{ResearchError as ApiResearchError, ResearchErrorInsufficientIpc, ResearchErrorInvalidChart};
use crate::domain::catalog::CatalogStrings;

#[derive(Clone, Debug, Eq, PartialEq, o2o::o2o)]
#[from_owned(ApiResearchError)]
#[owned_into(ApiResearchError)]
pub enum ResearchError {
    #[pattern(ApiResearchError::ResearchErrorInsufficientIpc(ResearchErrorInsufficientIpc { need, have }))]
    #[into(ApiResearchError::ResearchErrorInsufficientIpc(ResearchErrorInsufficientIpc { need, have }))]
    InsufficientIpc { need: u16, have: u16 },
    /// Chart index is outside `optional_rules.research.charts`.
    #[pattern(ApiResearchError::ResearchErrorInvalidChart(ResearchErrorInvalidChart { chart, n_charts }))]
    #[into(ApiResearchError::ResearchErrorInvalidChart(ResearchErrorInvalidChart { chart, n_charts }))]
    InvalidChart { chart: u16, n_charts: u16 },
}

impl ResearchError {
    pub fn format_with_strings(&self, _strings: &CatalogStrings) -> String {
        self.to_string()
    }
}

impl fmt::Display for ResearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsufficientIpc { need, have } => write!(f, "insufficient IPC for research: need {need}, have {have}"),
            Self::InvalidChart { chart, n_charts } => write!(f, "invalid research chart {chart} (configured charts: {n_charts})"),
        }
    }
}

impl std::error::Error for ResearchError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::ResearchError as ApiResearchError;

    #[test]
    fn research_error_wire_round_trips_through_every_variant() {
        let cases = [
            ResearchError::InsufficientIpc { need: 5, have: 2 },
            ResearchError::InvalidChart { chart: 3, n_charts: 2 },
        ];
        for case in cases {
            let wire: ApiResearchError = case.clone().into();
            let json = serde_json::to_string(&wire).unwrap();
            let wire: ApiResearchError = serde_json::from_str(&json).unwrap();
            assert_eq!(ResearchError::from(wire), case);
        }
    }
}
