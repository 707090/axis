use crate::action::TurnPhase;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{CatalogResolved, Catalogs, TerritoryDef, TerritoryId};
use crate::domain::combat::BattleSide;
use crate::domain::stack::{LayeredUnitStacks, UnitStack, UnitStacks};
use crate::domain::state::GameState;

use super::CombatError;
use super::casualties;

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
    casualties: &LayeredUnitStacks<'_>,
    order: AttackOrder<'_>,
) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    let hits = battle.defender_hits.clone();
    let flat = casualties.flattened();
    casualties::validate_attacker(battle_stacks, state.current_power(), &hits, &flat)?;

    if let AttackOrder::Retreat(destination) = order {
        let territory = battle.territory.id;
        let overland: Vec<_> = state.active_battle_default_attacker_stacks().cloned().collect();
        if overland.is_empty() {
            return Err(CombatError::InvalidRetreat(destination.id));
        }
        validate_retreat(state, board, territory, destination, overland.iter())?;
    }
    Ok(())
}

fn validate_retreat<'a>(
    state: &GameState<'_>,
    board: &BoardTopology,
    territory: TerritoryId,
    destination: TerritoryDef<'_>,
    attacker_stacks: impl Iterator<Item = &'a UnitStack<'a>>,
) -> Result<(), CombatError> {
    if !board.neighbors(territory).contains(&destination.id) {
        return Err(CombatError::InvalidRetreat(destination.id));
    }

    if !state.turn_history.valid_retreat_destination(territory, destination.id) {
        return Err(CombatError::InvalidRetreat(destination.id));
    }

    // Canal control is not re-checked here. Retreat destinations are combat-move attack
    // sources, so a canal hop can appear only if that travel was already legal (friendly
    // side control at turn start). Territory control does not change during combat.

    for stack in attacker_stacks {
        if !stack.unit.domain.allowed_on(destination.kind) {
            return Err(CombatError::InvalidRetreat(destination.id));
        }
    }
    Ok(())
}

/// Adjacent attack-source territories that Default-layer attackers may retreat to.
///
/// Empty outside [`TurnPhase::CombatAttackerDecision`], when no overland attackers remain,
/// or when no destination passes [`validate_retreat`].
pub fn legal_retreat_destinations(state: &GameState<'_>, board: &BoardTopology, catalogs: &Catalogs) -> Vec<TerritoryId> {
    if state.phase != TurnPhase::CombatAttackerDecision {
        return Vec::new();
    }
    let Some(battle) = state.active_battle.as_ref() else {
        return Vec::new();
    };
    let overland: Vec<_> = state.active_battle_default_attacker_stacks().cloned().collect();
    if overland.is_empty() {
        return Vec::new();
    }

    let territory = battle.territory.id;
    let mut destinations = Vec::new();
    for &neighbor_id in board.neighbors(territory) {
        let Ok(destination) = TerritoryDef::from_wire(catalogs, &neighbor_id) else {
            continue;
        };
        if validate_retreat(state, board, territory, destination, overland.iter()).is_ok() {
            destinations.push(neighbor_id);
        }
    }
    destinations
}

/// Validate and apply attacker casualties for the decision step.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    battle_stacks: &[UnitStack<'a>],
    casualties: &LayeredUnitStacks<'a>,
    order: AttackOrder<'_>,
) -> Result<(), CombatError> {
    validate(state, board, battle_stacks, casualties, order)?;
    casualties::remove_casualties(state, casualties, BattleSide::Attacker)?;
    Ok(())
}

/// Bump the battle round and clear hit buckets before the next combat round.
pub fn begin_next_round(state: &mut GameState<'_>) -> Result<(), CombatError> {
    let battle = state.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
    battle.round = battle.round.saturating_add(1);
    battle.attacker_hits.clear();
    battle.defender_hits.clear();
    Ok(())
}

/// Move Default-layer (overland) attackers from the active battle territory to an adjacent retreat destination.
/// Beached attackers on [`crate::domain::BoardLayer::Beaches`] stay in place.
pub fn retreat_attackers<'a>(state: &mut GameState<'a>, destination: TerritoryDef<'a>) -> Result<(), CombatError> {
    let mut to_move = UnitStacks::new();
    for stack in state.active_battle_default_attacker_stacks() {
        to_move.push(stack.clone());
    }
    if to_move.is_empty() {
        return Err(CombatError::InvalidRetreat(destination.id));
    }
    for stack in to_move {
        state.remove_matching_in_active_battle(&stack)?;
        state.add_stack(destination, stack).map_err(|_| CombatError::BadCasualties)?;
    }
    Ok(())
}

/// Flip land control to the current power; steal capital IPC when applicable.
pub fn capture_territory<'a>(state: &mut GameState<'a>, territory: TerritoryDef<'a>) -> Result<(), CombatError> {
    use crate::domain::api::openapi_gen::{TerritoryKind, TerritoryTrait};

    if territory.kind != TerritoryKind::Land {
        return Ok(());
    }
    if territory.has_trait(TerritoryTrait::Capital) {
        if let Some(capital) = territory.original_owner {
            let stolen = state.ipc_of(capital);
            *state.ipc_mut_of(capital) = 0;
            let wallet = state.ipc_mut_of(state.current_power());
            *wallet = wallet.saturating_add(stolen);
        }
    }
    state.control.insert(territory, state.current_power());
    Ok(())
}
