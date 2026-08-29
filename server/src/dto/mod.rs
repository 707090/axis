//! OpenAPI wire catalog types and convenience impls.

pub mod catalog;

pub use crate::openapi_gen::{
    Alliance, CombatStats, HitConstraint, LandTerritory, Power, SeaTerritory, Structure,
    StructureAbility, StructureAbilityBombingTarget, StructureAbilityBombingTargetAbility,
    StructureAbilityMobilize, StructureAbilityMobilizeAbility, StructureCap, StructurePlacement,
    StructureSetupPlacement, Territory, TerritoryKind, TerritoryLand, TerritorySea, TerritoryTrait,
    Unit, UnitAbility, UnitAbilityBombard, UnitAbilityBombardAbility, UnitAbilityCargo,
    UnitAbilityCargoAbility, UnitAbilityTag, UnitDomain, UnitSetupPlacement,
};
pub use catalog::{ability_bombard, ability_bombing_target, ability_mobilize};
