pub mod active_battle;
pub mod api;
pub mod board;
pub mod catalog;
pub mod combat;
pub mod pending_battle;
pub mod phase;
pub mod purchases;
pub mod ruleset;
pub mod session;
pub mod stack;
pub mod state;
pub mod structure;
pub mod turn_history;

pub use active_battle::ActiveBattle;
pub use board::{BoardTopology, Canal, CanalSpec};
pub use catalog::{
    AllianceDef, AllianceId, CatalogResolved, Catalogs, PowerDef, PowerId, StructureDef, StructureId, TerritoryDef, TerritoryId, UnitDef, UnitId,
};
pub use combat::{CombatHits, RequiredCasualtySelection, eligible_casualties, eligible_casualty_stacks, eligible_submerge_stacks, required_casualty_selection};
pub use pending_battle::{PendingBattle, check_battle_order};
pub use purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
pub use ruleset::{CatalogKind, Ruleset, ValidateError};
pub use session::Session;
pub use stack::{AbilityState, LayeredUnitStacks, MoveAction, PlacedUnitStacks, StackError, UnitMove, UnitMoves, UnitStack, UnitStacks};
pub use stack::{BattleSide, BattleSidePred};
pub use state::GameState;
pub use structure::{MobilizationSite, PlacedStructures, StructurePlacement, mobilization_site, mobilization_sites};
pub use turn_history::TurnHistory;
