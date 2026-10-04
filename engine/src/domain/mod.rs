pub mod active_battle;
pub mod api;
pub mod board;
pub mod catalog;
pub mod combat;
pub mod game;
pub mod pending_battle;
pub mod phase;
pub mod purchases;
pub mod research;
pub mod ruleset;
pub mod stack;
pub mod state;
pub mod structure;
pub mod territory_status;
pub mod turn_history;

pub use crate::action::combat::casualties::eligible_casualties;
pub use active_battle::ActiveBattle;
pub use board::{BoardTopology, Canal, CanalSpec};
pub use catalog::{
    AllianceDef, AllianceId, CatalogResolved, CatalogStrings, Catalogs, GameConfigStrings, PowerDef, PowerId, StructureDef, StructureId, TechDef, TechId,
    TerritoryDef, TerritoryId, UnitDef, UnitId,
};
pub use combat::{CombatHits, eligible_submerge_stacks};
pub use game::Game;
pub use pending_battle::{PendingBattle, validate_battle_order};
pub use purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
pub use research::ResearchRules;
pub use ruleset::{CatalogKind, Ruleset, ValidateError};
pub use stack::{
    AbilityState, LayeredUnitStacks, MoveAction, PlacedUnitStacks, StackError, UnitMove, UnitMoveInBatch, UnitMoves, UnitStack, UnitStacks, UnloadsWithLocation,
};
pub use stack::{BattleSide, BattleSidePred};
pub use state::GameState;
pub use structure::{
    MobilizationSite, PlacedStructures, StructurePlacement, mobilization_site, mobilization_sites, purchase_deploy_caps, site_can_mobilize_sea,
};
pub use territory_status::{is_territory_attackable, is_territory_friendly, is_territory_hostile, is_territory_owned_by, owner};
pub use turn_history::TurnHistory;
