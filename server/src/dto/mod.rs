//! Ruleset catalogs and ID stacks.

pub mod board;
pub mod ids;
pub mod power;
pub mod ruleset;
pub mod stack;
pub mod territory;
pub mod unit;

pub use board::Board;
pub use ids::{AllianceId, PowerId, TerritoryId, UnitId};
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
