//! Shared helpers for unit and integration tests.
//!
//! Compiled when running unit tests (`--cfg test`) or with the `test-support` feature
//! (required for integration tests under `tests/`).

pub mod catalog;
pub mod combat;
pub mod ids;
pub mod ruleset_builder;
pub mod rulesets;
pub mod structures;
pub mod units;
pub mod wire;

pub use catalog::{
    ALLIANCE_ALLIES, ALLIANCE_AXIS, HIT, MISS, POWER_BLUE, POWER_RED, UNIT_AAA, UNIT_ARTILLERY, UNIT_BATTLESHIP, UNIT_BOMBER, UNIT_CARRIER, UNIT_CRUISER,
    UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_SUBMARINE, UNIT_TANK, UNIT_TRANSPORT, alliances_axis, alliances_axis_allies, carrier_for_fighter,
    power_blue, power_red, powers_red, powers_red_blue,
};
pub use combat::*;
pub use ids::*;
pub use ruleset_builder::{IntoRulesetUnit, RulesetBuilder, red_blue, red_blue_channel, red_land_sea, red_solo};
pub use rulesets::*;
pub use structures::industrial_complex;
pub use units::{air_fuel_in_carrier_cargo, air_fuel_on_map, carrier_sea_setup_with_fighter_in_cargo, catalog_unit, red_fighter_fuel};
pub use wire::*;

use crate::domain::PendingBattle;
use crate::domain::api::openapi_gen::{Territory, TerritoryKind};
use crate::domain::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId};
use crate::domain::combat::BattleKind;
use crate::domain::state::GameState;
use crate::domain::turn_history::TurnHistory;

/// Build a [`PendingBattle`] for test assertions (wire encoding stays id-based).
pub fn pending_battle(territory: impl Into<TerritoryId>, kind: BattleKind) -> PendingBattle {
    PendingBattle::new(territory, kind)
}

/// Trivial pending battle for test assertions.
pub fn trivial_pending_battle(territory: impl Into<TerritoryId>, kind: BattleKind) -> PendingBattle {
    PendingBattle::trivial(territory, kind)
}

/// Switch the active power and refresh turn-start history (for mid-setup combat tests).
pub fn begin_as_power<'a>(state: &mut GameState<'a>, catalogs: &'a Catalogs, power: u16) {
    state.current_power = PowerDef::expect_from_wire(catalogs, &PowerId::new(power));
    state.turn_history = TurnHistory::begin_turn(&state.control, &state.board, state.current_power, catalogs.iter_territories());
}

/// Static land territory stub for unit tests that have no catalogs (battle-order tables, etc.).
pub fn stub_land_territory(id: u16) -> TerritoryDef<'static> {
    let wire = Box::leak(Box::new(Territory::land(format!("T{id}"), 0, 0u16)));
    TerritoryDef::from_parts(TerritoryId::new(id), wire.name(), TerritoryKind::Land, None, 0, &[], wire)
}
