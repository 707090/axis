//! Shore bombardment selection at amphibious land-battle open (Conduct Combat step 2).

use std::collections::BTreeMap;

use crate::action::movement::BombardSelection;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef, TerritoryId};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::stack::{BoardPlacements, UnitStack};
use crate::domain::state::GameState;
use crate::domain::turn_history::TurnHistory;

/// One invading sea zone the firer picker must cover for the active amphibious land battle.
#[derive(Clone, Debug)]
pub struct BombardSeaOption<'a> {
    pub sea: TerritoryId,
    pub unload_cap: u16,
    pub min_arrived: u16,
    pub eligible: Vec<&'a UnitStack<'a>>,
}

/// Per-sea eligible firers, unload caps, and min-arrived for `CombatSelectBombardment`.
///
/// Returns `None` outside that phase or when there is no amphibious land battle open.
pub fn bombard_selection_options<'a>(state: &'a GameState<'a>, board: &BoardTopology<'a>) -> Option<(TerritoryDef<'a>, Vec<BombardSeaOption<'a>>)> {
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
    let mut seas = Vec::new();
    for sea in state.invading_sea_zones(&land, board) {
        if state.turn_history.has_combat_concluded(sea) {
            continue;
        }
        seas.push(BombardSeaOption {
            sea,
            unload_cap: state.turn_history.combat_unload_count(sea, land.id, state.current_power()),
            min_arrived: min_arrived(state, board, sea, land),
            eligible: eligible_ships_in_sea(&state.board, state.current_power(), sea).collect(),
        });
    }
    Some((land, seas))
}

/// Whether the attacker must choose firers before this land battle's opening fire.
pub fn land_needs_bombardment_select(
    turn_history: &TurnHistory<'_>,
    placements: &BoardPlacements<'_>,
    current: PowerDef<'_>,
    board: &BoardTopology<'_>,
    land: TerritoryDef<'_>,
) -> bool {
    board.neighbors(land.id).iter().copied().map(|sea| sea.id).any(|sea| {
        turn_history.combat_unloaded_between(sea, land.id)
            && !turn_history.has_combat_concluded(sea)
            && eligible_ships_in_sea(placements, current, sea).next().is_some()
    })
}

pub fn apply_selection<'a>(state: &mut GameState<'a>, board: &BoardTopology<'a>, selections: &[BombardSelection<'a>]) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    if battle.kind != BattleKind::Amphibious || battle.amphibious_target.is_some() {
        return Err(CombatError::InvalidBombardmentSelection);
    }
    let land = battle.territory;
    validate_selection(state, board, land, selections)?;
    mark_fired(&mut state.board, selections)
}

fn validate_selection<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'a>,
    land: TerritoryDef<'a>,
    selections: &[BombardSelection<'a>],
) -> Result<(), CombatError> {
    for selection in selections {
        if selection.land.id != land.id {
            return Err(CombatError::InvalidBombardmentSelection);
        }
        if !state.turn_history.combat_unloaded_between(selection.sea.id, land.id) {
            return Err(CombatError::InvalidBombardmentSelection);
        }
        if state.turn_history.has_combat_concluded(selection.sea.id) {
            return Err(CombatError::InvalidBombardmentSelection);
        }
        if !is_eligible_firer(state.current_power(), &selection.stack) {
            return Err(CombatError::InvalidBombardmentSelection);
        }
    }

    let mut scratch = state.board.clone();
    for selection in selections {
        scratch.take_stack(selection.sea.id, &selection.stack).map_err(|_| CombatError::InvalidBombardmentSelection)?;
    }

    let mut selected_total: BTreeMap<TerritoryId, u16> = BTreeMap::new();
    let mut selected_arrived: BTreeMap<TerritoryId, u16> = BTreeMap::new();
    for selection in selections {
        let total = selected_total.entry(selection.sea.id).or_insert(0u16);
        *total = total.saturating_add(selection.stack.count);
        if selection.stack.moved {
            let arrived = selected_arrived.entry(selection.sea.id).or_insert(0u16);
            *arrived = arrived.saturating_add(selection.stack.count);
        }
    }

    for sea in state.invading_sea_zones(&land, board) {
        if state.turn_history.has_combat_concluded(sea) {
            continue;
        }
        let cap = state.turn_history.combat_unload_count(sea, land.id, state.current_power());
        let selected = selected_total.get(&sea).copied().unwrap_or(0);
        if selected > cap {
            return Err(CombatError::BombardOverCap {
                sea,
                land: land.id,
                selected,
                cap,
            });
        }
        let min_arrived = min_arrived(state, board, sea, land);
        let arrived = selected_arrived.get(&sea).copied().unwrap_or(0);
        if arrived < min_arrived {
            return Err(CombatError::BombardBelowMinArrived {
                sea,
                land: land.id,
                selected: arrived,
                min: min_arrived,
            });
        }
    }
    Ok(())
}

fn mark_fired<'a>(board: &mut BoardPlacements<'a>, selections: &[BombardSelection<'a>]) -> Result<(), CombatError> {
    for selection in selections {
        board.take_stack(selection.sea.id, &selection.stack).map_err(|_| CombatError::InvalidBombardmentSelection)?;
        let mut fired = selection.stack.clone().with_moved(true);
        fired.abilities.bombarded = Some(true);
        board.add_stack(selection.sea, fired).map_err(|_| CombatError::InvalidBombardmentSelection)?;
    }
    board.consolidate_stacks();
    Ok(())
}

pub(crate) fn min_arrived(state: &GameState<'_>, board: &BoardTopology<'_>, sea: TerritoryId, land: TerritoryDef<'_>) -> u16 {
    let arrived =
        eligible_ships_in_sea(&state.board, state.current_power(), sea).filter(|stack| stack.moved).map(|stack| stack.count).fold(0u16, u16::saturating_add);
    let other_cap = remaining_other_unload_cap(state, board, sea, land.id);
    arrived.saturating_sub(other_cap)
}

fn remaining_other_unload_cap(state: &GameState<'_>, board: &BoardTopology<'_>, sea: TerritoryId, this_land: TerritoryId) -> u16 {
    let current = state.current_power();
    let mut cap = 0u16;
    for unit_move in &state.turn_history.combat_unloads {
        for (from, land) in unit_move.unloads_with_location() {
            if from.id != sea || land.id == this_land {
                continue;
            }
            if state.next_amphibious_step(land, board).is_some() {
                cap = cap.saturating_add(crate::domain::turn_history::announced_own_unload_cargo_count(unit_move, current));
            }
        }
    }
    cap
}

pub(crate) fn eligible_ships_in_sea<'a>(board: &'a BoardPlacements<'a>, current: PowerDef<'a>, sea: TerritoryId) -> impl Iterator<Item = &'a UnitStack<'a>> {
    board.stacks_in(sea).iter().filter(move |stack| is_eligible_firer(current, stack))
}

fn is_eligible_firer(current: PowerDef<'_>, stack: &UnitStack<'_>) -> bool {
    stack.power.id == current.id && stack.unit.bombard_attack().is_some() && stack.abilities.bombarded != Some(true)
}

#[cfg(test)]
mod tests {
    use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::*;
    use crate::action::NextPhaseError;
    use crate::domain::api::convert::test::{
        bombard_selection, press, resolve_combat_kind, select_attacker_casualties, select_bombard_casualty, select_bombardment, select_defender_casualties,
    };
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitDomain};
    use crate::domain::catalog::test::{BLUE, HIT, MISS, RED, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
    use crate::domain::phase::{CombatStep, TurnPhase};
    use crate::domain::stack::BattleSide;
    use crate::domain::stack::BoardLayer;
    use crate::domain::stack::test::combat_unload_announce;
    use crate::random::test::TestCombatRng;
    use std::collections::BTreeSet;

    const CHANNEL: u16 = 0;
    const BEACH: u16 = 1;
    const RED_SEA: u16 = 2;
    const INFANTRY: u16 = 0;
    const BATTLESHIP: u16 = 1;
    const DESTROYER: u16 = 2;
    const TRANSPORT: u16 = 3;
    const SECOND: u16 = 3;

    fn bombard_select_config() -> GameConfig {
        GameConfigBuilder::new("bombard-select")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![
                UNIT_INFANTRY.clone(),
                Unit::new(UnitDomain::Sea, CombatStats::new(4, 4, 2, 20), HitConstraint::Any, [UnitAbility::bombard(4)]),
                UNIT_DESTROYER.clone(),
                UNIT_TRANSPORT.clone(),
            ])
            .catalog_territories(vec![Territory::sea(), Territory::land(1, BLUE), Territory::sea(), Territory::land(1, BLUE)])
            .edges([(CHANNEL, BEACH), (RED_SEA, BEACH), (CHANNEL, SECOND)])
            .expect_build("bombard-select ruleset")
    }

    fn power<'a>(game_config: &'a GameConfig, id: u16) -> PowerDef<'a> {
        PowerDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(PowerId::new(id)))
    }

    fn unit<'a>(game_config: &'a GameConfig, id: u16) -> UnitDef<'a> {
        UnitDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(UnitId::new(id)))
    }

    fn territory<'a>(game_config: &'a GameConfig, id: u16) -> TerritoryDef<'a> {
        TerritoryDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(TerritoryId::new(id)))
    }

    fn place<'a>(state: &mut GameState<'a>, at: TerritoryDef<'a>, power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, moved: bool) {
        state.board.layer_mut(BoardLayer::Default).merge(at, UnitStack::new(power, unit, count).with_moved(moved)).unwrap();
    }

    fn set_unload<'a>(game_config: &'a GameConfig, state: &mut GameState<'a>, sea: u16, land: u16, count: u16) {
        let red = power(game_config, RED);
        state.turn_history.combat_unloads.push(combat_unload_announce(
            territory(game_config, sea),
            territory(game_config, land),
            red,
            unit(game_config, TRANSPORT),
            UnitStack::new(red, unit(game_config, INFANTRY), count),
        ));
    }

    fn beach_assault<'a>(game_config: &'a GameConfig, state: &mut GameState<'a>, unload: u16) {
        let beach = territory(game_config, BEACH);
        let red = power(game_config, RED);
        let blue = power(game_config, BLUE);
        place(state, beach, red, unit(game_config, INFANTRY), unload, false);
        place(state, beach, blue, unit(game_config, INFANTRY), 1, false);
        state.turn_history.combat_unloads.clear();
        set_unload(game_config, state, CHANNEL, BEACH, unload);
        state.phase = TurnPhase::CombatSelectBattle;
    }

    fn wire_from_sea(game_config: &GameConfig, state: &GameState<'_>, sea: TerritoryDef<'_>) -> crate::domain::api::openapi_gen::UnitStack {
        let stack = state.board.stacks_in(sea.id).iter().find(|s| s.unit.id == UnitId::new(BATTLESHIP)).expect("battleship in sea");
        UnitStack::to_wire(&game_config.try_catalogs().expect("validated"), stack)
    }

    #[test]
    fn land_battle_pauses_for_select_when_unfought_sea_has_ships() {
        let mut rng = TestCombatRng::new();
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, false);

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::SelectBombardment
            }
        );
        assert_eq!(state.acting_power(false).id, power(&game_config, RED).id);
    }

    #[test]
    fn empty_select_is_legal_for_staying_only_ships() {
        let mut rng = TestCombatRng::new();
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, false);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(Vec::new()),
                &mut rng,
            )
            .unwrap();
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
        let staying = state.board.stacks_in(channel.id).iter().find(|s| s.unit.id == UnitId::new(BATTLESHIP)).unwrap();
        assert!(!staying.moved);
        assert_eq!(staying.abilities.bombarded, Some(false));
    }

    #[test]
    fn selecting_a_stayer_sets_moved_and_bombarded() {
        let mut rng = TestCombatRng::new();
        rng.constant(HIT);
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let beach = territory(&game_config, BEACH);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, false);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();

        let stack = wire_from_sea(&game_config, &state, channel);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(vec![bombard_selection(channel.id, beach.id, stack)]),
                &mut rng,
            )
            .unwrap();
        let fired = state.board.stacks_in(channel.id).iter().find(|s| s.unit.id == UnitId::new(BATTLESHIP)).unwrap();
        assert!(fired.moved);
        assert_eq!(fired.abilities.bombarded, Some(true));
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::BombardCasualties
            }
        );
    }

    #[test]
    fn omitting_an_arrived_ship_is_rejected() {
        let mut rng = TestCombatRng::new();
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, true);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(Vec::new()),
                &mut rng,
            )
            .unwrap_err();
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
        let mut rng = TestCombatRng::new();
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let beach = territory(&game_config, BEACH);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 2, false);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();

        let stack = wire_from_sea(&game_config, &state, channel);
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(vec![bombard_selection(channel.id, beach.id, stack)]),
                &mut rng,
            )
            .unwrap_err();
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
        let mut rng = TestCombatRng::new();
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, true);
        state.turn_history.combat_unloads.clear();
        set_unload(&game_config, &mut state, CHANNEL, BEACH, 1);
        state.turn_history.concluded_combats = BTreeSet::from([TerritoryId::new(CHANNEL)]);

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();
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
        let mut rng = TestCombatRng::new();
        rng.constant(HIT);
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 1, false);
        place(&mut state, channel, power(&game_config, BLUE), unit(&game_config, DESTROYER), 1, false);

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();
        assert_eq!(state.active_battle.as_ref().unwrap().territory.id, TerritoryId::new(CHANNEL));
        assert!(!state.turn_history.has_combat_concluded(TerritoryId::new(CHANNEL)));

        while state.active_battle.as_ref().map(|b| b.territory.id) == Some(TerritoryId::new(CHANNEL)) {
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
                        state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum::<u16>();
                    state
                        .play_wire(
                            &catalogs,
                            &ruleset,
                            &GameConfigOptionalRules::default(),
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
                        state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum::<u16>();
                    state
                        .play_wire(
                            &catalogs,
                            &ruleset,
                            &GameConfigOptionalRules::default(),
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
                    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &press(), &mut rng).unwrap();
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
        let mut rng = TestCombatRng::new();
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatSelectBattle;
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(Vec::new()),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::CombatSelectBattle,
            }
        );
    }

    #[test]
    fn partial_staying_selection_under_cap_is_legal() {
        let mut rng = TestCombatRng::new();
        rng.constant(HIT);
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let beach = territory(&game_config, BEACH);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        beach_assault(&game_config, &mut state, 1);
        place(&mut state, channel, power(&game_config, RED), unit(&game_config, BATTLESHIP), 2, false);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();

        let mut stack = wire_from_sea(&game_config, &state, channel);
        stack.count = 1;
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(vec![bombard_selection(channel.id, beach.id, stack)]),
                &mut rng,
            )
            .unwrap();
        let fired = state.board.stacks_in(channel.id).iter().find(|s| s.unit.id == UnitId::new(BATTLESHIP) && s.abilities.bombarded == Some(true)).unwrap();
        let unfired = state.board.stacks_in(channel.id).iter().find(|s| s.unit.id == UnitId::new(BATTLESHIP) && s.abilities.bombarded != Some(true)).unwrap();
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
        let mut rng = TestCombatRng::new();
        rng.constant(HIT);
        let game_config = bombard_select_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let channel = territory(&game_config, CHANNEL);
        let beach = territory(&game_config, BEACH);
        let second = territory(&game_config, SECOND);
        let red = power(&game_config, RED);
        let blue = power(&game_config, BLUE);
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        place(&mut state, beach, red, unit(&game_config, INFANTRY), 1, false);
        place(&mut state, beach, blue, unit(&game_config, INFANTRY), 1, false);
        place(&mut state, second, red, unit(&game_config, INFANTRY), 1, false);
        place(&mut state, second, blue, unit(&game_config, INFANTRY), 1, false);
        place(&mut state, channel, red, unit(&game_config, BATTLESHIP), 2, true);
        state.turn_history.combat_unloads.clear();
        set_unload(&game_config, &mut state, CHANNEL, BEACH, 1);
        set_unload(&game_config, &mut state, CHANNEL, SECOND, 1);
        state.phase = TurnPhase::CombatSelectBattle;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(BEACH), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();
        let empty = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(Vec::new()),
                &mut rng,
            )
            .unwrap_err();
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
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(vec![bombard_selection(channel.id, beach.id, stack)]),
                &mut rng,
            )
            .unwrap();
        assert_eq!(
            state
                .board
                .stacks_in(channel.id)
                .iter()
                .filter(|s| s.unit.id == UnitId::new(BATTLESHIP) && s.abilities.bombarded == Some(true))
                .map(|s| s.count)
                .sum::<u16>(),
            1
        );
        assert_eq!(
            state
                .board
                .stacks_in(channel.id)
                .iter()
                .filter(|s| s.unit.id == UnitId::new(BATTLESHIP) && s.abilities.bombarded != Some(true))
                .map(|s| s.count)
                .sum::<u16>(),
            1
        );

        rng.constant(MISS);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombard_casualty(BLUE, INFANTRY, 1),
                &mut rng,
            )
            .unwrap();
        assert!(state.active_battle.is_none());

        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat_kind(TerritoryId::new(SECOND), BattleKind::Amphibious),
                &mut rng,
            )
            .unwrap();
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::SelectBombardment
            }
        );

        let fired = state.board.stacks_in(channel.id).iter().find(|s| s.unit.id == UnitId::new(BATTLESHIP) && s.abilities.bombarded == Some(true)).unwrap();
        let fired_err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(vec![bombard_selection(channel.id, second.id, UnitStack::to_wire(&catalogs, fired))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(fired_err, NextPhaseError::Combat(CombatError::InvalidBombardmentSelection));

        let remaining = state.board.stacks_in(channel.id).iter().find(|s| s.unit.id == UnitId::new(BATTLESHIP) && s.abilities.bombarded != Some(true)).unwrap();
        rng.constant(HIT);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_bombardment(vec![bombard_selection(channel.id, second.id, UnitStack::to_wire(&catalogs, remaining))]),
                &mut rng,
            )
            .unwrap();
        assert_eq!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::BombardCasualties
            }
        );
        assert!(state.board.stacks_in(channel.id).iter().all(|s| s.unit.id != UnitId::new(BATTLESHIP) || s.abilities.bombarded == Some(true)));
    }
}
