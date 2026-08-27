//! Ruleset catalogs, file format, ID stacks, and action payloads.

pub mod board;
pub mod ids;
pub mod power;
pub mod ruleset;
pub mod stack;
pub mod state;
pub mod territory;
pub mod turn;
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
pub use state::{ActiveBattleIds, GameStateIds};
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use turn::{AttackOrderIds, MobilizationActionIds, PhaseActionIds, PurchaseActionIds};
pub use unit::{CombatStats, HitConstraint, Unit, UnitAbility, UnitDomain};
