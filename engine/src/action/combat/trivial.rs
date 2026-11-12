//! Auto-resolve pending battles that have no real fight (trivial takeovers / transport sinks).

use crate::domain::catalog::Resolve;
use crate::domain::catalog::TerritoryId;
use crate::domain::stack::{BattleSide, BoardLayer, UnitStack, UnitStackSlice};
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
