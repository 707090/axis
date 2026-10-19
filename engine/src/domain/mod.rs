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
pub mod rules;
pub mod stack;
pub mod state;
pub mod structure;
pub mod tech;
pub mod territory_status;
pub mod turn_history;

pub use crate::action::combat::casualties::eligible_casualties;
pub use active_battle::ActiveBattle;
pub use board::{Canal, CanalSpec};
pub use catalog::{
    Alliance, AllianceId, CatalogResolved, CatalogStrings, GameConfigStrings, Power, PowerId, Resolve, Structure, StructureId, Tech, TechId, Territory,
    TerritoryId, Unit, UnitId,
};
pub use combat::{CombatHits, eligible_submerge_stacks};
pub use game::Game;
pub use pending_battle::{PendingBattle, validate_battle_order};
pub use purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
pub use research::ResearchRules;
pub use rules::{Board, CatalogKind, Options, Rules, ValidateError};
pub use stack::{BattleSide, BattleSidePred};
pub use stack::{
    LayeredUnitStacks, MoveAction, PlacedUnitStacks, StackError, UnitMove, UnitMoveInBatch, UnitMoves, UnitStack, UnitStacks, UnloadsWithLocation,
};
pub use state::GameState;
pub use structure::{MobilizationSite, PlacedStructures, StructureStack, purchase_deploy_caps};
pub use tech::{
    RollPolicy, aaa_threshold, attack_roll_policy, boosted_mobilize_cap, effective_attack, effective_cost, effective_defense, effective_movement,
    escort_intercept_threshold, owned_techs, structure_repair_ipc_cost, war_bonds_bonus_ipc,
};
pub use territory_status::{is_territory_attackable, is_territory_friendly, is_territory_hostile, is_territory_owned_by, owner};
pub use turn_history::TurnHistory;
