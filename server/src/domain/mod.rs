pub mod board;
pub mod catalog;
pub mod combat;
pub mod ruleset;
pub mod session;
pub mod stack;
pub mod state;

pub use board::Board;
pub use catalog::{AllianceId, PowerId, TerritoryId, UnitId};
pub use combat::{ActiveBattle, BattleSide, CombatHits};
pub use ruleset::{CatalogKind, Ruleset, RulesetLoadError, ValidateError};
pub use session::Session;
pub use stack::{
    AircraftStack, CarrierStack, GenericStack, PlacedUnitStacks, StackError, UnitMove, UnitMoves,
    UnitStack, UnitStacks,
};
pub use state::GameState;
