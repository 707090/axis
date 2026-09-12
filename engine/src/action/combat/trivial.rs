//! Auto-resolve pending battles that have no real fight (trivial takeovers / transport sinks).

use crate::action::combat::CombatError;
use crate::action::combat::battle_order::resolvable_battles;
use crate::action::combat::decision::capture_territory;
use crate::action::phase::{BattleKind, PendingBattle};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::board_layer::BoardLayer;
use crate::domain::catalog::TerritoryDef;
use crate::domain::stack::{BattleSide, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;

/// Apply outcomes for one trivial pending battle without opening an [`ActiveBattle`](crate::domain::combat::ActiveBattle).
pub fn resolve_trivial_battle<'a>(state: &mut GameState<'a>, _board: &BoardTopology, battle: PendingBattle<'a>) -> Result<(), CombatError> {
    debug_assert!(battle.trivial, "resolve_trivial_battle called for non-trivial pending battle");
    let territory = battle.territory;

    match battle.kind {
        BattleKind::StrategicBombing => Err(CombatError::NotContested(territory.id)),
        BattleKind::Amphibious => {
            debug_assert!(territory.kind == TerritoryKind::Land);
            resolve_trivial_land(state, territory)
        }
        BattleKind::Regular => match territory.kind {
            TerritoryKind::Land => resolve_trivial_land(state, territory),
            TerritoryKind::Sea => resolve_trivial_transport_sea(state, territory),
        },
    }
}

/// Drain every currently-resolvable trivial pending battle (battle-order aware).
pub fn drain_resolvable_trivial_battles<'a>(state: &mut GameState<'a>, board: &BoardTopology) -> Result<(), CombatError> {
    loop {
        let pending = state.pending_battles(board);
        let trivial: Vec<PendingBattle<'a>> = resolvable_battles(&pending).into_iter().filter(|b| b.trivial).collect();
        if trivial.is_empty() {
            return Ok(());
        }
        for battle in trivial {
            resolve_trivial_battle(state, board, battle)?;
        }
    }
}

fn resolve_trivial_land<'a>(state: &mut GameState<'a>, territory: TerritoryDef<'a>) -> Result<(), CombatError> {
    destroy_defending_aaa(state, territory)?;
    let stacks = state.board.fighting_stacks_at(territory.id);
    debug_assert!(
        !stacks.filter_units(BattleSide::defending(state.current_power)).has_any(),
        "trivial land resolve left defenders in {territory:?}"
    );
    if stacks.filter_units(BattleSide::attacking(state.current_power) & UnitDomain::Land).has_any() {
        capture_territory(state, territory)?;
    }
    Ok(())
}

/// 1942 2e: AAA guns in a taken territory are destroyed, not captured.
fn destroy_defending_aaa<'a>(state: &mut GameState<'a>, territory: TerritoryDef<'a>) -> Result<(), CombatError> {
    let attacker = state.current_power();
    let aaa: Vec<UnitStack<'a>> =
        state.board.fighting_stacks_at(territory.id).filter_units(BattleSide::defending(attacker) & UnitAbilityTag::AntiAircraft).cloned().collect();
    for stack in aaa {
        for layer in [BoardLayer::Default, BoardLayer::Beaches] {
            if state.board.stacks_in_layer(layer, territory.id).iter().any(|s| s.same_unit_identity(&stack)) {
                state.board.remove_matching_in_layer(layer, territory.id, &stack).map_err(|_| CombatError::BadCasualties)?;
                break;
            }
        }
    }
    Ok(())
}

fn resolve_trivial_transport_sea<'a>(state: &mut GameState<'a>, territory: TerritoryDef<'a>) -> Result<(), CombatError> {
    let attacker = state.current_power();
    // TODO(docs/backlog/backend/trivial-pending-battles.md): Passive + cargo carrier is 1942
    // rules overfitting for "transport" — prefer an edition-generic combat-role model.
    let transports: Vec<UnitStack<'a>> = state
        .board
        .stacks_in(territory.id)
        .filter_units(BattleSide::defending(attacker))
        .filter(|s| s.unit.has_ability(UnitAbilityTag::Passive) && s.unit.cargo_profile().is_some())
        .cloned()
        .collect();
    for stack in transports {
        state.board.remove_matching_in_layer(BoardLayer::Default, territory.id, &stack).map_err(|_| CombatError::BadCasualties)?;
    }
    Ok(())
}
