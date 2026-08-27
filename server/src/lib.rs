pub mod action;
pub mod api_convert;
pub mod combat;
pub mod dto;
pub mod game;
pub mod openapi_gen;
pub mod stack;
pub mod state;
pub mod random;

pub use dto::{board, ids, power, territory, unit};
pub use dto::ruleset;

pub use board::Board;
pub use combat::{ActiveBattle, CombatHits};
pub use game::Session;
pub use ids::{AllianceId, PowerId, TerritoryId, UnitId};
pub use power::{Alliance, Power};
pub use ruleset::{
    BoardGeometry, CatalogKind, Ruleset, RulesetFile, RulesetLoadError, SetupPlacement,
    ValidateError,
};
pub use stack::{
    AircraftStack, CarrierStack, GenericStack, StackError, UnitMove, UnitMovement, UnitStack,
    UnitStacks,
};
pub use state::GameState;
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use action::{
    AttackOrder, BattleKind, MobilizationAction, NextPhaseError, PendingBattle, PhaseAction,
    PurchaseAction, TurnPhase, check_battle_order,
};
pub use unit::{CombatStats, HitConstraint, UnitAbility, UnitDomain, Unit};
pub use dto::{
    AircraftStackIds, AttackOrderIds, CarrierStackIds, GenericStackIds, MobilizationActionIds,
    PhaseActionIds, PurchaseActionIds, UnitMoveIds, UnitMovementIds, UnitStackIds, UnitStacksIds,
    ActiveBattleIds, GameStateIds,
};
