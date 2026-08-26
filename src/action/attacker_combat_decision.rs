use crate::ids::TerritoryId;
use crate::ruleset::Ruleset;
use crate::stack::UnitStack;
use crate::state::GameState;
use crate::territory::Territory;
use crate::dto::turn::AttackOrderIds;

use super::casualties;
use super::error::{resolve_catalog_err, NextPhaseError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrder<'a> {
    Press,
    Retreat(&'a Territory),
}

impl<'a> AttackOrder<'a> {
    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &AttackOrderIds,
    ) -> Result<Self, NextPhaseError> {
        match ids {
            AttackOrderIds::Press => Ok(Self::Press),
            AttackOrderIds::Retreat(territory_id) => Ok(Self::Retreat(
                ruleset
                    .territory(*territory_id)
                    .map_err(resolve_catalog_err)?,
            )),
        }
    }
}

/// Validate attacker casualties against defender hits, and retreat destination if retreating.
pub fn validate(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    casualties: &[UnitStack<'_>],
    order: AttackOrder<'_>,
) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    let hits = battle.defender_hits.clone();
    casualties::validate_attacker(state, ruleset, &hits, casualties)?;

    if let AttackOrder::Retreat(destination) = order {
        let territory = battle.territory;
        let dest_id = ruleset.territory_id(destination);
        validate_retreat(state, ruleset, territory, dest_id)?;
    }
    Ok(())
}

fn validate_retreat(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    territory: TerritoryId,
    destination: TerritoryId,
) -> Result<(), NextPhaseError> {
    let dest = ruleset.territory_at(destination);
    if !ruleset.board.neighbors(territory).contains(&destination) {
        return Err(NextPhaseError::InvalidRetreat(destination));
    }

    let power = state.current_power;
    for stack in state.stacks_in(territory) {
        if !std::ptr::eq(stack.power(), power) {
            continue;
        }
        if !stack.unit().domain.allowed_on(dest.kind()) {
            return Err(NextPhaseError::InvalidRetreat(destination));
        }
    }
    Ok(())
}

/// Validate and apply attacker casualties for the decision step.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    casualties: &[UnitStack<'a>],
    order: AttackOrder<'_>,
) -> Result<(), NextPhaseError> {
    validate(state, ruleset, casualties, order)?;
    state.remove_casualties(ruleset, casualties, true)
}
