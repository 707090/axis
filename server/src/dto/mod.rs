//! OpenAPI wire catalog types and convenience impls.

pub mod catalog;

pub use crate::openapi_gen::{
    Alliance, CombatStats, HitConstraint, LandTerritory, Power, SeaTerritory, Territory,
    TerritoryKind, TerritoryLand, TerritorySea, TerritoryTrait, Unit, UnitAbility,
    UnitAbilityBombard, UnitAbilityBombardAbility, UnitAbilityCargo, UnitAbilityCargoAbility,
    UnitAbilityTag, UnitDomain,
};
