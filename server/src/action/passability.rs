use crate::domain::api::openapi_gen::{UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{PowerDef, TerritoryId, UnitDef};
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
