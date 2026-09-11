use crate::action::BattleKind;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::TerritoryDef;
use crate::domain::combat::{ActiveBattle, choose_defender_actor};
use crate::domain::state::GameState;

use crate::action::air_carrier;
use crate::action::phase::PendingBattle;
use crate::domain::api::openapi_gen::TerritoryKind;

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

/// Validate and start an active battle for the chosen `(territory, kind)` pending battle.
///
/// `territory`/`kind` name a *pending battle*, which for an amphibious assault is always the
/// land, not necessarily the actual battle to fight next — a land can be `Amphibious`-pending
/// with a contested invading sea zone still needing to be fought, or already at the point where
/// only the land battle itself remains (including immediately, if no invading sea was ever
/// contested). Resolve that here, independent of the caller-supplied `kind` label, and tag the
/// opened `ActiveBattle` with `amphibious_target` whenever it's part of an amphibious assault —
/// set uniformly whether this step needed a preceding sea battle or not.
pub fn apply<'a>(state: &mut GameState<'a>, board: &BoardTopology, territory: TerritoryDef<'a>, kind: BattleKind) -> Result<(), CombatError> {
    validate(state, board, territory, kind)?;
    let amphibious_target = (territory.kind == TerritoryKind::Land && state.was_amphibious_assault_target(&territory, board)).then_some(territory);
    let (open_territory, open_kind) = if territory.kind == TerritoryKind::Land {
        match state.next_contested_invading_sea(&territory, board) {
            Some(sea) => (sea, BattleKind::Amphibious),
            None => (territory, kind),
        }
    } else {
        (territory, kind)
    };
    air_carrier::launch_defender_aircraft_from_carriers(state, open_territory.id);
    let stacks = if open_kind == BattleKind::StrategicBombing {
        state.board.stacks_in_airspace(open_territory.id)
    } else {
        state.board.stacks_in(open_territory.id)
    };
    let defender_actor = choose_defender_actor(open_kind, state.owner(open_territory.id), stacks, state.current_power())?;
    let mut battle = ActiveBattle::new(open_territory, open_kind, defender_actor);
    battle.amphibious_target = amphibious_target;
    state.active_battle = Some(battle);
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
