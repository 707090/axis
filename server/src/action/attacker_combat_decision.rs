use crate::domain::api::openapi_gen::{TerritoryKind, TerritoryTrait};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{TerritoryDef, TerritoryId};
use crate::domain::combat::BattleSide;
use crate::domain::stack::{UnitStack, UnitStacks};
use crate::domain::state::GameState;

use super::casualties;
use super::error::NextPhaseError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrder<'a> {
    Press,
    Retreat(TerritoryDef<'a>),
}

/// Validate attacker casualties against defender hits, and retreat destination if retreating.
pub fn validate(
    state: &GameState<'_>,
    board: &BoardTopology,
    battle_stacks: &[UnitStack<'_>],
    casualties: &[UnitStack<'_>],
    order: AttackOrder<'_>,
) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    let hits = battle.defender_hits.clone();
    casualties::validate_attacker(battle_stacks, state.current_power, &hits, casualties)?;

    if let AttackOrder::Retreat(destination) = order {
        let territory = battle.territory.id;
        validate_retreat(
            board,
            territory,
            destination,
            BattleSide::Attacker.stacks_for_side(battle_stacks, state.current_power),
        )?;
    }
    Ok(())
}

// TODO: Actually validating the destination for retreat requires knowing the paths of the units that attacked. Retreat is only possible to one of the territories in which one of the land or sea stacks attack from.
fn validate_retreat<'a>(
    board: &BoardTopology,
    territory: TerritoryId,
    destination: TerritoryDef<'_>,
    attacker_stacks: impl Iterator<Item = &'a UnitStack<'a>>,
) -> Result<(), NextPhaseError> {
    if !board.neighbors(territory).contains(&destination.id) {
        return Err(NextPhaseError::InvalidRetreat(destination.id));
    }

    for stack in attacker_stacks {
        if !stack.unit.domain.allowed_on(destination.kind) {
            return Err(NextPhaseError::InvalidRetreat(destination.id));
        }
    }
    Ok(())
}

/// Validate and apply attacker casualties for the decision step.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    battle_stacks: &[UnitStack<'a>],
    casualties: &[UnitStack<'a>],
    order: AttackOrder<'_>,
) -> Result<(), NextPhaseError> {
    validate(state, board, battle_stacks, casualties, order)?;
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

/// Move surface attackers from the active battle map to an adjacent retreat destination.
pub fn retreat_attackers<'a>(
    state: &mut GameState<'a>,
    destination: TerritoryDef<'a>,
) -> Result<(), NextPhaseError> {
    let mut to_move = UnitStacks::new();
    for stack in state.active_battle_attacker_stacks() {
        to_move.push(stack.clone());
    }

    for stack in to_move {
        state.remove_matching_in_active_battle(&stack)?;
        state.add_stack(destination, stack);
    }
    Ok(())
}

/// Flip land control to the current power; steal capital IPC when applicable.
pub fn capture_territory<'a>(
    state: &mut GameState<'a>,
    territory: TerritoryDef<'a>,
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
    state.control.insert(territory, state.current_power);
    Ok(())
}
