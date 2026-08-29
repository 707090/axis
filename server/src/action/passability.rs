use super::error::MovementError;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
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
) -> Result<(), MovementError> {
    let territory_id = territory.id;
    match unit.domain {
        UnitDomain::Land => match state.owner(territory_id) {
            Some(owner) if owner.alliance == power.alliance => Ok(()),
            _ => Err(MovementError::NotAllyControlled(territory_id)),
        },
        UnitDomain::Sea => {
            if let Some(owner) = state.owner(territory_id) {
                if owner.alliance != power.alliance {
                    return Err(MovementError::NotAllyControlled(territory_id));
                }
            }
            if has_hostile_surface_warships(state, territory_id, power) {
                Err(MovementError::HostileSurfaceWarships(territory_id))
            } else {
                Ok(())
            }
        }
        UnitDomain::Air => {
            if territory.kind == TerritoryKind::Land {
                match state.owner(territory_id) {
                    Some(owner) if owner.alliance == power.alliance => Ok(()),
                    _ => Err(MovementError::NotAllyControlled(territory_id)),
                }
            } else {
                // TODO: air units cannot pass neutral territories once neutral rules exist.
                Ok(())
            }
        }
    }
}
