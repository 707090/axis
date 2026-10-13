use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{Catalogs, Power, PowerId, Territory, TerritoryId};
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::stack::{BoardLayer, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;

use crate::domain::combat::CombatError;
use crate::domain::territory_status;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrder {
    Press,
    /// `None` = air-only in-place retreat (Retreated overlay). `Some` = land/sea move to that territory.
    Retreat(Option<TerritoryId>),
}

/// Validate press/retreat order (no casualty assignment — that is a prior phase).
pub fn validate(state: &GameState, board: &BoardTopology, order: AttackOrder) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;

    if let AttackOrder::Retreat(destination) = order {
        let territory = battle.territory;
        // Land/sea on Default only — air does not retreat with them (1942 2e Condition B).
        let attackers: Vec<_> = state.active_battle_default_attacker_stacks().cloned().collect();
        let nonair: Vec<_> = attackers.filter_units(&state.catalogs, !UnitDomain::Air).cloned().collect();
        match destination {
            None => {
                if !nonair.is_empty() {
                    return Err(CombatError::LandSeaUnitsRequireRetreatDestination);
                }
                if !attackers.filter_units(&state.catalogs, UnitDomain::Air).has_any() {
                    return Err(CombatError::NoUnitsToRetreat(None));
                }
            }
            Some(destination) => {
                if nonair.is_empty() {
                    return Err(CombatError::NoUnitsToRetreat(Some(destination)));
                }
                validate_retreat_location(state, board, territory, destination, nonair.iter())?;
            }
        }
    }
    Ok(())
}

fn validate_retreat_location<'a>(
    state: &GameState,
    board: &BoardTopology,
    territory: TerritoryId,
    destination: TerritoryId,
    attacker_stacks: impl Iterator<Item = &'a UnitStack>,
) -> Result<(), CombatError> {
    if !board.is_adjacent(territory, destination) {
        return Err(CombatError::InvalidRetreat(destination));
    }

    if !state.turn_history.valid_retreat_destination(territory, destination) {
        return Err(CombatError::InvalidRetreat(destination));
    }

    // Sea retreats require the destination to have been friendly at turn start (no enemy
    // surface warships then). Live-board friendliness is wrong: an earlier battle this turn
    // can clear a zone that was hostile at the start. Land destinations keep the attack-source
    // + adjacency rules only.
    let destination_territory = state.catalogs.expect_territory(destination);
    if destination_territory.kind == TerritoryKind::Sea && !state.turn_history.sea_was_friendly_at_turn_start(destination) {
        return Err(CombatError::InvalidRetreat(destination));
    }

    // Canal control is not re-checked here. Retreat destinations are combat-move attack
    // sources, so a canal hop can appear only if that travel was already legal (friendly
    // side control at turn start). Territory control does not change during combat.

    for stack in attacker_stacks {
        if !state.catalogs.expect_unit(stack.unit).domain.allowed_on(destination_territory.kind) {
            return Err(CombatError::InvalidRetreat(destination));
        }
    }
    Ok(())
}

/// Legal retreat options for the attacker combat decision.
///
/// Each entry is either `Some(territory)` (Default-layer land/sea move to an attack source) or
/// `None` (air-only in-place retreat onto the Retreated overlay). Empty outside
/// [`TurnPhase::Combat`] with [`CombatStep::AttackerDecision`], or when no option is legal.
pub fn legal_retreat_destinations(state: &GameState, board: &BoardTopology) -> Vec<Option<TerritoryId>> {
    if !matches!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AttackerDecision
        }
    ) {
        return Vec::new();
    }
    let Some(battle) = state.active_battle.as_ref() else {
        return Vec::new();
    };
    let attackers: Vec<_> = state.active_battle_default_attacker_stacks().cloned().collect();
    let nonair: Vec<_> = attackers.filter_units(&state.catalogs, !UnitDomain::Air).cloned().collect();
    if nonair.is_empty() {
        if attackers.filter_units(&state.catalogs, UnitDomain::Air).has_any() {
            return vec![None];
        }
        return Vec::new();
    }

    let territory = battle.territory;
    let mut destinations = Vec::new();
    for &destination in board.neighbors(territory) {
        if validate_retreat_location(state, board, territory, destination, nonair.iter()).is_ok() {
            destinations.push(Some(destination));
        }
    }
    destinations
}

/// Clear hit buckets before the next combat round.
pub fn begin_next_round(battle: &mut ActiveBattle) {
    battle.attacker_hits.clear();
    battle.defender_hits.clear();
}

/// Retreat Default-layer attackers: land/sea to `destination` when `Some`, attacking air onto
/// [`BoardLayer::Retreated`] in place. Beached attackers on [`BoardLayer::Beaches`] stay put.
/// `destination == None` is air-only (no land/sea to move).
pub fn retreat_attackers<'a>(state: &mut GameState, destination: Option<TerritoryId>) -> Result<(), CombatError> {
    let battle_territory = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?.territory;
    let attackers: Vec<_> = state.active_battle_default_attacker_stacks().cloned().collect();
    let nonair_to_retreat = attackers.filter_units(&state.catalogs, !UnitDomain::Air).collect_stacks();
    let air_to_retreat = attackers.filter_units(&state.catalogs, UnitDomain::Air).collect_stacks();
    match destination {
        None => {
            if !nonair_to_retreat.is_empty() {
                return Err(CombatError::LandSeaUnitsRequireRetreatDestination);
            }
            if air_to_retreat.is_empty() {
                return Err(CombatError::NoUnitsToRetreat(None));
            }
        }
        Some(destination) => {
            if nonair_to_retreat.is_empty() {
                return Err(CombatError::NoUnitsToRetreat(Some(destination)));
            }
            let destination = *state.catalogs.expect_territory(destination);
            for stack in nonair_to_retreat {
                state.remove_matching_in_active_battle(&stack)?;
                state.board.add_stack(&state.catalogs, destination, stack).map_err(|_| CombatError::InvalidUnitMovement)?;
            }
        }
    }
    let battle_territory = *state.catalogs.expect_territory(battle_territory);
    for stack in air_to_retreat {
        state
            .board
            .transfer_stack_board_layer(&state.catalogs, battle_territory, BoardLayer::Default, BoardLayer::Retreated, stack)
            .map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    Ok(())
}

/// Take control of land after a successful land conquest / trivial takeover / blitz hop.
///
/// Ally originals are liberated back to their owner when that power's capital is free; otherwise
/// the active power captures for itself. Liberating a capital immediately reverts that power's
/// other originals held by friendly powers. Enemy capitals transfer unspent IPCs to the conqueror.
pub fn capture_territory(
    control: &mut BTreeMap<TerritoryId, PowerId>,
    ipc: &mut BTreeMap<crate::domain::catalog::PowerId, u16>,
    current: Power,
    territory: Territory,
    catalogs: &Catalogs,
) -> Result<(), CombatError> {
    use crate::domain::api::openapi_gen::{TerritoryKind, TerritoryTrait};

    if territory.kind != TerritoryKind::Land {
        return Ok(());
    }

    let Some(original) = territory.original_owner else {
        // Neutral original — conquer for the active power (no capital IPC).
        control.insert(territory.id, current.id);
        return Ok(());
    };

    let is_capital = territory.has_trait(TerritoryTrait::Capital);
    if original.alliance == current.alliance {
        // Liberate when taking the capital itself, or when the original controller's capital is free.
        // Otherwise capture for yourself while their capital remains enemy-held (1942 2e p.19).
        if is_capital {
            control.insert(territory.id, original.id);
            revert_friendly_held_originals(control, original, catalogs);
        } else if capital_controlled_by_original_owner(control, original, catalogs) {
            control.insert(territory.id, original.id);
        } else {
            control.insert(territory.id, current.id);
        }
    } else {
        // Enemy original (including enemy capital): conquer.
        if is_capital {
            let stolen = *ipc.get(&original.id).expect("valid power has IPC wallet");
            *ipc.get_mut(&original.id).expect("valid power has IPC wallet") = 0;
            let wallet = ipc.get_mut(&current.id).expect("valid power has IPC wallet");
            *wallet = wallet.saturating_add(stolen);
        }
        control.insert(territory.id, current.id);
    }
    Ok(())
}

fn capital_controlled_by_original_owner(control: &BTreeMap<TerritoryId, PowerId>, power: Power, catalogs: &Catalogs) -> bool {
    use crate::domain::api::openapi_gen::TerritoryTrait;
    let Some(capital) = control
        .keys()
        .map(|&id| catalogs.expect_territory(id))
        .find(|territory| territory.has_trait(TerritoryTrait::Capital) && territory.original_owner.is_some_and(|owner| owner.id == power.id))
    else {
        return true;
    };
    territory_status::owner(control, capital.id) == Some(power.id)
}

/// When a capital is liberated, originals of that power held by friendly powers revert immediately.
fn revert_friendly_held_originals(control: &mut BTreeMap<TerritoryId, PowerId>, power: Power, catalogs: &Catalogs) {
    for (&territory, controller) in control.iter_mut() {
        let original_owner = catalogs.expect_territory(territory).original_owner;
        if original_owner.is_some_and(|owner| owner.id == power.id) && catalogs.expect_power(*controller).alliance == power.alliance {
            *controller = power.id;
        }
    }
}
