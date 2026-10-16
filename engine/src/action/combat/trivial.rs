//! Auto-resolve pending battles that have no real fight (trivial takeovers / transport sinks).

use crate::action::combat::decision::capture_territory;
use crate::domain::PendingBattle;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{PowerId, Territory, TerritoryId};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::rules::Rules;
use crate::domain::stack::{BattleSide, BoardLayer, BoardPlacements, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;

pub fn destroy_defenseless_units(state: &mut GameState, territory: TerritoryId) -> bool {
    if state
        .board
        .fighting_stacks_at(territory)
        .filter_units(&state.rules, BattleSide::attacking(state.current_power))
        .any(|stack| stack.unit.resolve(&state.rules).stats.attack != 0)
    {
        if state
            .board
            .fighting_stacks_at(territory)
            .filter_units(&state.rules, BattleSide::defending(state.current_power))
            .any(|stack| stack.unit.resolve(&state.rules).stats.defense != 0)
        {
            false
        } else {
            let mut destroyed_at_least_one = false;
            for layer in [BoardLayer::Default, BoardLayer::Beaches] {
                let defenseless_stacks: Vec<UnitStack> = state
                    .board
                    .stacks_in_layer(layer, territory)
                    .filter_units(&state.rules, BattleSide::defending(state.current_power))
                    .filter(|stack| stack.unit.resolve(&state.rules).stats.defense == 0)
                    .cloned()
                    .collect();
                for defenseless_stack in defenseless_stacks {
                    if state.board.remove_matching_in_layer(layer, territory, &defenseless_stack).is_err() {
                        debug_assert!(false, "We should always be able to remove stacks from the board we just queried from it")
                    }
                    destroyed_at_least_one = true;
                }
            }
            destroyed_at_least_one
        }
    } else {
        false
    }
}

/// Apply outcomes for one trivial pending battle without opening an [`ActiveBattle`](crate::domain::active_battle::ActiveBattle).
pub fn resolve_trivial_battle(state: &mut GameState, battle: PendingBattle) -> Result<(), CombatError> {
    debug_assert!(battle.trivial, "resolve_trivial_battle called for non-trivial pending battle");
    let territory = *state.rules.board.expect_territory(battle.territory);
    let power = state.current_power();
    super::mark_participating_stacks_moved(&state.rules, &mut state.board, power, territory.id);

    match battle.kind {
        BattleKind::StrategicBombing => return Err(CombatError::NotContested(battle.territory)),
        BattleKind::Amphibious => {
            debug_assert!(territory.kind == TerritoryKind::Land);
            // Transport-only invading seas are part of a trivial amphibious assault: sink them and
            // mark each sea concluded so shore bombardment stays ineligible from those zones.
            for sea in state.invading_sea_zones(territory.id).collect::<Vec<_>>() {
                if state.is_trivial_transport_only_sea(sea) {
                    super::mark_participating_stacks_moved(&state.rules, &mut state.board, power, sea);
                    resolve_trivial_transport_sea(&state.rules, &mut state.board, state.current_power, sea)?;
                    state.turn_history.record_concluded_combat(sea);
                }
            }
            resolve_trivial_land(state, territory)?;
        }
        BattleKind::Regular => match territory.kind {
            TerritoryKind::Land => resolve_trivial_land(state, territory)?,
            TerritoryKind::Sea => resolve_trivial_transport_sea(&state.rules, &mut state.board, state.current_power, territory.id)?,
        },
    }
    // Match `end_battle`: every concluded Conduct Combat territory (including trivial takeovers /
    // transport sinks / amphibious captures) is recorded for bombardment and history.
    state.turn_history.record_concluded_combat(battle.territory);
    Ok(())
}

/// Drain every currently-resolvable trivial pending battle (battle-order aware).
pub fn drain_resolvable_trivial_battles(state: &mut GameState) -> Result<(), CombatError> {
    loop {
        let trivial: Vec<PendingBattle> = state.resolvable_battles().into_iter().filter(|b| b.trivial).collect();
        if trivial.is_empty() {
            return Ok(());
        }
        for battle in trivial {
            resolve_trivial_battle(state, battle)?;
        }
    }
}

fn resolve_trivial_land(state: &mut GameState, territory: Territory) -> Result<(), CombatError> {
    let attacker = state.current_power();
    destroy_defending_aaa(&state.rules, &mut state.board, attacker.id, territory.id)?;
    let stacks = state.board.fighting_stacks_at(territory.id);
    debug_assert!(
        !stacks.filter_units(&state.rules, BattleSide::defending(attacker.id)).has_any(),
        "trivial land resolve left defenders in {territory:?}"
    );
    if stacks.filter_units(&state.rules, BattleSide::attacking(attacker.id) & UnitDomain::Land).has_any() {
        let current = state.current_power();
        capture_territory(&mut state.control, &mut state.ipc, current, territory, &state.rules)?;
    }
    Ok(())
}

/// 1942 2e: AAA guns in a taken territory are destroyed, not captured.
fn destroy_defending_aaa(rules: &Rules, board: &mut BoardPlacements, attacker: PowerId, territory: TerritoryId) -> Result<(), CombatError> {
    let aaa: Vec<UnitStack> =
        board.fighting_stacks_at(territory).filter_units(rules, BattleSide::defending(attacker) & UnitAbilityTag::AntiAircraft).cloned().collect();
    for stack in aaa {
        for layer in [BoardLayer::Default, BoardLayer::Beaches] {
            if board.stacks_in_layer(layer, territory).iter().any(|s| s.same_unit_identity(&stack)) {
                board.remove_matching_in_layer(layer, territory, &stack).map_err(|_| CombatError::InvalidUnitMovement)?;
                break;
            }
        }
    }
    Ok(())
}

fn resolve_trivial_transport_sea(rules: &Rules, board: &mut BoardPlacements, attacker: PowerId, territory: TerritoryId) -> Result<(), CombatError> {
    let transports: Vec<UnitStack> = board
        .stacks_in(territory)
        .filter_units(rules, BattleSide::defending(attacker))
        .filter(|s| s.unit.resolve(&rules).is_1942_transport())
        .cloned()
        .collect();
    for stack in transports {
        board.remove_matching_in_layer(BoardLayer::Default, territory, &stack).map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    Ok(())
}
