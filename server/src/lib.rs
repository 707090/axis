pub mod action;
pub mod api_convert;
pub mod combat;
pub mod dto;
pub mod game;
pub mod openapi_gen;
pub mod random;
pub mod stack;
pub mod state;

pub use dto::ruleset;
pub use dto::{board, ids, power, territory, unit};

pub use action::{
    check_battle_order, AttackOrder, BattleKind, MobilizationAction, NextPhaseError, PendingBattle,
    PhaseAction, PurchaseAction, TurnPhase,
};
pub use board::Board;
pub use combat::{ActiveBattle, CombatHits};
pub use dto::{
    ActiveBattleIds, AircraftStackIds, AttackOrderIds, CarrierStackIds, GameStateIds,
    GenericStackIds, MobilizationActionIds, PhaseActionIds, PlacedUnitStacksIds, PurchaseActionIds,
    UnitMoveIds, UnitMovementIds, UnitStackIds, UnitStacksIds,
};
pub use game::Session;
pub use ids::{AllianceId, PowerId, TerritoryId, UnitId};
pub use power::{Alliance, Power};
pub use ruleset::{
    BoardGeometry, CatalogKind, Ruleset, RulesetFile, RulesetLoadError, SetupPlacement,
    ValidateError,
};
pub use stack::{
    AircraftStack, CarrierStack, GenericStack, PlacedUnitStacks, StackError, UnitMove,
    UnitMovement, UnitStack, UnitStacks,
};
pub use state::GameState;
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use unit::{CombatStats, HitConstraint, Unit, UnitAbility, UnitDomain};
