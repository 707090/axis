//! Ruleset catalogs and ID stacks.

pub mod board;
pub mod catalog;
pub mod ruleset;
pub mod stack;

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

pub use board::Board;
pub use catalog::{AllianceId, PowerId, TerritoryId, UnitId};
pub use power::{Alliance, Power};
pub use ruleset::{CatalogKind, Ruleset, RulesetLoadError, ValidateError};
pub use stack::{
    AircraftStackIds, CarrierStackIds, GenericStackIds, PlacedUnitStacksIds, UnitMoveIds,
    UnitMovesIds, UnitStackIds, UnitStacksIds,
};
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use unit::{
    CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityName, UnitDomain, ability_carrier,
    ability_named, ability_transport, unit_has_ability,
};
