pub mod board;
pub mod catalog;
pub mod combat;
pub mod loaded;
pub mod ruleset;
pub mod session;
pub mod stack;
pub mod state;

pub use board::BoardTopology;
pub use catalog::{
    AllianceDef, AllianceId, Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef,
    UnitId,
};
pub use combat::{ActiveBattle, BattleSide, CombatHits};
pub use loaded::{LoadedRuleset, RulesetLoadError};
pub use ruleset::{CatalogKind, Ruleset, ValidateError};
pub use session::Session;
pub use stack::{
    AircraftStack, CarrierStack, GenericStack, PlacedUnitStacks, StackError, UnitMove, UnitMoves,
    UnitStack, UnitStacks,
};
pub use state::GameState;
