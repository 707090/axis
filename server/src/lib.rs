pub mod action;
pub mod api_convert;
pub mod combat;
pub mod dto;
pub mod game;
pub mod openapi_gen;
pub mod random;
pub mod stack;
pub mod state;
pub mod test_support;

pub use dto::ruleset;
pub use dto::{board, catalog, power, territory, unit};

pub use action::{
    AttackOrder, BattleKind, MobilizationAction, MovementError, NextPhaseError, PendingBattle,
    PhaseAction, PurchaseAction, TurnPhase, check_battle_order,
};
pub use api_convert::{
    move_to_wire, unit_stacks_from_wire, unit_stacks_single, validate_wire_move,
    validate_wire_moves, wire_move_new, wire_stack_aircraft, wire_stack_carrier, wire_stack_new,
};
pub use board::Board;
pub use catalog::{AllianceId, PowerId, TerritoryId, UnitId};
pub use combat::{ActiveBattle, CombatHits};
pub use game::Session;
pub use openapi_gen::{BoardGeometry, MobilizationActionPlacements, RulesetFile, SetupPlacement};
pub use power::{Alliance, Power};
pub use ruleset::{CatalogKind, Ruleset, RulesetLoadError, ValidateError};
pub use stack::{
    AircraftStack, CarrierStack, GenericStack, PlacedUnitStacks, StackError, UnitMove, UnitMoves,
    UnitStack, UnitStacks,
};
pub use state::GameState;
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use unit::{
    CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityName, UnitDomain, ability_carrier,
    ability_named, ability_transport, unit_has_ability,
};
