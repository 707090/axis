pub mod bombard;
pub mod casualties;
pub mod decision;
pub mod roll;
pub mod strategic_bombing;
pub mod submerge;
pub mod trivial;

pub use casualties::{ValidatedCasualties, eligible_casualties};
pub use decision::{AttackOrder, legal_retreat_destinations};
pub use trivial::{drain_resolvable_trivial_battles, resolve_trivial_battle};

use crate::domain::catalog::{PowerDef, TerritoryId};
use crate::domain::stack::{BoardLayer, BoardPlacements};

/// Mark current-power land/sea stacks in this battle as spent-movement so they cannot Noncombat Move.
///
/// Walks every board layer at `territory` (Default, airspace, beaches, retreated). A sub that stays
/// and submerges still participated. Aircraft spend fuel instead of
/// [`crate::domain::stack::UnitStack::moved`] and are left unchanged. Defenders are not marked —
/// `moved` persists until that power's own turn ends.
pub(crate) fn mark_participating_stacks_moved(board: &mut BoardPlacements<'_>, power: PowerDef<'_>, territory: TerritoryId) {
    for layer in BoardLayer::ALL {
        let Some(stacks) = board.layer_mut(layer).get_mut(&territory) else {
            continue;
        };
        for stack in stacks.iter_mut() {
            if stack.power.id == power.id && !stack.spends_fuel() {
                stack.moved = true;
            }
        }
        stacks.consolidate();
    }
}

#[cfg(test)]
mod tests {
    use super::mark_participating_stacks_moved;
    use crate::domain::api::convert::test::wire_stack_new;
    use crate::domain::api::game_config::EngineGameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::catalogs::test::{UNIT_SUBMARINE, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::ids::test::*;
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
    use crate::domain::stack::{BoardLayer, UnitStack};
    use crate::domain::state::GameState;

    #[test]
    fn marks_submerged_stacks() {
        let game_config = EngineGameConfig::from_parts(
            "mark-submerged",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_SUBMARINE.unit.clone()],
            vec![Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![(0u16, wire_stack_new(BLUE, 0u16, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("mark-submerged ruleset");
        let catalogs = &game_config.catalogs;
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(catalogs, &ruleset);
        let sea = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(0u16));
        let red = PowerDef::expect_from_wire(catalogs, &PowerId::new(RED));
        let sub = UnitDef::expect_from_wire(catalogs, &UnitId::new(0u16));
        state.board.add_stack_to_layer(BoardLayer::Retreated, sea, UnitStack::new(red, sub, 1)).unwrap();

        let power = state.current_power();
        mark_participating_stacks_moved(&mut state.board, power, TerritoryId::new(0u16));

        let retreated = state.board.stacks_in_layer(BoardLayer::Retreated, TerritoryId::new(0u16));
        assert_eq!(retreated.len(), 1);
        assert!(retreated[0].moved);
        assert!(!state.board.stacks_in(TerritoryId::new(0u16))[0].moved);
    }
}
