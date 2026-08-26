use std::collections::BTreeSet;

use crate::ids::PowerId;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum TerritoryKind {
    Land,
    Sea,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum TerritoryTrait {
    VictoryCity,
    Capital,
    Neutral,
    Impassable,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Territory {
    Land {
        name: String,
        ipc_value: u16,
        original_owner: Option<PowerId>,
        traits: BTreeSet<TerritoryTrait>,
    },
    Sea {
        name: String,
    },
}

impl Territory {
    pub fn land(
        name: impl Into<String>,
        ipc_value: u16,
        original_owner: impl Into<PowerId>,
    ) -> Self {
        Self::Land {
            name: name.into(),
            ipc_value,
            original_owner: Some(original_owner.into()),
            traits: BTreeSet::new(),
        }
    }

    pub fn sea(name: impl Into<String>) -> Self {
        Self::Sea { name: name.into() }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Land { name, .. } | Self::Sea { name } => name,
        }
    }

    pub fn kind(&self) -> TerritoryKind {
        match self {
            Self::Land { .. } => TerritoryKind::Land,
            Self::Sea { .. } => TerritoryKind::Sea,
        }
    }

    pub fn original_owner(&self) -> Option<PowerId> {
        match self {
            Self::Land { original_owner, .. } => *original_owner,
            Self::Sea { .. } => None,
        }
    }

    pub fn ipc_value(&self) -> u16 {
        match self {
            Self::Land { ipc_value, .. } => *ipc_value,
            Self::Sea { .. } => 0u16,
        }
    }

    pub fn with_trait(mut self, trait_: TerritoryTrait) -> Self {
        if let Self::Land { traits, .. } = &mut self {
            traits.insert(trait_);
        }
        self
    }

    pub fn has_trait(&self, trait_: TerritoryTrait) -> bool {
        match self {
            Self::Land { traits, .. } => traits.contains(&trait_),
            Self::Sea { .. } => false,
        }
    }
}
