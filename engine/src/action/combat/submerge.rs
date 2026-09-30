use crate::domain::active_battle::ActiveBattle;
use crate::domain::catalog::PowerDef;
use crate::domain::combat::{BattleSide, with_active_submersible};
use crate::domain::stack::{BoardLayer, BoardPlacements, LayeredUnitStacks, UnitStackSlice, UnitStacks};

use crate::domain::combat::CombatError;

/// Move selected stacks from Default into the Retreated board layer (submerge).
pub fn apply<'a>(
    battle: &ActiveBattle<'a>,
    board: &mut BoardPlacements<'a>,
    current: PowerDef<'a>,
    selection: &LayeredUnitStacks<'a>,
    side: BattleSide,
) -> Result<(), CombatError> {
    if selection.iter().any(|(layer, stacks)| *layer != BoardLayer::Default && !stacks.is_empty()) {
        return Err(CombatError::InvalidSubmerge);
    }
    let Some(default_layer_selection) = selection.get(&BoardLayer::Default) else {
        return Ok(());
    };
    let territory = battle.territory;
    let battle_stacks = board.stacks_in_layer(BoardLayer::Default, territory.id);
    let mut submersibles: UnitStacks<'_> =
        battle_stacks.filter_units(side.relative_to(current) & with_active_submersible(battle_stacks, current)).collect_stacks();
    for stack in default_layer_selection.iter() {
        submersibles.take_unit(stack).map_err(|_| CombatError::InvalidSubmerge)?;
        board.transfer_stack_board_layer(territory, BoardLayer::Default, BoardLayer::Retreated, stack.clone()).map_err(|_| CombatError::InvalidSubmerge)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::domain::game_options::GameOptions;
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::apply;
    use crate::domain::api::convert::test::wire_stack_new;
    use crate::domain::api::convert::test::{resolve_combat, select_attacker_submerge_stack, select_defender_submerge_stack};
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryId, UnitDef, UnitId};
    use crate::domain::combat::BattleSide;
    use crate::domain::combat::CombatError;
    use crate::domain::phase::{CombatStep, TurnPhase};
    use crate::domain::stack::BoardLayer;
    use crate::domain::stack::{LayeredUnitStacks, UnitStack, UnitStacks};
    use crate::domain::state::GameState;
    use crate::random::test::TestCombatRng;

    #[test]
    fn rejects_submerge_selection_from_non_default_layer() {
        let mut rng = TestCombatRng::new();
        const SUB: u16 = 0;
        const SEA: u16 = 0;
        const SHORE: u16 = 1;

        let game_config = GameConfigBuilder::new("submerge-layer")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![Unit::new(
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
            )])
            .catalog_territories(vec![Territory::sea(), Territory::land(1, RED)])
            .edges([(SEA, SHORE)])
            .stacks([(SEA, wire_stack_new(RED, SUB, 1)), (SEA, wire_stack_new(BLUE, SUB, 1))])
            .expect_build("sea battle with subs");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatSelectBattle;
        state.play_wire(&catalogs, &ruleset, &GameOptions::default(), &resolve_combat(TerritoryId::new(SEA)), &mut rng).unwrap();

        let blue = PowerDef::expect_from_wire(&catalogs, &PowerId::new(BLUE));
        let sub = UnitDef::expect_from_wire(&catalogs, &UnitId::new(SUB));
        let selection = LayeredUnitStacks::from_layer(BoardLayer::Retreated, UnitStacks::single(UnitStack::new(blue, sub, 1)));

        let battle = state.active_battle.as_ref().expect("active battle");
        let current = state.current_power();
        assert_eq!(
            apply(battle, &mut state.board, current, &selection, BattleSide::Defender),
            Err(CombatError::InvalidSubmerge)
        );
    }

    #[test]
    fn submerge_moves_units_to_retreated_layer_and_restores_them() {
        let mut rng = TestCombatRng::new();
        const SUB: u16 = 0;
        const SEA: u16 = 0;
        const SHORE: u16 = 1;

        let game_config = GameConfigBuilder::new("submerge")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![Unit::new(
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
            )])
            .catalog_territories(vec![Territory::sea(), Territory::land(1, RED)])
            .edges([(SEA, SHORE)])
            .stacks([(SEA, wire_stack_new(RED, SUB, 2)), (SEA, wire_stack_new(BLUE, SUB, 1))])
            .expect_build("sea battle with subs");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();

        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatSelectBattle;
        state.play_wire(&catalogs, &ruleset, &GameOptions::default(), &resolve_combat(TerritoryId::new(SEA)), &mut rng).unwrap();
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::Submerge {
                    battleside: BattleSide::Attacker
                }
            }
        );

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameOptions::default(),
                &select_attacker_submerge_stack(RED, SUB, 2),
                &mut rng,
            )
            .unwrap();
        assert!(state.board.stacks_in(TerritoryId::new(SEA)).iter().all(|s| s.power.id != PowerId::new(RED)));
        let retreated = state.board.stacks_in_layer(BoardLayer::Retreated, TerritoryId::new(SEA));
        assert_eq!(retreated.iter().map(|s| s.count).sum::<u16>(), 2);
        assert!(retreated.iter().all(|s| s.moved), "a sub that stays and submerges still participated");

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameOptions::default(),
                &select_defender_submerge_stack(BLUE, SUB, 1),
                &mut rng,
            )
            .unwrap();

        // Sole pending battle ended → flatten_overlays_to_default merges Retreated into Default.
        assert!(state.active_battle.is_none());
        assert!(state.board.stacks_in_layer(BoardLayer::Retreated, TerritoryId::new(SEA)).is_empty());
        let red_total: u16 = state.board.stacks_in(TerritoryId::new(SEA)).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum();
        let blue_total: u16 = state.board.stacks_in(TerritoryId::new(SEA)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum();
        assert_eq!(red_total, 2);
        assert_eq!(blue_total, 1);
    }
}
