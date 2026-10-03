use std::debug_assert;

use super::board::BoardTopology;
use super::catalog::{PowerDef, TerritoryDef};
use super::combat::CombatHits;
use super::pending_battle::{PendingBattle, validate_battle_order};
use super::stack::{BattleSide, LayeredUnitStacks, UnitStack, UnitStackSlice};
use super::state::GameState;
use crate::action::movement::air_carrier;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::random::RollSeed;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveBattle<'a> {
    pub territory: TerritoryDef<'a>,
    pub kind: BattleKind,
    pub attacker_hits: CombatHits,
    pub defender_hits: CombatHits,
    /// Public sub-seed of the most recent roll batch in this battle, or `None` before its first
    /// roll. Replaying it reproduces the dice behind the current hit buckets; it says nothing
    /// about the next batch, so the attacker cannot preview a press before deciding.
    pub roll_seed: Option<RollSeed>,
    /// Sole defending seat for defender-controlled phases of this battle.
    pub defender_actor: PowerDef<'a>,
    /// Casualties chosen but not yet removed from the board.
    ///
    /// A staged casualty stays a live participant — still present for `active_battle_stacks_owned`
    /// and still eligible to roll — until [`crate::action::combat::casualties::resolve_staged_casualties`]
    /// applies it. This models rules where a side assigns casualties *before* rolling return fire
    /// (the assigned units still get to fight that round before dying), which is how shore
    /// bombardment's opening-fire casualties work. General combat currently rolls both sides' hits
    /// simultaneously rather than assign-then-roll, so only bombard uses this today; it's shaped as
    /// general infrastructure so a future round-order refactor can reuse it.
    pub staged_casualties: LayeredUnitStacks<'a>,
    /// Set whenever this battle is a step of an amphibious assault (a sea-zone
    /// battle serving a landing, or the landing's own land battle — including the
    /// zero-sea-combat case where the land battle *is* the first and only step) —
    /// the land territory the assault is ultimately for. `attempt_resolve_combat`
    /// (bombard-in-sequence) and `end_battle` (auto-chaining) key off this.
    pub amphibious_target: Option<TerritoryDef<'a>>,
}

impl<'a> ActiveBattle<'a> {
    pub fn new(territory: TerritoryDef<'a>, kind: BattleKind, defender_actor: PowerDef<'a>, amphibious_target: Option<TerritoryDef<'a>>) -> Self {
        Self {
            territory,
            kind,
            attacker_hits: CombatHits::default(),
            defender_hits: CombatHits::default(),
            roll_seed: None,
            defender_actor,
            staged_casualties: LayeredUnitStacks::default(),
            amphibious_target,
        }
    }

    /// Validates that `territory` and `kind` match a pending battle and battle order is respected.
    pub fn validate(state: &GameState<'_>, board: &BoardTopology<'_>, territory: TerritoryDef<'_>, kind: BattleKind) -> Result<PendingBattle, CombatError> {
        let territory_id = territory.id;
        let pending = state.pending_battles(board);
        let chosen =
            pending.iter().find(|battle| battle.territory == territory_id && battle.kind == kind).copied().ok_or(CombatError::NotContested(territory_id))?;
        validate_battle_order(&pending, &chosen)?;
        Ok(chosen)
    }

    /// Validate and start an active battle for the chosen `(territory, kind)` pending battle.
    ///
    /// `territory`/`kind` name a *pending battle*, which for an amphibious assault is always the
    /// land, not necessarily the actual battle to fight next — a land can be `Amphibious`-pending
    /// with a contested invading sea zone still needing to be fought, or already at the point where
    /// only the land battle itself remains (including immediately, if no invading sea was ever
    /// contested). Resolve that here, independent of the caller-supplied `kind` label, and tag the
    /// opened battle with `amphibious_target` whenever it's part of an amphibious assault — set
    /// uniformly whether this step needed a preceding sea battle or not.
    pub fn create(state: &mut GameState<'a>, board: &BoardTopology<'a>, territory: TerritoryDef<'a>, kind: BattleKind) -> Result<Self, CombatError> {
        Self::validate(state, board, territory, kind)?;
        if kind == BattleKind::StrategicBombing {
            debug_assert!(
                state.active_battle.is_none(),
                "Strategic bombing raids are never automatically chained together, so there should never be an active battle when starting one"
            );
            if territory.kind != TerritoryKind::Land {
                return Err(CombatError::InvalidBombingTarget(territory.id));
            }
            let defender = state.owner(territory.id).ok_or(CombatError::NoDefenderActor)?;
            Ok(Self::new(territory, kind, defender, None))
        } else if kind == BattleKind::Amphibious {
            debug_assert!(
                territory.kind == TerritoryKind::Land,
                "Amphibious battle kind is only valid for land territories. Sea territories will be automatically resolved as a part of resolving the land battle, and regular battles are never automatically chained together."
            );
            if let Some(next_sea_territory) = state.next_contested_invading_sea(&territory, board) {
                let defender_actor = choose_defender_actor_from_stacks(state.board.stacks_in(next_sea_territory.id), state.current_power())?;
                Ok(Self::new(next_sea_territory, kind, defender_actor, Some(territory)))
            } else {
                // If all sea battles are resolved, we can move to the land battle
                let defender = state.owner(territory.id).ok_or(CombatError::NoDefenderActor)?;
                Ok(Self::new(territory, kind, defender, None))
            }
        } else {
            debug_assert!(
                state.active_battle.is_none(),
                "Reglular and sea battles are never automatically chained together, so there should never be an active battle when starting one"
            );
            // Todo: move this outside of the resolve logic, and to the actual battle procedures.
            let attacker = state.current_power();
            air_carrier::launch_defender_aircraft_from_carriers(&mut state.board, attacker, territory.id);
            let defender_actor = choose_defender_actor_from_stacks(state.board.stacks_in(territory.id), attacker)?;
            Ok(Self::new(territory, kind, defender_actor, None))
        }
    }
}

/// Among powers with defending stacks present, pick the lowest [`PowerId`](super::catalog::PowerId).
pub fn choose_defender_actor_from_stacks<'a>(stacks: &[UnitStack<'a>], attacker: PowerDef<'a>) -> Result<PowerDef<'a>, CombatError> {
    let mut best: Option<PowerDef<'a>> = None;
    for stack in stacks.filter_units(BattleSide::defending(attacker)) {
        match best {
            None => best = Some(stack.power),
            Some(current) if stack.power.id < current.id => best = Some(stack.power),
            Some(_) => {}
        }
    }
    best.ok_or(CombatError::NoDefenderActor)
}

#[cfg(test)]
mod tests {
    use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::*;
    use crate::action::NextPhaseError;
    use crate::domain::api::convert::test::resolve_combat;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{CatalogResolved, PowerId, TerritoryId, UnitDef, UnitId};
    use crate::domain::phase::{CombatStep, TurnPhase};
    use crate::domain::ruleset::test::contested_land_config;
    use crate::domain::stack::UnitStack;
    use crate::random::test::TestCombatRng;

    fn sea_battle_config() -> GameConfig {
        GameConfigBuilder::new("sea")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("sea battle ruleset")
    }

    #[test]
    fn resolve_combat_rejects_non_pending_territory() {
        let mut rng = TestCombatRng::new();
        let game_config = contested_land_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatSelectBattle;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat(TerritoryId::new(HOME_B)),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Combat(CombatError::NotContested(TerritoryId::new(HOME_B))));
    }

    #[test]
    fn resolve_combat_rejects_wrong_phase_while_in_battle() {
        let mut rng = TestCombatRng::new();
        let game_config = contested_land_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::Combat {
            step: CombatStep::AttackerDecision,
        };
        let defender = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        state.active_battle = Some(ActiveBattle::new(
            TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(HOME_A))),
            BattleKind::Regular,
            defender,
            None,
        ));

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat(TerritoryId::new(HOME_A)),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Combat {
                    step: CombatStep::AttackerDecision
                },
            }
        );
    }

    #[test]
    fn choose_defender_actor_picks_lowest_power_id_among_defenders() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, destroyer, 2)];
        let actor = choose_defender_actor_from_stacks(&stacks, red).unwrap();
        assert_eq!(actor.id, blue.id);
    }

    #[test]
    fn choose_defender_actor_errors_when_no_defenders() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![UnitStack::new(red, destroyer, 1)];
        assert_eq!(choose_defender_actor_from_stacks(&stacks, red).unwrap_err(), CombatError::NoDefenderActor);
    }
}
