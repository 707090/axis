use crate::api_convert::{self, AttackOrderWire};
use crate::catalog::TerritoryId;
use crate::combat::BattleSide;
use crate::ruleset::Ruleset;
use crate::stack::{UnitStack, UnitStacks};
use crate::state::GameState;
use crate::territory::{Territory, TerritoryKind, TerritoryTrait};

use super::casualties;
use super::error::{NextPhaseError, resolve_catalog_err};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrder<'a> {
    Press,
    Retreat(&'a Territory),
}

impl<'a> AttackOrder<'a> {
    pub fn resolve(
        ruleset: &'a Ruleset,
        order: &crate::openapi_gen::AttackOrder,
    ) -> Result<Self, NextPhaseError> {
        match api_convert::attack_order_from_openapi(order) {
            AttackOrderWire::Press => Ok(Self::Press),
            AttackOrderWire::Retreat(territory) => Ok(Self::Retreat(
                ruleset.territory(territory).map_err(resolve_catalog_err)?,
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

// TODO: Actually validating the destination for retreat requires knowing the paths of the units that attacked. Retreat is only possible to one of the territories in which one of the land or sea stacks attack from.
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

    for stack in state.stacks_in_side(territory, BattleSide::Attacker, state.current_power) {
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
    casualties::remove_casualties(state, ruleset, casualties, true)
}

/// Bump the battle round and clear hit buckets before the next combat round.
pub fn begin_next_round(state: &mut GameState<'_>) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_mut()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    battle.round = battle.round.saturating_add(1);
    battle.attacker_hits.clear();
    battle.defender_hits.clear();
    Ok(())
}

/// Move surface attackers from the battle territory to an adjacent retreat destination.
pub fn retreat_attackers<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    territory: TerritoryId,
    destination: TerritoryId,
) -> Result<(), NextPhaseError> {
    // Destination validity is checked in validate.
    let mut to_move = UnitStacks::new();
    for stack in state.stacks_in_side(territory, BattleSide::Attacker, state.current_power) {
        to_move.push(stack.clone());
    }

    for stack in to_move {
        state.remove_matching(ruleset, territory, &stack)?;
        state.add_stack(destination, stack);
    }
    Ok(())
}

/// Flip land control to the current power; steal capital IPC when applicable.
pub fn capture_territory(
    state: &mut GameState<'_>,
    ruleset: &Ruleset,
    territory: TerritoryId,
) -> Result<(), NextPhaseError> {
    let terr = ruleset.territory_at(territory);
    if terr.kind() != TerritoryKind::Land {
        return Ok(());
    }
    if terr.has_trait(TerritoryTrait::Capital) {
        if let Some(capital_power) = terr.original_owner() {
            let capital = ruleset.power_at(capital_power);
            let stolen = state.ipc_of(ruleset, capital);
            if let Some(wallet) = state.ipc.get_mut(ruleset.power_id(capital).as_usize()) {
                *wallet = 0;
            }
            if let Some(wallet) = state
                .ipc
                .get_mut(ruleset.power_id(state.current_power).as_usize())
            {
                *wallet = wallet.saturating_add(stolen);
            }
        }
    }
    if let Some(slot) = state.control.get_mut(territory.as_usize()) {
        *slot = Some(state.current_power);
    }
    Ok(())
}
