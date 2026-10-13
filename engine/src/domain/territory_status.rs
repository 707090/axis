//! Territory control / friendliness / attackability relative to a power.
//!
//! These take an explicit control map and placements so callers that only have those
//! slices (e.g. [`TurnHistory::begin_turn`](super::turn_history::TurnHistory::begin_turn))
//! share the same rules as [`GameState`](super::state::GameState).

use crate::domain::catalog::Resolve;
use std::collections::BTreeMap;

use super::catalog::{Catalogs, Power, PowerId, Territory, TerritoryId};
use super::stack::{BattleSide, BoardPlacements, UnitStackSlice};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};

pub fn owner(control: &BTreeMap<TerritoryId, PowerId>, territory: TerritoryId) -> Option<PowerId> {
    control.get(&territory).copied()
}

/// Whether `territory` is currently controlled by `power` (exact power, not merely same alliance).
pub fn is_territory_owned_by(control: &BTreeMap<TerritoryId, PowerId>, territory: TerritoryId, power: Power) -> bool {
    owner(control, territory) == Some(power.id)
}

/// Whether `territory` is hostile to `to_power`.
///
/// On land, hostile means controlled by a power outside `to_power`'s alliance.
/// On sea, hostile means the zone contains non-[`Passive`](UnitAbilityTag::Passive) enemy units.
pub fn is_territory_hostile(
    control: &BTreeMap<TerritoryId, PowerId>,
    placements: &BoardPlacements,
    territory: Territory,
    to_power: Power,
    catalogs: &Catalogs,
) -> bool {
    match territory.kind {
        TerritoryKind::Land => owner(control, territory.id).is_some_and(|owner| owner.resolve(&catalogs).alliance != to_power.alliance),
        TerritoryKind::Sea => {
            placements.stacks_in(territory.id).filter_units(catalogs, BattleSide::defending(to_power.id) & !UnitAbilityTag::Passive).has_any()
        }
    }
}

/// Whether `territory` is friendly to `to_power`.
///
/// On land, friendly means controlled by a power in `to_power`'s alliance.
/// On sea, friendly is the complement of [`is_territory_hostile`]: the zone contains no
/// non-[`Passive`](UnitAbilityTag::Passive) enemy units.
pub fn is_territory_friendly(
    control: &BTreeMap<TerritoryId, PowerId>,
    placements: &BoardPlacements,
    territory: Territory,
    to_power: Power,
    catalogs: &Catalogs,
) -> bool {
    match territory.kind {
        TerritoryKind::Land => owner(control, territory.id).is_some_and(|owner| owner.resolve(&catalogs).alliance == to_power.alliance),
        TerritoryKind::Sea => !is_territory_hostile(control, placements, territory, to_power, catalogs),
    }
}

/// Whether `territory` contains enemy units that `to_power` may attack.
///
/// Unlike [`is_territory_hostile`], this only considers units present in the territory, including
/// [`Passive`](UnitAbilityTag::Passive) enemy units.
pub fn is_territory_attackable(placements: &BoardPlacements, territory: Territory, to_power: Power, catalogs: &Catalogs) -> bool {
    placements.stacks_in(territory.id).filter_units(catalogs, BattleSide::defending(to_power.id)).has_any()
}
