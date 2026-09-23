//! Territory control / friendliness / attackability relative to a power.
//!
//! These take an explicit control map and placements so callers that only have those
//! slices (e.g. [`TurnHistory::begin_turn`](super::turn_history::TurnHistory::begin_turn))
//! share the same rules as [`GameState`](super::state::GameState).

use std::collections::BTreeMap;

use super::catalog::{PowerDef, TerritoryDef, TerritoryId};
use super::stack::{BattleSide, BoardPlacements, UnitStackSlice};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};

pub fn owner<'a>(control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>, territory: TerritoryId) -> Option<PowerDef<'a>> {
    control.get(&territory).copied()
}

/// Whether `territory` is currently controlled by `power` (exact power, not merely same alliance).
pub fn is_territory_owned_by<'a>(control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>, territory: TerritoryId, power: PowerDef<'a>) -> bool {
    owner(control, territory).is_some_and(|owner| owner.id == power.id)
}

/// Whether `territory` is hostile to `to_power`.
///
/// On land, hostile means controlled by a power outside `to_power`'s alliance.
/// On sea, hostile means the zone contains non-[`Passive`](UnitAbilityTag::Passive) enemy units.
pub fn is_territory_hostile<'a>(
    control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    placements: &BoardPlacements<'a>,
    territory: TerritoryDef<'a>,
    to_power: PowerDef<'a>,
) -> bool {
    match territory.kind {
        TerritoryKind::Land => owner(control, territory.id).is_some_and(|owner| owner.alliance != to_power.alliance),
        TerritoryKind::Sea => placements.stacks_in(territory.id).filter_units(BattleSide::defending(to_power) & !UnitAbilityTag::Passive).has_any(),
    }
}

/// Whether `territory` is friendly to `to_power`.
///
/// On land, friendly means controlled by a power in `to_power`'s alliance.
/// On sea, friendly is the complement of [`is_territory_hostile`]: the zone contains no
/// non-[`Passive`](UnitAbilityTag::Passive) enemy units.
pub fn is_territory_friendly<'a>(
    control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    placements: &BoardPlacements<'a>,
    territory: TerritoryDef<'a>,
    to_power: PowerDef<'a>,
) -> bool {
    match territory.kind {
        TerritoryKind::Land => owner(control, territory.id).is_some_and(|owner| owner.alliance == to_power.alliance),
        TerritoryKind::Sea => !is_territory_hostile(control, placements, territory, to_power),
    }
}

/// Whether `territory` contains enemy units that `to_power` may attack.
///
/// Unlike [`is_territory_hostile`], this only considers units present in the territory, including
/// [`Passive`](UnitAbilityTag::Passive) enemy units.
pub fn is_territory_attackable<'a>(placements: &BoardPlacements<'a>, territory: TerritoryDef<'a>, to_power: PowerDef<'a>) -> bool {
    placements.stacks_in(territory.id).filter_units(BattleSide::defending(to_power)).has_any()
}
