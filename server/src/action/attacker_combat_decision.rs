use crate::api_convert::{self, AttackOrderWire};
use crate::catalog::TerritoryId;
use crate::catalog::{Catalogs, TerritoryDef};
use crate::combat::BattleSide;
use crate::ruleset::Ruleset;
use crate::stack::{UnitStack, UnitStacks};
use crate::state::GameState;
use crate::territory::{TerritoryKind, TerritoryTrait};

use super::casualties;
use super::error::{NextPhaseError, resolve_catalog_err};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrder<'a> {
    Press,
    Retreat(TerritoryDef<'a>),
}

impl<'a> AttackOrder<'a> {
    pub fn resolve(
        catalogs: &'a Catalogs,
        order: &crate::openapi_gen::AttackOrder,
    ) -> Result<Self, NextPhaseError> {
        match api_convert::attack_order_from_openapi(order) {
            AttackOrderWire::Press => Ok(Self::Press),
            AttackOrderWire::Retreat(territory) => Ok(Self::Retreat(
                catalogs.territory(territory).map_err(resolve_catalog_err)?,
            )),
        }
    }
}

/// Validate attacker casualties against defender hits, and retreat destination if retreating.
pub fn validate(
    state: &GameState<'_>,
    catalogs: &Catalogs,
    ruleset: &Ruleset,
    casualties: &[UnitStack<'_>],
    order: AttackOrder<'_>,
) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    let hits = battle.defender_hits.clone();
    casualties::validate_attacker(state, catalogs, &hits, casualties)?;

    if let AttackOrder::Retreat(destination) = order {
        let territory = battle.territory.id;
        validate_retreat(state, ruleset, territory, destination)?;
    }
    Ok(())
}

// TODO: Actually validating the destination for retreat requires knowing the paths of the units that attacked. Retreat is only possible to one of the territories in which one of the land or sea stacks attack from.
fn validate_retreat(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    territory: TerritoryId,
    destination: TerritoryDef<'_>,
) -> Result<(), NextPhaseError> {
    if !ruleset.board.neighbors(territory).contains(&destination.id) {
        return Err(NextPhaseError::InvalidRetreat(destination.id));
    }

    for stack in state.stacks_in_side(territory, BattleSide::Attacker, state.current_power) {
        if !stack.unit().domain.allowed_on(destination.kind) {
            return Err(NextPhaseError::InvalidRetreat(destination.id));
        }
    }
    Ok(())
}

/// Validate and apply attacker casualties for the decision step.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    catalogs: &Catalogs,
    ruleset: &Ruleset,
    casualties: &[UnitStack<'a>],
    order: AttackOrder<'_>,
) -> Result<(), NextPhaseError> {
    validate(state, catalogs, ruleset, casualties, order)?;
    casualties::remove_casualties(state, casualties, true)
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
    territory: TerritoryId,
    destination: TerritoryId,
) -> Result<(), NextPhaseError> {
    let mut to_move = UnitStacks::new();
    for stack in state.stacks_in_side(territory, BattleSide::Attacker, state.current_power) {
        to_move.push(stack.clone());
    }

    for stack in to_move {
        state.remove_matching(territory, &stack)?;
        state.add_stack(destination, stack);
    }
    Ok(())
}

/// Flip land control to the current power; steal capital IPC when applicable.
pub fn capture_territory(
    state: &mut GameState<'_>,
    territory: TerritoryDef<'_>,
) -> Result<(), NextPhaseError> {
    if territory.kind != TerritoryKind::Land {
        return Ok(());
    }
    if territory.has_trait(TerritoryTrait::Capital) {
        if let Some(capital) = territory.original_owner {
            let stolen = state.ipc_of(capital);
            if let Some(wallet) = state.ipc.get_mut(capital.id.as_usize()) {
                *wallet = 0;
            }
            if let Some(wallet) = state.ipc.get_mut(state.current_power.id.as_usize()) {
                *wallet = wallet.saturating_add(stolen);
            }
        }
    }
    if let Some(slot) = state.control.get_mut(territory.id.as_usize()) {
        *slot = Some(state.current_power);
    }
    Ok(())
}
