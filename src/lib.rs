pub mod combat;
pub mod game;
pub mod ruleset;
pub mod setup;
pub mod state;
pub mod turn;
pub mod random;

pub use ruleset::{board, ids, power, territory, unit};

pub use board::Board;
pub use combat::{ActiveBattle, CombatHits};
pub use game::Session;
pub use ids::{AllianceId, PowerId, TerritoryId, UnitId};
pub use power::{Alliance, Power};
pub use ruleset::{
    CatalogKind, Ruleset, RulesetFile, RulesetLoadError, SetupPlacement, ValidateError,
};
pub use setup::{
    AircraftStack, AircraftStackIds, CarrierStack, CarrierStackIds, GenericStack, GenericStackIds,
    StackError, StartingSetup, UnitStack, UnitStackIds, UnitStacks, UnitStacksIds,
};
pub use state::GameState;
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use turn::{
    AttackOrder, AttackOrderIds, BattleKind, MobilizationAction, MobilizationActionIds,
    NextPhaseError, PendingBattle, PhaseAction, PhaseActionIds, PurchaseAction, PurchaseActionIds,
    TurnPhase, UnitMove, UnitMoveIds, UnitMovement, UnitMovementIds, check_battle_order,
};
pub use unit::{CombatStats, HitConstraint, UnitAbility, UnitDomain, Unit};
