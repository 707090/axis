use crate::domain::catalog::PowerDef;
use crate::domain::combat::{BattleSide, eligible_submerge};
use crate::domain::stack::UnitStack;
use crate::domain::state::GameState;

use super::CombatError;

/// Validates that every stack in `selection` can be taken from the eligible submerge set.
pub fn validate(battle_stacks: &[UnitStack<'_>], current_power: PowerDef<'_>, selection: &[UnitStack<'_>], side: BattleSide) -> Result<(), CombatError> {
    let mut eligible = eligible_submerge(battle_stacks, current_power, side);
    for stack in selection {
        eligible.take_unit(stack).map_err(|_| CombatError::InvalidSubmerge)?;
    }
    Ok(())
}

/// Validate and move selected stacks into the battle's submerged pool.
pub fn apply<'a>(state: &mut GameState<'a>, battle_stacks: &[UnitStack<'a>], selection: &[UnitStack<'a>], side: BattleSide) -> Result<(), CombatError> {
    validate(battle_stacks, state.current_power(), selection, side)?;
    for stack in selection {
        state.move_to_submerged_in_active_battle(stack.clone()).map_err(|err| match err {
            CombatError::NoActiveBattle => CombatError::NoActiveBattle,
            _ => CombatError::InvalidSubmerge,
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::action::TurnPhase;
    use crate::domain::api::convert::wire_stack_new;
    use crate::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::{PowerId, TerritoryId};
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{resolve_combat, select_attacker_submerge_stack, select_defender_submerge_stack};

    #[test]
    fn submerge_moves_units_to_battle_zone_and_restores_them() {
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
        assert_eq!(state.active_battle.as_ref().unwrap().submerged.iter().map(|s| s.count).sum::<u16>(), 2);

        state.play_wire(catalogs, ruleset, &select_defender_submerge_stack(BLUE, SUB, 1)).unwrap();

        assert!(state.active_battle.is_none());
        let red_total: u16 = state.stacks_in(TerritoryId::new(SEA)).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum();
        let blue_total: u16 = state.stacks_in(TerritoryId::new(SEA)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum();
        assert_eq!(red_total, 2);
        assert_eq!(blue_total, 1);
    }
}
