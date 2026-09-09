use crate::action::BattleKind;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::TerritoryDef;
use crate::domain::combat::{ActiveBattle, choose_defender_actor};
use crate::domain::state::GameState;

use crate::action::air_carrier;
use crate::action::phase::PendingBattle;

use super::CombatError;
use super::battle_order::check_battle_order;

/// Validates that `territory` and `kind` match a pending battle and battle order is respected.
pub fn validate(state: &GameState<'_>, board: &BoardTopology, territory: TerritoryDef<'_>, kind: BattleKind) -> Result<PendingBattle, CombatError> {
    let territory_id = territory.id;
    let pending = state.pending_battles(board);
    let chosen =
        pending.iter().find(|battle| battle.territory == territory_id && battle.kind == kind).copied().ok_or(CombatError::NotContested(territory_id))?;
    check_battle_order(&pending, &chosen)?;
    Ok(chosen)
}

/// Validate and start an active battle in the chosen territory.
pub fn apply<'a>(state: &mut GameState<'a>, board: &BoardTopology, territory: TerritoryDef<'a>, kind: BattleKind) -> Result<(), CombatError> {
    validate(state, board, territory, kind)?;
    air_carrier::launch_defender_aircraft_from_carriers(state, territory.id);
    let stacks = if kind == BattleKind::StrategicBombing {
        state.board.stacks_in_airspace(territory.id)
    } else {
        state.board.stacks_in(territory.id)
    };
    let defender_actor = choose_defender_actor(kind, state.owner(territory.id), stacks, state.current_power())?;
    state.active_battle = Some(ActiveBattle::new(territory, kind, defender_actor));
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::action::{BattleKind, NextPhaseError, TurnPhase};
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId};
    use crate::domain::combat::ActiveBattle;
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{contested_land_loaded, resolve_combat};

    use super::CombatError;

    #[test]
    fn resolve_combat_rejects_non_pending_territory() {
        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatSelectBattle;

        let err = state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_B))).unwrap_err();
        assert_eq!(err, NextPhaseError::Combat(CombatError::NotContested(TerritoryId::new(HOME_B))));
    }

    #[test]
    fn resolve_combat_rejects_wrong_phase_while_in_battle() {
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
        ));

        let err = state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A))).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::CombatAttackerDecision,
                got: TurnPhase::CombatSelectBattle,
            }
        );
    }
}
