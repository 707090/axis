use crate::domain::combat::CombatError;
use crate::domain::combat::eligible_submerge_stacks;
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::stack::{BoardLayer, UnitMoves, UnitStacks};
use crate::domain::state::GameState;

/// Validate submerge `Move` orders against the active battle and eligible submersibles.
///
/// Requires same-territory empty paths with `destination_layer: retreated`, originating in the
/// active battle territory, and stacks drawable from [`eligible_submerge_stacks`].
pub fn validate_for_submerge<'a>(state: &GameState<'a>, movement: &UnitMoves<'a>) -> Result<(), CombatError> {
    let TurnPhase::Combat {
        step: CombatStep::Submerge { .. },
    } = state.phase
    else {
        return Err(CombatError::InvalidSubmerge);
    };
    let territory = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?.territory;
    let eligible = eligible_submerge_stacks(state);
    let mut submersibles: UnitStacks<'_> = eligible.get(&BoardLayer::Default).cloned().unwrap_or_else(UnitStacks::new);
    for unit_move in &movement.moves {
        if unit_move.destination_layer != BoardLayer::Retreated {
            return Err(CombatError::InvalidSubmerge);
        }
        if !unit_move.path().is_empty() {
            return Err(CombatError::InvalidSubmerge);
        }
        if unit_move.origin.id != territory.id {
            return Err(CombatError::InvalidSubmerge);
        }
        submersibles.take_unit(&unit_move.stack).map_err(|_| CombatError::InvalidSubmerge)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::validate_for_submerge;
    use crate::domain::api::convert::test::wire_stack_new;
    use crate::domain::api::convert::test::{phase_action_move, resolve_combat, select_attacker_submerge_stack, select_defender_submerge_stack};
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
    use crate::domain::combat::BattleSide;
    use crate::domain::combat::CombatError;
    use crate::domain::phase::{CombatStep, TurnPhase};
    use crate::domain::stack::BoardLayer;
    use crate::domain::stack::{UnitMove, UnitMoves, UnitStack};
    use crate::domain::state::GameState;
    use crate::random::test::TestCombatRng;

    #[test]
    fn rejects_submerge_move_to_non_retreated_layer() {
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
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat(TerritoryId::new(SEA)),
                &mut rng,
            )
            .unwrap();

        // Advance to defender submerge with empty attacker submerge.
        assert!(matches!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::Submerge {
                    battleside: BattleSide::Attacker
                }
            }
        ));
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &phase_action_move(Vec::new()),
                &mut rng,
            )
            .unwrap();

        let blue = PowerDef::expect_from_wire(&catalogs, &PowerId::new(BLUE));
        let sub = UnitDef::expect_from_wire(&catalogs, &UnitId::new(SUB));
        let sea = TerritoryDef::expect_from_wire(&catalogs, &TerritoryId::new(SEA));
        let movement = UnitMoves::new(vec![
            UnitMove::new(sea, vec![], UnitStack::new(blue, sub, 1), BoardLayer::StructureAirspace).expect("empty path ok"),
        ]);

        assert_eq!(validate_for_submerge(&state, &movement), Err(CombatError::InvalidSubmerge));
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
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat(TerritoryId::new(SEA)),
                &mut rng,
            )
            .unwrap();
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
                &GameConfigOptionalRules::default(),
                &select_attacker_submerge_stack(SEA, RED, SUB, 2),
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
                &GameConfigOptionalRules::default(),
                &select_defender_submerge_stack(SEA, BLUE, SUB, 1),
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
