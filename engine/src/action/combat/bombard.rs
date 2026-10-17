//! Shore bombardment selection at amphibious land-battle open (Conduct Combat step 2).

use crate::domain::BattleSide;
use crate::domain::catalog::Resolve;
use std::collections::BTreeMap;

use crate::action::movement::BombardSelection;
use crate::domain::catalog::{PowerId, TerritoryId};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::rules::Rules;
use crate::domain::stack::{BoardPlacements, MoveAction, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;

/// One invading sea zone the firer picker must cover for the active amphibious land battle.
#[derive(Clone, Debug)]
pub struct BombardSeaOption<'a> {
    pub sea: TerritoryId,
    pub unload_cap: u16,
    pub min_arrived: u16,
    pub eligible: Vec<&'a UnitStack>,
}

/// Per-sea eligible firers, unload caps, and min-arrived for `CombatSelectBombardment`.
///
/// Returns `None` outside that phase or when there is no amphibious land battle open.
pub fn bombard_selection_options<'a>(state: &'a GameState) -> Option<(TerritoryId, Vec<BombardSeaOption<'a>>)> {
    if state.phase
        != (TurnPhase::Combat {
            step: CombatStep::SelectBombardment,
        })
    {
        return None;
    }
    let battle = state.active_battle.as_ref()?;
    if battle.kind != BattleKind::Amphibious || battle.amphibious_target.is_some() {
        return None;
    }
    let land = battle.territory;
    let land_territory = *land.resolve(&state.rules);
    let mut seas = Vec::new();
    for sea in state.invading_sea_zones(land_territory.id) {
        if state.turn_history.has_combat_concluded(sea) {
            continue;
        }
        seas.push(BombardSeaOption {
            sea,
            unload_cap: state.turn_history.combat_unload_count(&state.rules, sea, land),
            min_arrived: min_arrived(state, sea, land),
            eligible: eligible_ships_in_sea(&state.rules, &state.board, state.current_power, sea).collect(),
        });
    }
    Some((land, seas))
}

/// Whether the attacker must choose firers before this land battle's opening fire.
pub fn land_needs_bombardment_select(state: &GameState, land: TerritoryId) -> bool {
    state.board.fighting_stacks_at(land).filter_units(&state.rules, BattleSide::defending(state.current_power)).has_any()
        && state.rules.board.neighbors(land).iter().copied().any(|sea| {
            state.turn_history.combat_unloaded_between(sea, land)
                && !state.turn_history.has_combat_concluded(sea)
                && eligible_ships_in_sea(&state.rules, &state.board, state.current_power, sea).next().is_some()
        })
}

pub fn apply_selection(state: &mut GameState, selections: &[BombardSelection]) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    if battle.kind != BattleKind::Amphibious || battle.amphibious_target.is_some() {
        return Err(CombatError::InvalidBombardmentSelection);
    }
    let land = battle.territory;
    validate_selection(state, land, selections)?;
    mark_fired(&state.rules, &mut state.board, selections)
}

fn validate_selection(state: &GameState, land: TerritoryId, selections: &[BombardSelection]) -> Result<(), CombatError> {
    for selection in selections {
        if selection.land != land {
            return Err(CombatError::InvalidBombardmentSelection);
        }
        if !state.turn_history.combat_unloaded_between(selection.sea, land) {
            return Err(CombatError::InvalidBombardmentSelection);
        }
        if state.turn_history.has_combat_concluded(selection.sea) {
            return Err(CombatError::InvalidBombardmentSelection);
        }
        if !is_eligible_firer(&state.rules, state.current_power, &selection.stack) {
            return Err(CombatError::InvalidBombardmentSelection);
        }
    }

    let mut scratch = state.board.clone();
    for selection in selections {
        scratch.take_stack(&state.rules, selection.sea, &selection.stack).map_err(|_| CombatError::InvalidBombardmentSelection)?;
    }

    let mut selected_total: BTreeMap<TerritoryId, u16> = BTreeMap::new();
    let mut selected_arrived: BTreeMap<TerritoryId, u16> = BTreeMap::new();
    for selection in selections {
        let total = selected_total.entry(selection.sea).or_insert(0u16);
        *total = total.saturating_add(selection.stack.count);
        if selection.stack.moved {
            let arrived = selected_arrived.entry(selection.sea).or_insert(0u16);
            *arrived = arrived.saturating_add(selection.stack.count);
        }
    }

    let land_territory = *land.resolve(&state.rules);
    for sea in state.invading_sea_zones(land_territory.id) {
        if state.turn_history.has_combat_concluded(sea) {
            continue;
        }
        let cap = state.turn_history.combat_unload_count(&state.rules, sea, land);
        let selected = selected_total.get(&sea).copied().unwrap_or(0);
        if selected > cap {
            return Err(CombatError::BombardOverCap { sea, land, selected, cap });
        }
        let min_arrived = min_arrived(state, sea, land);
        let arrived = selected_arrived.get(&sea).copied().unwrap_or(0);
        if arrived < min_arrived {
            return Err(CombatError::BombardBelowMinArrived {
                sea,
                land,
                selected: arrived,
                min: min_arrived,
            });
        }
    }
    Ok(())
}

fn mark_fired(rules: &Rules, board: &mut BoardPlacements, selections: &[BombardSelection]) -> Result<(), CombatError> {
    for selection in selections {
        board.take_stack(rules, selection.sea, &selection.stack).map_err(|_| CombatError::InvalidBombardmentSelection)?;
        let mut fired = selection.stack.clone().with_moved(rules, true);
        if let Some(bombarded) = fired.bombarded_mut(rules) {
            *bombarded = true;
        }
        let sea = *selection.sea.resolve(&rules);
        board.add_stack(rules, sea, fired).map_err(|_| CombatError::InvalidBombardmentSelection)?;
    }
    board.consolidate_stacks(rules);
    Ok(())
}

pub(crate) fn min_arrived(state: &GameState, sea: TerritoryId, land: TerritoryId) -> u16 {
    let arrived = eligible_ships_in_sea(&state.rules, &state.board, state.current_power, sea)
        .filter(|stack| stack.moved)
        .map(|stack| stack.count)
        .fold(0u16, u16::saturating_add);
    let other_cap = remaining_other_unload_cap(state, sea, land);
    arrived.saturating_sub(other_cap)
}

fn remaining_other_unload_cap(state: &GameState, sea: TerritoryId, this_land: TerritoryId) -> u16 {
    let mut cap = 0u16;
    for mv in &state.turn_history.combat_unloads.moves {
        let Some(MoveAction::Unload(land)) = mv.path().first() else { continue };
        if mv.origin != sea || *land == this_land {
            continue;
        }
        let other = *state.rules.board.expect_territory(*land);
        if state.next_amphibious_step(other).is_some() {
            let count: u16 = mv.stack.cargo(&state.rules).map_or(0, |cargo| cargo.iter().map(|stack| stack.count).sum());
            cap = cap.saturating_add(count);
        }
    }
    cap
}

pub(crate) fn eligible_ships_in_sea<'a>(rules: &Rules, board: &'a BoardPlacements, current: PowerId, sea: TerritoryId) -> impl Iterator<Item = &'a UnitStack> {
    board.stacks_in(sea).iter().filter(move |stack| is_eligible_firer(rules, current, stack))
}

fn is_eligible_firer(rules: &Rules, current: PowerId, stack: &UnitStack) -> bool {
    stack.power == current && stack.unit.resolve(&rules).bombard_attack().is_some() && stack.bombarded(rules) != Some(true)
}

#[cfg(test)]
mod tests {
    use crate::domain::rules::test::GameConfigBuilder;

    use super::*;
    use crate::action::NextPhaseError;
    use crate::domain::api::convert::test::{
        bombard_selection, press, resolve_combat_kind, select_attacker_casualties, select_bombard_casualty, select_bombardment, select_defender_casualties,
    };
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory as ApiTerritory, Unit as ApiUnit, UnitAbility, UnitDomain};
    use crate::domain::catalog::test::{BLUE, HIT, MISS, RED, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::{CatalogResolved, Power, PowerId, Territory, TerritoryId, Unit, UnitId};
    use crate::domain::phase::{CombatStep, TurnPhase};
    use crate::domain::stack::BattleSide;
    use crate::domain::stack::BoardLayer;
    use crate::domain::stack::{MoveAction, UnitMove, UnitMoves};
    use crate::random::test::TestGameRng;
    use std::collections::BTreeSet;

    const CHANNEL: u16 = 0;
    const BEACH: u16 = 1;
    const RED_SEA: u16 = 2;
    const INFANTRY: u16 = 0;
    const BATTLESHIP: u16 = 1;
    const DESTROYER: u16 = 2;
    const SECOND: u16 = 3;
    const TRANSPORT: u16 = 3;

    fn bombard_select_config() -> GameConfig {
        GameConfigBuilder::new("bombard-select")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![
                UNIT_INFANTRY.clone(),
                ApiUnit::new(UnitDomain::Sea, CombatStats::new(4, 4, 2, 20), HitConstraint::Any, [UnitAbility::bombard(4)]),
                UNIT_DESTROYER.clone(),
                UNIT_TRANSPORT.clone(),
            ])
            .catalog_territories(vec![
                ApiTerritory::sea(),
                ApiTerritory::land(1, BLUE),
                ApiTerritory::sea(),
                ApiTerritory::land(1, BLUE),
            ])
            .edges([(CHANNEL, BEACH), (RED_SEA, BEACH), (CHANNEL, SECOND)])
            .expect_build("bombard-select ruleset")
    }

    fn power(game_config: &GameConfig, id: u16) -> Power {
        *game_config.try_rules().expect("validated").expect_power(PowerId::new(id))
    }

    fn unit(game_config: &GameConfig, id: u16) -> Unit {
        game_config.try_rules().expect("validated").expect_unit(UnitId::new(id)).clone()
    }

    fn territory(game_config: &GameConfig, id: u16) -> Territory {
        game_config.try_rules().expect("validated").expect_territory(TerritoryId::new(id)).clone()
    }

    fn place(state: &mut GameState, at: Territory, power: Power, unit: Unit, count: u16, moved: bool) {
        let rules = state.rules.clone();
        state.board.layer_mut(BoardLayer::Default).merge(&rules, at, UnitStack::new(power, unit, count).with_moved(&rules, moved)).unwrap();
    }

    /// Build a tail unload move: a transport carrying `count` infantry, resting at `sea`,
    /// unloading at `land` — mirrors what `TurnHistory::record_combat_unit_move` would have
    /// recorded for a real combat-move unload.
    fn unload_move(game_config: &GameConfig, sea: u16, land: u16, count: u16) -> UnitMove {
        let rules = game_config.try_rules().expect("validated");
        let mut carrier = UnitStack::new(power(game_config, RED), unit(game_config, TRANSPORT), 1);
        if let Some(hold) = carrier.cargo_mut(&rules) {
            hold.merge(UnitStack::new(power(game_config, RED), unit(game_config, INFANTRY), count));
        }
        UnitMove::new(
            TerritoryId::new(sea),
            vec![MoveAction::Unload(TerritoryId::new(land))],
            carrier,
            BoardLayer::Default,
            &rules,
        )
        .expect("tail move")
    }

    fn set_unload(game_config: &GameConfig, state: &mut GameState, count: u16) {
        state.turn_history.combat_unloads = UnitMoves::new(vec![unload_move(game_config, CHANNEL, BEACH, count)]);
    }

    fn beach_assault(game_config: &GameConfig, state: &mut GameState, unload: u16) {
        let beach = territory(game_config, BEACH);
        let red = power(game_config, RED);
        let blue = power(game_config, BLUE);
        place(state, beach, red, unit(game_config, INFANTRY), unload, false);
        place(state, beach, blue, unit(game_config, INFANTRY), 1, false);
        set_unload(game_config, state, unload);
        state.phase = TurnPhase::CombatSelectBattle;
    }

    fn wire_from_sea(game_config: &GameConfig, state: &GameState, sea: Territory) -> crate::domain::api::openapi_gen::UnitStack {
        let stack = state.board.stacks_in(sea.id).iter().find(|s| s.unit == UnitId::new(BATTLESHIP)).expect("battleship in sea");
        UnitStack::to_wire(&game_config.try_rules().expect("validated"), stack)
    }

    #[test]
    fn land_battle_pauses_for_select_when_unfought_sea_has_ships() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, false);

        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::SelectBombardment
            }
        );
        assert_eq!(state.acting_power().id, power(&game_config, RED).id);
    }

    #[test]
    fn empty_select_is_legal_for_staying_only_ships() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, false);
        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();

        state.play_wire(&rules, &select_bombardment(Vec::new()), &mut rng).unwrap();
        assert_ne!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::SelectBombardment
            }
        );
        assert_ne!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::BombardCasualties
            }
        );
        let staying = state.board.stacks_in(channel.id).iter().find(|s| s.unit == UnitId::new(BATTLESHIP)).unwrap();
        assert!(!staying.moved);
        assert_eq!(staying.bombarded(&rules), Some(false));
    }

    #[test]
    fn selecting_a_stayer_sets_moved_and_bombarded() {
        let mut rng = TestGameRng::new();
        rng.constant(HIT);
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let beach = territory(&game_config, BEACH);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, false);
        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();

        let stack = wire_from_sea(&game_config, &state, channel);
        state.play_wire(&rules, &select_bombardment(vec![bombard_selection(channel.id, beach.id, stack)]), &mut rng).unwrap();
        let fired = state.board.stacks_in(channel.id).iter().find(|s| s.unit == UnitId::new(BATTLESHIP)).unwrap();
        assert!(fired.moved);
        assert_eq!(fired.bombarded(&rules), Some(true));
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::BombardCasualties
            }
        );
    }

    #[test]
    fn omitting_an_arrived_ship_is_rejected() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, true);
        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();

        let err = state.play_wire(&rules, &select_bombardment(Vec::new()), &mut rng).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Combat(CombatError::BombardBelowMinArrived {
                sea: TerritoryId::new(CHANNEL),
                land: TerritoryId::new(BEACH),
                selected: 0,
                min: 1,
            })
        );
    }

    #[test]
    fn over_cap_selection_is_rejected() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let beach = territory(&game_config, BEACH);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 2, false);
        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();

        let stack = wire_from_sea(&game_config, &state, channel);
        let err = state.play_wire(&rules, &select_bombardment(vec![bombard_selection(channel.id, beach.id, stack)]), &mut rng).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Combat(CombatError::BombardOverCap {
                sea: TerritoryId::new(CHANNEL),
                land: TerritoryId::new(BEACH),
                selected: 2,
                cap: 1,
            })
        );
    }

    #[test]
    fn fought_sea_skips_select_even_with_ships_present() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, true);
        state.turn_history.combat_unloads = UnitMoves::new(vec![unload_move(&game_config, CHANNEL, BEACH, 1)]);
        state.turn_history.concluded_combats = BTreeSet::from([TerritoryId::new(CHANNEL)]);

        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();
        assert_ne!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::SelectBombardment
            }
        );
        assert_ne!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::BombardCasualties
            }
        );
    }

    #[test]
    fn ending_an_amphibious_sea_battle_records_the_concluded_sea() {
        let mut rng = TestGameRng::new();
        rng.constant(HIT);
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, false);
        place(&mut state, channel, power(&game_config, BLUE), unit(&game_config, DESTROYER), 1, false);

        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();
        assert_eq!(state.active_battle.as_ref().unwrap().territory, TerritoryId::new(CHANNEL));
        assert!(!state.turn_history.has_combat_concluded(TerritoryId::new(CHANNEL)));

        while state.active_battle.as_ref().map(|b| b.territory) == Some(TerritoryId::new(CHANNEL)) {
            match state.phase {
                TurnPhase::Combat {
                    step:
                        CombatStep::Casualties {
                            battleside: BattleSide::Defender,
                            firststrike: false,
                        },
                } => {
                    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                    let blue_left =
                        state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().filter(|s| s.power == PowerId::new(BLUE)).map(|s| s.count).sum::<u16>();
                    state
                        .play_wire(
                            &rules,
                            &select_defender_casualties(if hits > 0 && blue_left > 0 {
                                unit_stacks_single(wire_stack_new(BLUE, DESTROYER, hits.min(blue_left)))
                            } else {
                                Vec::new()
                            }),
                            &mut rng,
                        )
                        .unwrap();
                }
                TurnPhase::Combat {
                    step:
                        CombatStep::Casualties {
                            battleside: BattleSide::Attacker,
                            firststrike: false,
                        },
                } => {
                    let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                    let red_left =
                        state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().filter(|s| s.power == PowerId::new(RED)).map(|s| s.count).sum::<u16>();
                    state
                        .play_wire(
                            &rules,
                            &select_attacker_casualties(if hits > 0 && red_left > 0 {
                                unit_stacks_single(wire_stack_new(RED, BATTLESHIP, hits.min(red_left)))
                            } else {
                                Vec::new()
                            }),
                            &mut rng,
                        )
                        .unwrap();
                }
                TurnPhase::Combat {
                    step: CombatStep::AttackerDecision,
                } => {
                    state.play_wire(&rules, &press(), &mut rng).unwrap();
                }
                other => panic!("unexpected sea-battle phase {other:?}"),
            }
        }

        assert!(state.turn_history.has_combat_concluded(TerritoryId::new(CHANNEL)));
        assert_ne!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::SelectBombardment
            }
        );
    }

    #[test]
    fn select_bombardment_rejects_wrong_phase() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatSelectBattle;
        let err = state.play_wire(&rules, &select_bombardment(Vec::new()), &mut rng).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::CombatSelectBattle,
            }
        );
    }

    #[test]
    fn partial_staying_selection_under_cap_is_legal() {
        let mut rng = TestGameRng::new();
        rng.constant(HIT);
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let beach = territory(&game_config, BEACH);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 2, false);
        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();

        let mut stack = wire_from_sea(&game_config, &state, channel);
        stack.count = 1;
        state.play_wire(&rules, &select_bombardment(vec![bombard_selection(channel.id, beach.id, stack)]), &mut rng).unwrap();
        let fired = state.board.stacks_in(channel.id).iter().find(|s| s.unit == UnitId::new(BATTLESHIP) && s.bombarded(&rules) == Some(true)).unwrap();
        let unfired = state.board.stacks_in(channel.id).iter().find(|s| s.unit == UnitId::new(BATTLESHIP) && s.bombarded(&rules) != Some(true)).unwrap();
        assert_eq!(fired.count, 1);
        assert!(fired.moved);
        assert_eq!(unfired.count, 1);
        assert!(!unfired.moved);
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::BombardCasualties
            }
        );
    }

    #[test]
    fn two_lands_share_arrived_ships_and_fired_ships_are_ineligible() {
        let mut rng = TestGameRng::new();
        rng.constant(HIT);
        let game_config = bombard_select_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let channel = territory(&game_config, CHANNEL);
        let beach = territory(&game_config, BEACH);
        let second = territory(&game_config, SECOND);
        let red = power(&game_config, RED);
        let blue = power(&game_config, BLUE);
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        place(&mut state, beach, red, unit(&game_config, INFANTRY), 1, false);
        place(&mut state, beach, blue, unit(&game_config, INFANTRY), 1, false);
        place(&mut state, second, red, unit(&game_config, INFANTRY), 1, false);
        place(&mut state, second, blue, unit(&game_config, INFANTRY), 1, false);
        place(&mut state, channel, red, unit(&game_config, BATTLESHIP), 2, true);
        state.turn_history.combat_unloads = UnitMoves::new(vec![
            unload_move(&game_config, CHANNEL, BEACH, 1),
            unload_move(&game_config, CHANNEL, SECOND, 1),
        ]);
        state.phase = TurnPhase::CombatSelectBattle;

        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious), &mut rng).unwrap();
        let empty = state.play_wire(&rules, &select_bombardment(Vec::new()), &mut rng).unwrap_err();
        assert_eq!(
            empty,
            NextPhaseError::Combat(CombatError::BombardBelowMinArrived {
                sea: TerritoryId::new(CHANNEL),
                land: TerritoryId::new(BEACH),
                selected: 0,
                min: 1,
            })
        );

        let mut stack = wire_from_sea(&game_config, &state, channel);
        stack.count = 1;
        state.play_wire(&rules, &select_bombardment(vec![bombard_selection(channel.id, beach.id, stack)]), &mut rng).unwrap();
        assert_eq!(
            state
                .board
                .stacks_in(channel.id)
                .iter()
                .filter(|s| s.unit == UnitId::new(BATTLESHIP) && s.bombarded(&rules) == Some(true))
                .map(|s| s.count)
                .sum::<u16>(),
            1
        );
        assert_eq!(
            state
                .board
                .stacks_in(channel.id)
                .iter()
                .filter(|s| s.unit == UnitId::new(BATTLESHIP) && s.bombarded(&rules) != Some(true))
                .map(|s| s.count)
                .sum::<u16>(),
            1
        );

        rng.constant(MISS);
        state.play_wire(&rules, &select_bombard_casualty(BLUE, INFANTRY, 1), &mut rng).unwrap();
        assert!(state.active_battle.is_none());

        state.phase = TurnPhase::CombatSelectBattle;
        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(SECOND), BattleKind::Amphibious), &mut rng).unwrap();
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::SelectBombardment
            }
        );

        let fired = state.board.stacks_in(channel.id).iter().find(|s| s.unit == UnitId::new(BATTLESHIP) && s.bombarded(&rules) == Some(true)).unwrap();
        let fired_err = state
            .play_wire(
                &rules,
                &select_bombardment(vec![bombard_selection(channel.id, second.id, UnitStack::to_wire(&rules, fired))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(fired_err, NextPhaseError::Combat(CombatError::InvalidBombardmentSelection));

        let remaining = state.board.stacks_in(channel.id).iter().find(|s| s.unit == UnitId::new(BATTLESHIP) && s.bombarded(&rules) != Some(true)).unwrap();
        rng.constant(HIT);
        state
            .play_wire(
                &rules,
                &select_bombardment(vec![bombard_selection(channel.id, second.id, UnitStack::to_wire(&rules, remaining))]),
                &mut rng,
            )
            .unwrap();
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::BombardCasualties
            }
        );
        assert!(state.board.stacks_in(channel.id).iter().all(|s| s.unit != UnitId::new(BATTLESHIP) || s.bombarded(&rules) == Some(true)));
    }
}
