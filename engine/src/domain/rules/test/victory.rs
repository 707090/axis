use std::collections::BTreeMap;

use crate::domain::api::openapi_gen::{self, VictoryWhen};
use crate::domain::catalog::{AllianceId, TerritoryId};
use crate::domain::rules::{AllianceVictory, Victory, VictoryConjunction, VictoryRequirement};

impl Victory {
    /// Build wire victory for tests: each alliance must control `at_least` of `territories`.
    pub fn control_thresholds(territories: &[TerritoryId], thresholds: &BTreeMap<AllianceId, u16>) -> openapi_gen::Victory {
        Self {
            when: VictoryWhen::EndOfRound,
            alliances: thresholds.iter().map(|(&alliance, &at_least)| (alliance, AllianceVictory::control(territories, at_least))).collect(),
        }
        .into()
    }
}

impl AllianceVictory {
    pub fn control(territories: &[TerritoryId], at_least: u16) -> Self {
        Self {
            any: vec![VictoryConjunction {
                all: vec![VictoryRequirement::Control {
                    territories: territories.to_vec(),
                    at_least,
                }],
            }],
        }
    }
}
