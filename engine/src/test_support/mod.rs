//! Shared helpers for unit and integration tests.
//!
//! Compiled when running unit tests (`--cfg test`) or with the `test-support` feature
//! (required for integration tests under `tests/`).

pub mod combat;
pub mod ids;
pub mod ruleset_builder;
pub mod rulesets;
pub mod structures;
pub mod units;
pub mod wire;

pub use combat::*;
pub use ids::*;
pub use ruleset_builder::{IntoRulesetUnit, RulesetBuilder, red_blue, red_blue_channel, red_land_sea, red_solo};
pub use rulesets::*;
pub use structures::industrial_complex;
pub use units::*;
pub use wire::*;

use crate::action::{BattleKind, PendingBattle};
use crate::domain::api::openapi_gen::{Territory, TerritoryKind};
use crate::domain::catalog::{CatalogResolved, Catalogs, TerritoryDef, TerritoryId};

/// Build a [`PendingBattle`] from catalogs for test assertions (wire encoding stays id-based).
pub fn pending_battle<'a>(catalogs: &'a Catalogs, territory: impl Into<TerritoryId>, kind: BattleKind) -> PendingBattle<'a> {
    PendingBattle::new(TerritoryDef::expect_from_wire(catalogs, &territory.into()), kind)
}

/// Trivial pending battle for test assertions.
pub fn trivial_pending_battle<'a>(catalogs: &'a Catalogs, territory: impl Into<TerritoryId>, kind: BattleKind) -> PendingBattle<'a> {
    PendingBattle::trivial(TerritoryDef::expect_from_wire(catalogs, &territory.into()), kind)
}

/// Static land territory stub for unit tests that have no catalogs (battle-order tables, etc.).
pub fn stub_land_territory(id: u16) -> TerritoryDef<'static> {
    let wire = Box::leak(Box::new(Territory::land(format!("T{id}"), 0, 0u16)));
    TerritoryDef::from_parts(TerritoryId::new(id), wire.name(), TerritoryKind::Land, None, 0, &[], wire)
}
