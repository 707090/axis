pub mod active_battle;
pub mod api;
pub mod board;
pub mod catalog;
pub mod combat;
pub mod game_options;
pub mod pending_battle;
pub mod phase;
pub mod purchases;
pub mod ruleset;
pub mod session;
pub mod stack;
pub mod state;
pub mod structure;
pub mod territory_status;
pub mod turn_history;

pub use crate::action::combat::casualties::eligible_casualties;
pub use active_battle::ActiveBattle;
pub use board::{BoardTopology, Canal, CanalSpec};
pub use catalog::{
    AllianceDef, AllianceId, CatalogResolved, CatalogStrings, Catalogs, GameConfigStrings, PowerDef, PowerId, StructureDef, StructureId, TerritoryDef,
    TerritoryId, UnitDef, UnitId,
};
pub use combat::{CombatHits, eligible_submerge_stacks};
pub use game_options::GameOptions;
pub use pending_battle::{PendingBattle, check_battle_order};
pub use purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
pub use ruleset::{CatalogKind, Ruleset, ValidateError};
pub use session::Session;
pub use stack::{AbilityState, LayeredUnitStacks, MoveAction, PlacedUnitStacks, StackError, UnitMove, UnitMoves, UnitStack, UnitStacks, UnloadsWithLocation};
pub use stack::{BattleSide, BattleSidePred};
pub use state::GameState;
pub use structure::{
    MobilizationSite, PlacedStructures, StructurePlacement, mobilization_site, mobilization_sites, purchase_deploy_caps, site_can_mobilize_sea,
};
pub use territory_status::{is_territory_attackable, is_territory_friendly, is_territory_hostile, is_territory_owned_by, owner};
pub use turn_history::TurnHistory;
