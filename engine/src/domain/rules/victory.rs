//! Domain projection of `GameConfig.rules.victory`.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::api::openapi_gen::{self, VictoryWhen};
use crate::domain::catalog::{AllianceId, TerritoryId};

/// Owned domain view of wire [`openapi_gen::Victory`].
#[derive(Clone, Debug, Default, PartialEq, Eq, o2o::o2o)]
#[from_owned(openapi_gen::Victory)]
#[owned_into(openapi_gen::Victory)]
pub struct Victory {
    pub when: VictoryWhen,
    #[from(
        ~.additional_properties
            .into_iter()
            .filter_map(|(key, goal)| key.parse::<u16>().ok().map(|id| (AllianceId::new(id), goal.into())))
            .collect()
    )]
    #[into(openapi_gen::VictoryAlliances {
        additional_properties: ~.into_iter().map(|(id, goal)| (id.get().to_string(), goal.into())).collect(),
    })]
    pub alliances: BTreeMap<AllianceId, AllianceVictory>,
}

#[derive(Clone, Debug, PartialEq, Eq, o2o::o2o)]
#[map_owned(openapi_gen::AllianceVictory)]
pub struct AllianceVictory {
    #[map(~.into_iter().map(Into::into).collect())]
    pub any: Vec<VictoryConjunction>,
}

#[derive(Clone, Debug, PartialEq, Eq, o2o::o2o)]
#[map_owned(openapi_gen::VictoryConjunction)]
pub struct VictoryConjunction {
    #[map(~.into_iter().map(Into::into).collect())]
    pub all: Vec<VictoryRequirement>,
}

#[derive(Clone, Debug, PartialEq, Eq, o2o::o2o)]
#[from_owned(openapi_gen::VictoryRequirement)]
#[owned_into(openapi_gen::VictoryRequirement)]
pub enum VictoryRequirement {
    #[pattern(openapi_gen::VictoryRequirementControl {
        control: openapi_gen::VictoryControl { territories, at_least },
    })]
    #[into(openapi_gen::VictoryRequirementControl {
        control: openapi_gen::VictoryControl {
            territories: territories.iter().map(|id| id.get()).collect(),
            at_least: i64::from(at_least),
        },
    })]
    Control {
        #[from(territories.into_iter().map(TerritoryId::new).collect())]
        territories: Vec<TerritoryId>,
        #[from(u16::try_from(at_least).unwrap_or(u16::MAX))]
        at_least: u16,
    },
}

impl Victory {
    /// Alliance whose goal is met under `controlled`, if any.
    ///
    /// Real configs use mutually exclusive goals, so at most one alliance should
    /// qualify. A multi-victor case `debug_assert!`s and awards the lowest alliance id.
    pub fn victor(&self, controlled: &BTreeMap<AllianceId, BTreeSet<TerritoryId>>) -> Option<AllianceId> {
        let empty = BTreeSet::new();
        let mut winners = Vec::new();
        for (&alliance, goal) in &self.alliances {
            if goal.satisfied(controlled.get(&alliance).unwrap_or(&empty)) {
                winners.push(alliance);
            }
        }
        debug_assert!(
            winners.len() <= 1,
            "multiple alliances met victory goals ({winners:?}); configs should be mutually exclusive"
        );
        winners.into_iter().min()
    }
}

impl AllianceVictory {
    /// Whether every requirement in at least one alternative is satisfied.
    pub fn satisfied(&self, controlled: &BTreeSet<TerritoryId>) -> bool {
        self.any.iter().any(|conj| conj.satisfied(controlled))
    }
}

impl VictoryConjunction {
    pub fn satisfied(&self, controlled: &BTreeSet<TerritoryId>) -> bool {
        self.all.iter().all(|req| req.satisfied(controlled))
    }
}

impl VictoryRequirement {
    pub fn satisfied(&self, controlled: &BTreeSet<TerritoryId>) -> bool {
        match self {
            Self::Control { territories, at_least } => {
                let count = territories.iter().filter(|id| controlled.contains(id)).count() as u16;
                count >= *at_least
            }
        }
    }
}
