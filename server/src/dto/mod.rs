//! OpenAPI wire catalog types and convenience impls.

pub mod catalog;

pub mod power {
    pub use crate::openapi_gen::{Alliance, Power};
}

pub mod territory {
    pub use crate::openapi_gen::{
        LandTerritory, SeaTerritory, Territory, TerritoryKind, TerritoryLand, TerritorySea,
        TerritoryTrait,
    };
}

pub mod unit {
    pub use crate::openapi_gen::{
        CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityBombard,
        UnitAbilityBombardAbility, UnitAbilityCargo, UnitAbilityCargoAbility, UnitAbilityTag,
        UnitDomain,
    };
}

pub use power::{Alliance, Power};
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use unit::{CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
