use crate::ids::PowerId;
pub use crate::openapi_gen::{
    LandTerritory, SeaTerritory, Territory, TerritoryKind, TerritoryLand, TerritorySea,
    TerritoryTrait,
};

impl Territory {
    pub fn land(
        name: impl Into<String>,
        ipc_value: u16,
        original_owner: impl Into<crate::openapi_gen::PowerId>,
    ) -> Self {
        Self::TerritoryLand(TerritoryLand {
            land: LandTerritory {
                name: name.into(),
                ipc_value,
                original_owner: Some(original_owner.into()),
                traits: Vec::new(),
            },
        })
    }

    pub fn sea(name: impl Into<String>) -> Self {
        Self::TerritorySea(TerritorySea {
            sea: SeaTerritory { name: name.into() },
        })
    }

    pub fn name(&self) -> &str {
        match self {
            Self::TerritoryLand(land) => &land.land.name,
            Self::TerritorySea(sea) => &sea.sea.name,
        }
    }

    pub fn kind(&self) -> TerritoryKind {
        match self {
            Self::TerritoryLand(_) => TerritoryKind::Land,
            Self::TerritorySea(_) => TerritoryKind::Sea,
        }
    }

    pub fn original_owner(&self) -> Option<PowerId> {
        match self {
            Self::TerritoryLand(land) => land.land.original_owner.map(PowerId::new),
            Self::TerritorySea(_) => None,
        }
    }

    pub fn ipc_value(&self) -> u16 {
        match self {
            Self::TerritoryLand(land) => land.land.ipc_value,
            Self::TerritorySea(_) => 0,
        }
    }

    pub fn with_trait(mut self, trait_: TerritoryTrait) -> Self {
        if let Self::TerritoryLand(land) = &mut self {
            if !land.land.traits.contains(&trait_) {
                land.land.traits.push(trait_);
            }
        }
        self
    }

    pub fn has_trait(&self, trait_: TerritoryTrait) -> bool {
        match self {
            Self::TerritoryLand(land) => land.land.traits.contains(&trait_),
            Self::TerritorySea(_) => false,
        }
    }
}
