//! Domain projection of `GameConfig.rules.victory`.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::api::openapi_gen::{self, VictoryWhen};
use crate::domain::catalog::{AllianceId, TerritoryId};

/// Owned domain view of wire [`openapi_gen::Victory`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Victory {
    pub when: VictoryWhen,
    pub alliances: BTreeMap<AllianceId, AllianceVictory>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllianceVictory {
    pub any: Vec<VictoryConjunction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VictoryConjunction {
    pub all: Vec<VictoryRequirement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VictoryRequirement {
    Control { territories: Vec<TerritoryId>, at_least: u16 },
}

impl Victory {
    pub fn try_from_wire(wire: &openapi_gen::Victory) -> Self {
        let mut alliances = BTreeMap::new();
        for (key, goal) in &wire.alliances.additional_properties {
            let Ok(id) = key.parse::<u16>() else {
                continue;
            };
            alliances.insert(AllianceId::new(id), AllianceVictory::from_wire(goal));
        }
        Self {
            when: wire.when.clone(),
            alliances,
        }
    }

    pub fn to_wire(&self) -> openapi_gen::Victory {
        openapi_gen::Victory {
            when: self.when.clone(),
            alliances: openapi_gen::VictoryAlliances {
                additional_properties: self.alliances.iter().map(|(id, goal)| (id.get().to_string(), goal.to_wire())).collect(),
            },
        }
    }

    /// Build wire victory for tests: each alliance must control `at_least` of `territories`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn control_thresholds(territories: &[TerritoryId], thresholds: &BTreeMap<AllianceId, u16>) -> openapi_gen::Victory {
        let mut additional_properties = BTreeMap::new();
        for (&alliance, &at_least) in thresholds {
            additional_properties.insert(alliance.get().to_string(), AllianceVictory::control(territories, at_least).to_wire());
        }
        openapi_gen::Victory {
            when: VictoryWhen::EndOfRound,
            alliances: openapi_gen::VictoryAlliances { additional_properties },
        }
    }
}

impl AllianceVictory {
    pub fn from_wire(wire: &openapi_gen::AllianceVictory) -> Self {
        Self {
            any: wire.any.iter().map(VictoryConjunction::from_wire).collect(),
        }
    }

    pub fn to_wire(&self) -> openapi_gen::AllianceVictory {
        openapi_gen::AllianceVictory {
            any: self.any.iter().map(VictoryConjunction::to_wire).collect(),
        }
    }

    #[cfg(any(test, feature = "test-support"))]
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

    /// Whether every requirement in at least one alternative is satisfied.
    pub fn satisfied(&self, controlled: &BTreeSet<TerritoryId>) -> bool {
        self.any.iter().any(|conj| conj.satisfied(controlled))
    }

    /// Score for tie-break: max controlled-target count among satisfied alternatives' control reqs.
    pub fn score(&self, controlled: &BTreeSet<TerritoryId>) -> u16 {
        self.any.iter().filter(|conj| conj.satisfied(controlled)).map(|conj| conj.score(controlled)).max().unwrap_or(0)
    }
}

impl VictoryConjunction {
    pub fn from_wire(wire: &openapi_gen::VictoryConjunction) -> Self {
        Self {
            all: wire.all.iter().map(VictoryRequirement::from_wire).collect(),
        }
    }

    pub fn to_wire(&self) -> openapi_gen::VictoryConjunction {
        openapi_gen::VictoryConjunction {
            all: self.all.iter().map(VictoryRequirement::to_wire).collect(),
        }
    }

    pub fn satisfied(&self, controlled: &BTreeSet<TerritoryId>) -> bool {
        self.all.iter().all(|req| req.satisfied(controlled))
    }

    pub fn score(&self, controlled: &BTreeSet<TerritoryId>) -> u16 {
        self.all.iter().map(|req| req.score(controlled)).sum()
    }
}

impl VictoryRequirement {
    pub fn from_wire(wire: &openapi_gen::VictoryRequirement) -> Self {
        // Single-variant oneOf codegen collapses to `VictoryRequirementControl`.
        let at_least = u16::try_from(wire.control.at_least).unwrap_or(u16::MAX);
        Self::Control {
            territories: wire.control.territories.iter().copied().map(TerritoryId::new).collect(),
            at_least,
        }
    }

    pub fn to_wire(&self) -> openapi_gen::VictoryRequirement {
        match self {
            Self::Control { territories, at_least } => openapi_gen::VictoryRequirementControl {
                control: openapi_gen::VictoryControl {
                    territories: territories.iter().map(|id| id.get()).collect(),
                    at_least: i64::from(*at_least),
                },
            },
        }
    }

    pub fn satisfied(&self, controlled: &BTreeSet<TerritoryId>) -> bool {
        match self {
            Self::Control { territories, at_least } => {
                let count = territories.iter().filter(|id| controlled.contains(id)).count() as u16;
                count >= *at_least
            }
        }
    }

    pub fn score(&self, controlled: &BTreeSet<TerritoryId>) -> u16 {
        match self {
            Self::Control { territories, .. } => territories.iter().filter(|id| controlled.contains(id)).count() as u16,
        }
    }
}
