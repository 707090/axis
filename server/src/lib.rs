pub mod action;
pub mod api_convert;
pub mod domain;
pub mod dto;
pub mod openapi_gen;
pub mod random;
pub mod test_support;

pub use domain::{board, catalog, combat, loaded, ruleset, session, stack, state};
pub use dto::{power, structure, territory, unit};

pub use action::{
    AttackOrder, BattleKind, MobilizationAction, MovementError, NextPhaseError, PendingBattle,
    PhaseAction, PurchaseAction, TurnPhase, check_battle_order,
};
pub use api_convert::{
    phase_action_from_openapi, unit_move_from_openapi, unit_moves_from_openapi,
    unit_stacks_from_wire, unit_stacks_single, validate_wire_move, validate_wire_moves,
    wire_move_new, wire_stack_aircraft, wire_stack_carrier, wire_stack_new,
};
pub use board::BoardTopology;
pub use catalog::{
    AllianceDef, AllianceId, Catalogs, PowerDef, PowerId, StructureDef, StructureId, TerritoryDef,
    TerritoryId, UnitDef, UnitId,
};
pub use combat::{ActiveBattle, CombatHits};
pub use domain::{PlacedStructures, StructurePlacement};
pub use loaded::{LoadedRuleset, RulesetLoadError};
pub use openapi_gen::{BoardGeometry, MobilizationActionPlacements, RulesetFile};
pub use power::{Alliance, Power};
pub use ruleset::{CatalogKind, Ruleset, ValidateError};
pub use session::Session;
pub use stack::{
    AircraftStack, CarrierStack, GenericStack, PlacedUnitStacks, StackError, UnitMove, UnitMoves,
    UnitStack, UnitStacks,
};
pub use state::GameState;
pub use structure::{
    Structure, StructureAbility, StructureCap, StructureSetupPlacement, ability_bombing_target,
    ability_mobilize,
};
pub use territory::{Territory, TerritoryKind, TerritoryTrait};
pub use unit::{
    CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityName, UnitDomain, UnitSetupPlacement,
    ability_bombard, ability_cargo, ability_named, unit_has_ability,
};
