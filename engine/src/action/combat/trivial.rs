//! Auto-resolve pending battles that have no real fight (trivial takeovers / transport sinks).

use crate::action::combat::decision::capture_territory;
use crate::domain::PendingBattle;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::stack::{BattleSide, BoardLayer, BoardPlacements, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;

/// Apply outcomes for one trivial pending battle without opening an [`ActiveBattle`](crate::domain::active_battle::ActiveBattle).
pub fn resolve_trivial_battle<'a>(state: &mut GameState<'a>, board: &BoardTopology<'a>, battle: PendingBattle) -> Result<(), CombatError> {
    debug_assert!(battle.trivial, "resolve_trivial_battle called for non-trivial pending battle");
    let territory = board.territory(battle.territory);
    let power = state.current_power();
    super::mark_participating_stacks_moved(&mut state.board, power, territory.id);

    match battle.kind {
        BattleKind::StrategicBombing => Err(CombatError::NotContested(battle.territory)),
        BattleKind::Amphibious => {
            debug_assert!(territory.kind == TerritoryKind::Land);
            resolve_trivial_land(state, territory)
        }
        BattleKind::Regular => match territory.kind {
            TerritoryKind::Land => resolve_trivial_land(state, territory),
            TerritoryKind::Sea => {
                let attacker = state.current_power();
                resolve_trivial_transport_sea(&mut state.board, attacker, territory)
            }
        },
    }
}

/// Drain every currently-resolvable trivial pending battle (battle-order aware).
pub fn drain_resolvable_trivial_battles<'a>(state: &mut GameState<'a>, board: &BoardTopology<'a>) -> Result<(), CombatError> {
    loop {
        let trivial: Vec<PendingBattle> = state.resolvable_battles(board).into_iter().filter(|b| b.trivial).collect();
        if trivial.is_empty() {
            return Ok(());
        }
        for battle in trivial {
            if battle.kind == BattleKind::Amphibious {
                let land = board.territory(battle.territory);
                crate::action::movement::load::materialize_amphibious_unloads_for_land(state, land).map_err(|_| CombatError::InvalidUnitMovement)?;
            }
            resolve_trivial_battle(state, board, battle)?;
        }
    }
}

fn resolve_trivial_land<'a>(state: &mut GameState<'a>, territory: TerritoryDef<'a>) -> Result<(), CombatError> {
    let attacker = state.current_power();
    destroy_defending_aaa(&mut state.board, attacker, territory)?;
    let stacks = state.board.fighting_stacks_at(territory.id);
    debug_assert!(
        !stacks.filter_units(BattleSide::defending(attacker)).has_any(),
        "trivial land resolve left defenders in {territory:?}"
    );
    if stacks.filter_units(BattleSide::attacking(attacker) & UnitDomain::Land).has_any() {
        let current = state.current_power();
        capture_territory(&mut state.control, &mut state.ipc, current, territory)?;
    }
    Ok(())
}

/// 1942 2e: AAA guns in a taken territory are destroyed, not captured.
fn destroy_defending_aaa<'a>(board: &mut BoardPlacements<'a>, attacker: PowerDef<'a>, territory: TerritoryDef<'a>) -> Result<(), CombatError> {
    let aaa: Vec<UnitStack<'a>> =
        board.fighting_stacks_at(territory.id).filter_units(BattleSide::defending(attacker) & UnitAbilityTag::AntiAircraft).cloned().collect();
    for stack in aaa {
        for layer in [BoardLayer::Default, BoardLayer::Beaches] {
            if board.stacks_in_layer(layer, territory.id).iter().any(|s| s.same_unit_identity(&stack)) {
                board.remove_matching_in_layer(layer, territory.id, &stack).map_err(|_| CombatError::InvalidUnitMovement)?;
                break;
            }
        }
    }
    Ok(())
}

fn resolve_trivial_transport_sea<'a>(board: &mut BoardPlacements<'a>, attacker: PowerDef<'a>, territory: TerritoryDef<'a>) -> Result<(), CombatError> {
    let transports: Vec<UnitStack<'a>> =
        board.stacks_in(territory.id).filter_units(BattleSide::defending(attacker)).filter(|s| s.unit.is_1942_transport()).cloned().collect();
    for stack in transports {
        board.remove_matching_in_layer(BoardLayer::Default, territory.id, &stack).map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    Ok(())
}
