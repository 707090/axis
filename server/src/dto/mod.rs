//! OpenAPI wire catalog types and convenience impls.

pub mod catalog;

pub mod power {
    pub use crate::openapi_gen::{Alliance, Power};
}

pub mod structure {
    pub use super::catalog::{ability_bombing_target, ability_mobilize};
    pub use crate::openapi_gen::{
        Structure, StructureAbility, StructureAbilityBombingTarget,
        StructureAbilityBombingTargetAbility, StructureAbilityMobilize,
        StructureAbilityMobilizeAbility, StructureCap, StructurePlacement, StructureSetupPlacement,
    };
}

pub mod territory {
    pub use crate::openapi_gen::{
        LandTerritory, SeaTerritory, Territory, TerritoryKind, TerritoryLand, TerritorySea,
        TerritoryTrait,
    };
}

pub mod unit {
    pub use super::catalog::{ability_bombard, ability_cargo, ability_named, unit_has_ability};
    pub use crate::openapi_gen::{
        CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityBombard,
        UnitAbilityBombardAbility, UnitAbilityCargo, UnitAbilityCargoAbility, UnitAbilityName,
        UnitDomain, UnitSetupPlacement,
    };
}

pub use catalog::{ability_bombard, ability_cargo, ability_named, unit_has_ability};
pub use power::{Alliance, Power};
pub use structure::{
    Structure, StructureAbility, StructureCap, StructurePlacement, StructureSetupPlacement,
    ability_bombing_target, ability_mobilize,
};
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use unit::{
    CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityName, UnitDomain, UnitSetupPlacement,
};
