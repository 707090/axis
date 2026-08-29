use crate::domain::api::openapi_gen::{UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{PowerDef, TerritoryDef, TerritoryId, UnitDef};
use crate::domain::combat::BattleSide;
use crate::domain::state::GameState;

// TODO: This is currently counting transports as surface warships when they do not count.
fn is_surface_warship(unit: UnitDef<'_>) -> bool {
    unit.domain == UnitDomain::Sea && !unit.has_ability(UnitAbilityTag::Submersible)
}

pub(crate) fn has_hostile_surface_warships(
    state: &GameState<'_>,
    territory_id: TerritoryId,
    power: PowerDef<'_>,
) -> bool {
    state
        .stacks_in_side(territory_id, BattleSide::Defender, power)
        .any(|stack| is_surface_warship(stack.unit))
}

/// Whether `territory` may be traversed by a unit of `unit`'s domain.
// TODO: Modify this function or add a new helper to facilitate tank blitz rules.
pub fn is_territory_passable(
    state: &GameState<'_>,
    territory: TerritoryDef<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
) -> bool {
    match unit.domain {
        UnitDomain::Air => true,
        UnitDomain::Land | UnitDomain::Sea => !state.is_territory_hostile(territory, power),
    }
}
