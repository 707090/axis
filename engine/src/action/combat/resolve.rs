use std::debug_assert;

use crate::action::BattleKind;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::TerritoryDef;
use crate::domain::combat::{ActiveBattle, choose_defender_actor_from_stacks};
use crate::domain::state::GameState;

use crate::action::air_carrier;
use crate::action::phase::PendingBattle;
use crate::domain::api::openapi_gen::TerritoryKind;

use super::CombatError;
use super::battle_order::check_battle_order;

/// Validates that `territory` and `kind` match a pending battle and battle order is respected.
pub fn validate<'a>(state: &GameState<'a>, board: &BoardTopology, territory: TerritoryDef<'a>, kind: BattleKind) -> Result<PendingBattle<'a>, CombatError> {
    let territory_id = territory.id;
    let pending = state.pending_battles(board);
    let chosen =
        pending.iter().find(|battle| battle.territory.id == territory_id && battle.kind == kind).copied().ok_or(CombatError::NotContested(territory_id))?;
    check_battle_order(&pending, &chosen)?;
    Ok(chosen)
}

/// Validate and start an active battle for the chosen `(territory, kind)` pending battle.
///
/// `territory`/`kind` name a *pending battle*, which for an amphibious assault is always the
/// land, not necessarily the actual battle to fight next — a land can be `Amphibious`-pending
/// with a contested invading sea zone still needing to be fought, or already at the point where
/// only the land battle itself remains (including immediately, if no invading sea was ever
/// contested). Resolve that here, independent of the caller-supplied `kind` label, and tag the
/// opened `ActiveBattle` with `amphibious_target` whenever it's part of an amphibious assault —
/// set uniformly whether this step needed a preceding sea battle or not.
pub fn create_active_battle<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    territory: TerritoryDef<'a>,
    kind: BattleKind,
) -> Result<ActiveBattle<'a>, CombatError> {
    validate(state, board, territory, kind)?;
    if kind == BattleKind::StrategicBombing {
        debug_assert!(
            state.active_battle.is_none(),
            "Strategic bombing raids are never automatically chained together, so there should never be an active battle when starting one"
        );
        if territory.kind != TerritoryKind::Land {
            return Err(CombatError::InvalidBombingTarget(territory.id));
        }
        let defender = state.owner(territory.id).ok_or(CombatError::NoDefenderActor)?;
        Ok(ActiveBattle::new(territory, kind, defender, None))
    } else if kind == BattleKind::Amphibious {
        debug_assert!(
            territory.kind == TerritoryKind::Land,
            "Amphibious battle kind is only valid for land territories. Sea territories will be automatically resolved as a part of resolving the land battle, and regular battles are never automatically chained together."
        );
        if let Some(next_sea_territory) = state.next_contested_invading_sea(&territory, board) {
            let defender_actor = choose_defender_actor_from_stacks(state.board.stacks_in(next_sea_territory.id), state.current_power())?;
            Ok(ActiveBattle::new(next_sea_territory, kind, defender_actor, Some(territory)))
        } else {
            // If all sea battles are resolved, we can move to the land battle
            let defender = state.owner(territory.id).ok_or(CombatError::NoDefenderActor)?;
            Ok(ActiveBattle::new(territory, kind, defender, None))
        }
    } else {
        debug_assert!(
            state.active_battle.is_none(),
            "Reglular and sea battles are never automatically chained together, so there should never be an active battle when starting one"
        );
        // Todo: move this outside of the resolve logic, and to the actual battle procedures.
        air_carrier::launch_defender_aircraft_from_carriers(state, territory.id);
        let defender_actor = choose_defender_actor_from_stacks(state.board.stacks_in(territory.id), state.current_power())?;
        Ok(ActiveBattle::new(territory, kind, defender_actor, None))
    }
}

#[cfg(test)]
mod tests {
    use crate::action::{BattleKind, NextPhaseError, TurnPhase};
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId};
    use crate::domain::combat::ActiveBattle;
    use crate::domain::state::GameState;
    use crate::random::TestCombatRng;
    use crate::test_support::ids::*;
    use crate::test_support::{contested_land_loaded, resolve_combat};

    use super::CombatError;

    #[test]
    fn resolve_combat_rejects_non_pending_territory() {
        let mut rng = TestCombatRng::new();
        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatSelectBattle;

        let err = state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_B)), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Combat(CombatError::NotContested(TerritoryId::new(HOME_B))));
    }

    #[test]
    fn resolve_combat_rejects_wrong_phase_while_in_battle() {
        let mut rng = TestCombatRng::new();
        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatAttackerDecision;
        let defender = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        state.active_battle = Some(ActiveBattle::new(
            TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(HOME_A))),
            BattleKind::Regular,
            defender,
            None,
        ));

        let err = state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)), &mut rng).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::CombatAttackerDecision,
                got: TurnPhase::CombatSelectBattle,
            }
        );
    }
}
