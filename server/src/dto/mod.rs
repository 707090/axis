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
    pub use super::catalog::{ability_carrier, ability_named, ability_transport, unit_has_ability};
    pub use crate::openapi_gen::{
        CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityCarrier,
        UnitAbilityCarrierAbility, UnitAbilityName, UnitAbilityTransport,
        UnitAbilityTransportAbility, UnitDomain,
    };
}

pub use catalog::{ability_carrier, ability_named, ability_transport, unit_has_ability};
pub use power::{Alliance, Power};
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use unit::{CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityName, UnitDomain};
