pub mod airspace;
pub mod api;
pub mod board;
pub mod board_layer;
pub mod cargo;
pub mod catalog;
pub mod combat;
pub mod loaded;
pub mod purchases;
pub mod ruleset;
pub mod session;
pub mod stack;
pub mod state;
pub mod strategic_bombing;
pub mod structure;
pub mod turn_history;

pub use board::{BoardTopology, Canal};
pub use board_layer::{BOARD_LAYER_COUNT, BoardLayer, BoardPlacements, empty_board_placements};
pub use cargo::{cargo_matches, counts_from_stacks, counts_from_wire, layout_matches, unit_matches_filter, wire_cargo_matches};
pub use catalog::{
    AllianceDef, AllianceId, CatalogResolved, Catalogs, PowerDef, PowerId, StructureDef, StructureId, TerritoryDef, TerritoryId, UnitDef, UnitId,
};
pub use combat::{
    ActiveBattle, CombatHits, RequiredCasualtySelection, choose_defender_actor, eligible_casualties, eligible_casualty_stacks, eligible_submerge_stacks,
    required_casualty_selection,
};
pub use loaded::{LoadedRuleset, RulesetLoadError};
pub use purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
pub use ruleset::{CatalogKind, Ruleset, ValidateError};
pub use session::Session;
pub use stack::{AbilityState, LayeredUnitStacks, MoveAction, PlacedUnitStacks, StackError, UnitMove, UnitMoves, UnitStack, UnitStacks};
pub use stack::{BattleSide, BattleSidePred};
pub use state::GameState;
pub use structure::{MobilizationSite, PlacedStructures, StructurePlacement, mobilization_site, mobilization_sites};
pub use turn_history::TurnHistory;
