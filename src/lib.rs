pub mod board;
pub mod combat;
pub mod game;
pub mod ids;
pub mod power;
pub mod ruleset;
pub mod setup;
pub mod state;
pub mod territory;
pub mod turn;
pub mod unit;

pub use board::Board;
pub use combat::{ActiveBattle, CombatHits};
pub use game::Game;
pub use ids::{AllianceId, PowerId, TerritoryId, UnitTypeId};
pub use power::{Alliance, Power};
pub use ruleset::{CatalogKind, Ruleset, ValidateError};
pub use setup::{
    AircraftStack, CarrierStack, GenericStack, StackError, StartingSetup, UnitStack, UnitStacks,
    merge_units,
};
pub use state::GameState;
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use turn::{
    AttackOrder, BattleKind, MobilizationAction, NextPhaseError, PendingBattle, PhaseAction,
    PurchaseAction, TurnPhase, UnitMove, UnitMovement, check_battle_order,
};
pub use unit::{CombatStats, HitConstraint, UnitAbility, UnitDomain, UnitType};
