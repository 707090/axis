//! Ruleset catalogs, file format, and ID stacks.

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
pub use ruleset::{
    BoardGeometry, CatalogKind, Ruleset, RulesetFile, RulesetLoadError, SetupPlacement,
    ValidateError,
};
pub use stack::{
    AircraftStackIds, CarrierStackIds, GenericStackIds, PlacedUnitStacksIds, UnitMoveIds,
    UnitMovementIds, UnitStackIds, UnitStacksIds,
};
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use unit::{CombatStats, HitConstraint, Unit, UnitAbility, UnitDomain};
