use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{UnitStack, UnitStacks};
use crate::domain::state::GameState;

use crate::domain::combat::CombatError;
use crate::domain::territory_status;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrder<'a> {
    Press,
    Retreat(TerritoryDef<'a>),
}

/// Validate press/retreat order (no casualty assignment — that is a prior phase).
pub fn validate(state: &GameState<'_>, board: &BoardTopology<'_>, order: AttackOrder<'_>) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;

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
    board: &BoardTopology<'_>,
    territory: TerritoryId,
    destination: TerritoryDef<'_>,
    attacker_stacks: impl Iterator<Item = &'a UnitStack<'a>>,
) -> Result<(), CombatError> {
    if !board.is_adjacent(territory, destination.id) {
        return Err(CombatError::InvalidRetreat(destination.id));
    }

    if !state.turn_history.valid_retreat_destination(territory, destination.id) {
        return Err(CombatError::InvalidRetreat(destination.id));
    }

    // Sea retreats require the destination to have been friendly at turn start (no enemy
    // surface warships then). Live-board friendliness is wrong: an earlier battle this turn
    // can clear a zone that was hostile at the start. Land destinations keep the attack-source
    // + adjacency rules only.
    if destination.kind == TerritoryKind::Sea && !state.turn_history.sea_was_friendly_at_turn_start(destination.id) {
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
pub fn legal_retreat_destinations(state: &GameState<'_>, board: &BoardTopology<'_>) -> Vec<TerritoryId> {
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
    for &destination in board.neighbors(territory) {
        if validate_retreat(state, board, territory, destination, overland.iter()).is_ok() {
            destinations.push(destination.id);
        }
    }
    destinations
}

/// Clear hit buckets before the next combat round.
pub fn begin_next_round(battle: &mut ActiveBattle<'_>) {
    battle.attacker_hits.clear();
    battle.defender_hits.clear();
}

/// Move Default-layer (overland) attackers from the active battle territory to an adjacent retreat destination.
/// Beached attackers on [`crate::domain::stack::BoardLayer::Beaches`] stay in place.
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
        state.board.add_stack(destination, stack).map_err(|_| CombatError::BadCasualties)?;
    }
    Ok(())
}

/// Take control of land after a successful land conquest / trivial takeover / blitz hop.
///
/// Ally originals are liberated back to their owner when that power's capital is free; otherwise
/// the active power captures for itself. Liberating a capital immediately reverts that power's
/// other originals held by friendly powers. Enemy capitals transfer unspent IPCs to the conqueror.
pub fn capture_territory<'a>(
    control: &mut BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    ipc: &mut [u16],
    current: PowerDef<'a>,
    territory: TerritoryDef<'a>,
) -> Result<(), CombatError> {
    use crate::domain::api::openapi_gen::{TerritoryKind, TerritoryTrait};

    if territory.kind != TerritoryKind::Land {
        return Ok(());
    }

    let Some(original) = territory.original_owner else {
        // Neutral original — conquer for the active power (no capital IPC).
        control.insert(territory, current);
        return Ok(());
    };

    let is_capital = territory.has_trait(TerritoryTrait::Capital);
    if original.alliance == current.alliance {
        // Liberate when taking the capital itself, or when the original controller's capital is free.
        // Otherwise capture for yourself while their capital remains enemy-held (1942 2e p.19).
        if is_capital {
            control.insert(territory, original);
            revert_friendly_held_originals(control, original);
        } else if capital_controlled_by_original_owner(control, original) {
            control.insert(territory, original);
        } else {
            control.insert(territory, current);
        }
    } else {
        // Enemy original (including enemy capital): conquer.
        if is_capital {
            let stolen = *ipc.get(original.id.as_usize()).expect("valid power has IPC wallet");
            *ipc.get_mut(original.id.as_usize()).expect("valid power has IPC wallet") = 0;
            let wallet = ipc.get_mut(current.id.as_usize()).expect("valid power has IPC wallet");
            *wallet = wallet.saturating_add(stolen);
        }
        control.insert(territory, current);
    }
    Ok(())
}

fn capital_controlled_by_original_owner<'a>(control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>, power: PowerDef<'a>) -> bool {
    use crate::domain::api::openapi_gen::TerritoryTrait;
    let Some(capital) = control
        .keys()
        .copied()
        .find(|territory| territory.has_trait(TerritoryTrait::Capital) && territory.original_owner.is_some_and(|owner| owner.id == power.id))
    else {
        return true;
    };
    territory_status::owner(control, capital.id) == Some(power)
}

/// When a capital is liberated, originals of that power held by friendly powers revert immediately.
fn revert_friendly_held_originals<'a>(control: &mut BTreeMap<TerritoryDef<'a>, PowerDef<'a>>, power: PowerDef<'a>) {
    for (territory, controller) in control.iter_mut() {
        if territory.original_owner.is_some_and(|owner| owner.id == power.id) && controller.alliance == power.alliance {
            *controller = power;
        }
    }
}
