use crate::domain::catalog::PowerDef;
use crate::domain::combat::{BattleSide, with_active_submersible};
use crate::domain::stack::{LayeredUnitStacks, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;

use super::CombatError;

/// Validates that every stack in `selection` can be taken from the eligible submerge set.
pub fn validate(battle_stacks: &[UnitStack<'_>], current_power: PowerDef<'_>, selection: &LayeredUnitStacks<'_>, side: BattleSide) -> Result<(), CombatError> {
    let flat = selection.flattened();
    let mut eligible = battle_stacks.filter_units(side.relative_to(current_power) & with_active_submersible(battle_stacks, current_power)).collect_stacks();
    for stack in flat.iter() {
        eligible.take_unit(stack).map_err(|_| CombatError::InvalidSubmerge)?;
    }
    Ok(())
}

/// Validate and move selected stacks from their source layers into the Submerged board layer.
pub fn apply<'a>(state: &mut GameState<'a>, battle_stacks: &[UnitStack<'a>], selection: &LayeredUnitStacks<'a>, side: BattleSide) -> Result<(), CombatError> {
    validate(battle_stacks, state.current_power(), selection, side)?;
    for (layer, stacks) in selection.iter() {
        for stack in stacks.iter() {
            state.move_to_submerged_in_active_battle(*layer, stack.clone()).map_err(|err| match err {
                CombatError::NoActiveBattle => CombatError::NoActiveBattle,
                _ => CombatError::InvalidSubmerge,
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::action::TurnPhase;
    use crate::domain::api::convert::wire_stack_new;
    use crate::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::board_layer::BoardLayer;
    use crate::domain::catalog::{PowerId, TerritoryId};
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{resolve_combat, select_attacker_submerge_stack, select_defender_submerge_stack};

    #[test]
    fn submerge_moves_units_to_submerged_layer_and_restores_them() {
        const SUB: u16 = 0;
        const SEA: u16 = 0;
        const SHORE: u16 = 1;

        let loaded = LoadedRuleset::from_parts(
            "submerge",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Submarine",
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
            )],
            vec![Territory::sea("Sea Zone"), Territory::land("Shore", 1, RED)],
            vec![],
            vec![(SEA, SHORE)],
            vec![(SEA, wire_stack_new(RED, SUB, 2)), (SEA, wire_stack_new(BLUE, SUB, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("sea battle with subs");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;

        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(SEA))).unwrap();
        assert_eq!(state.phase, TurnPhase::CombatAttackerSubmerge);

        state.play_wire(catalogs, ruleset, &select_attacker_submerge_stack(RED, SUB, 2)).unwrap();
        assert!(state.stacks_in(TerritoryId::new(SEA)).iter().all(|s| s.power.id != PowerId::new(RED)));
        assert_eq!(
            state.stacks_in_layer(BoardLayer::Submerged, TerritoryId::new(SEA)).iter().map(|s| s.count).sum::<u16>(),
            2
        );

        state.play_wire(catalogs, ruleset, &select_defender_submerge_stack(BLUE, SUB, 1)).unwrap();

        // Sole pending battle ended → clear_combat_overlays merges Submerged into Default.
        assert!(state.active_battle.is_none());
        assert!(state.stacks_in_layer(BoardLayer::Submerged, TerritoryId::new(SEA)).is_empty());
        let red_total: u16 = state.stacks_in(TerritoryId::new(SEA)).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum();
        let blue_total: u16 = state.stacks_in(TerritoryId::new(SEA)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum();
        assert_eq!(red_total, 2);
        assert_eq!(blue_total, 1);
    }
}
