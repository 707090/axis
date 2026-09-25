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
use crate::domain::state::GameState;

/// Mark current-power land/sea stacks in this battle as spent-movement so they cannot Noncombat Move.
///
/// Walks every board layer at `territory` (Default, airspace, beaches, submerged). A sub that stays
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
    use crate::domain::api::convert::wire_stack_new;
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
    use crate::domain::stack::{BoardLayer, UnitStack};
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{UNIT_SUBMARINE, alliances_axis_allies, powers_red_blue};

    #[test]
    fn marks_submerged_stacks() {
        let loaded = LoadedRuleset::from_parts(
            "mark-submerged",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_SUBMARINE.clone()],
            vec![Territory::sea("Sea Zone")],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![(0u16, wire_stack_new(BLUE, 0u16, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("mark-submerged ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        let sea = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(0u16));
        let red = PowerDef::expect_from_wire(catalogs, &PowerId::new(RED));
        let sub = UnitDef::expect_from_wire(catalogs, &UnitId::new(0u16));
        state.board.add_stack_to_layer(BoardLayer::Submerged, sea, UnitStack::new(red, sub, 1)).unwrap();

        mark_participating_stacks_moved(&mut state.board, state.current_power(), TerritoryId::new(0u16));

        let submerged = state.board.stacks_in_layer(BoardLayer::Submerged, TerritoryId::new(0u16));
        assert_eq!(submerged.len(), 1);
        assert!(submerged[0].moved);
        assert!(!state.board.stacks_in(TerritoryId::new(0u16))[0].moved);
    }
}
