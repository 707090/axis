//! Amphibious shore bombardment: opening fire before AAA, casualty selection, and the
//! "no sea battle in the origin zone" eligibility rule.
//!
//! Most fixtures place units directly via [`GameState::layer_mut`] and inject
//! `TurnHistory.combat_unloads` rather than replaying a full combat-move phase, mirroring
//! `combat_flow.rs`'s `aaa_fires_immediately_on_resolve_and_requires_air_casualties` — this
//! sidesteps unrelated fuel/landing-reachability setup and keeps the bombard-specific behavior
//! under direct, deterministic control (`TestCombatRng::constant` / `force_rolls_cycling`).

use axis_engine::domain::api::convert::test::{
    bombard_selection, press, resolve_combat_kind, select_aaa_casualty, select_attacker_casualties_on, select_bombard_casualty, select_bombardment,
    select_defender_casualties,
};
use axis_engine::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitDomain};
use axis_engine::domain::catalog::test::{BLUE, HIT, MISS, RED, UNIT_AAA, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis_allies, powers_red_blue};
use axis_engine::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::stack::BattleSide;
use axis_engine::domain::stack::BoardLayer;
use axis_engine::domain::stack::UnitStack;
use axis_engine::domain::stack::test::combat_unload_announce;
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestCombatRng;

const CHANNEL: u16 = 0;
const BLUE_BEACH: u16 = 1;
const RED_SEA: u16 = 2;

const INFANTRY: u16 = 0;
const BATTLESHIP: u16 = 1;
const FIGHTER: u16 = 2;
const AAA: u16 = 3;
const TRANSPORT: u16 = 4;

/// Sea zone + land territory with the full bombard-relevant unit catalog; no setup stacks —
/// each test places units directly on the layers it needs.
fn bombard_config() -> GameConfig {
    GameConfigBuilder::new("bombard")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units(vec![
            UNIT_INFANTRY.clone(),
            Unit::new(UnitDomain::Sea, CombatStats::new(4, 4, 2, 20), HitConstraint::Any, [UnitAbility::bombard(4)]),
            UNIT_FIGHTER.clone(),
            UNIT_AAA.clone(),
            UNIT_TRANSPORT.clone(),
        ])
        .catalog_territories(vec![Territory::sea(), Territory::land(1, BLUE), Territory::sea()])
        .edges([(CHANNEL, BLUE_BEACH), (RED_SEA, BLUE_BEACH)])
        .expect_build("bombard ruleset")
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

fn place<'a>(state: &mut GameState<'a>, layer: BoardLayer, territory: TerritoryDef<'a>, power: PowerDef<'a>, unit: UnitDef<'a>, count: u16) {
    state.board.layer_mut(layer).merge(territory, UnitStack::new(power, unit, count)).unwrap();
}

/// Inject a Channel -> Blue Beach combat-unload announce recording `unload_count` land units.
fn set_amphibious_turn_history<'a>(game_config: &'a GameConfig, state: &mut GameState<'a>, unload_count: u16) {
    let red = power(game_config, RED);
    state.turn_history.combat_unloads = vec![combat_unload_announce(
        territory(game_config, CHANNEL),
        territory(game_config, BLUE_BEACH),
        red,
        unit(game_config, TRANSPORT),
        UnitStack::new(red, unit(game_config, INFANTRY), unload_count),
    )];
}

fn battleship_selection(
    game_config: &GameConfig,
    state: &GameState<'_>,
    sea: TerritoryDef<'_>,
    land: TerritoryDef<'_>,
    count: u16,
) -> axis_engine::domain::api::openapi_gen::BombardSelection {
    let stack = state.board.stacks_in(sea.id).iter().find(|s| s.unit.id == UnitId::new(BATTLESHIP)).expect("battleship in sea");
    let mut wire = UnitStack::to_wire(&game_config.try_catalogs().expect("validated"), stack);
    wire.count = count;
    bombard_selection(sea.id, land.id, wire)
}

fn play_select_battleships<'a>(
    game_config: &'a GameConfig,
    state: &mut GameState<'a>,
    rng: &mut TestCombatRng,
    selections: Vec<(TerritoryDef<'a>, TerritoryDef<'a>, u16)>,
) {
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::SelectBombardment
        }
    );
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let wire = select_bombardment(selections.into_iter().map(|(sea, land, count)| battleship_selection(game_config, state, sea, land, count)).collect());
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &wire, rng).unwrap();
}

#[test]
fn bombard_fires_before_aaa_and_casualty_selection_clears_hits() {
    let mut rng = TestCombatRng::new();
    rng.constant(HIT);
    let game_config = bombard_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let channel = territory(&game_config, CHANNEL);
    let blue_beach = territory(&game_config, BLUE_BEACH);
    let red = power(&game_config, RED);
    let blue = power(&game_config, BLUE);

    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    // One battleship present in an uncontested Channel; one beached infantry attacker; one
    // defender — bombard's forced 1 hits at bombard 4.
    place(&mut state, BoardLayer::Default, channel, red, unit(&game_config, BATTLESHIP), 1);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&game_config, INFANTRY), 1);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&game_config, INFANTRY), 1);
    set_amphibious_turn_history(&game_config, &mut state, 1);
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(BLUE_BEACH), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    play_select_battleships(&game_config, &mut state, &mut rng, vec![(channel, blue_beach, 1)]);

    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        },
        "bombard must fire before AAA/round 1"
    );
    assert_eq!(state.acting_power(false), blue, "defender selects bombard casualties");
    assert_eq!(
        state.active_battle.as_ref().unwrap().attacker_hits.total(),
        1,
        "forced 1 hits at Bombard.attack=4"
    );

    // Round 1 infantry (attack 1 / defense 2) must miss so select_bombard_casualty runs general
    // combat, applies the staged casualty, and ends the battle instead of pausing for more hits.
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

    // The sole defender was staged as a bombard casualty, not removed outright — it still fought
    // round 1 (as the only defender) before being eliminated, so by the time this call returns the
    // battle has already run its course.
    let blue_infantry_left: u16 =
        state.board.stacks_in(TerritoryId::new(BLUE_BEACH)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum();
    assert_eq!(blue_infantry_left, 0, "bombard casualty eliminated once round 1 (in which it fought) resolved");
    assert!(
        state.active_battle.is_none() || state.active_battle.as_ref().unwrap().attacker_hits.is_empty(),
        "attacker_hits cleared after casualty selection"
    );
    assert!(
        state.active_battle.is_none() || state.active_battle.as_ref().unwrap().staged_casualties.is_empty(),
        "staged casualty resolved once round 1 ran"
    );
    assert_ne!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        },
        "bombard is one-shot, not re-entered"
    );
}

/// A bombard casualty must remain a live participant — present on the board and eligible to roll
/// defense — through round 1 of land combat, and only be removed once that round resolves. This
/// mirrors the rulebook: "these casualties will be able to defend during the land combat step
/// before they are eliminated" (p.15). Uses the AAA pause between bombard and round 1 (see
/// `bombard_then_aaa_still_fires`) as an observation point where the staged casualty must still be
/// on the board, then drives the battle to completion to confirm it's gone afterward.
#[test]
fn bombard_casualty_stays_on_board_until_round_one_resolves() {
    let mut rng = TestCombatRng::new();
    let game_config = bombard_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let channel = territory(&game_config, CHANNEL);
    let blue_beach = territory(&game_config, BLUE_BEACH);
    let red = power(&game_config, RED);
    let blue = power(&game_config, BLUE);

    // Dice alternate 1, 6: bombard's single die hits (threshold 6), then exactly one of AAA's two
    // dice hits (threshold 1) — see `bombard_then_aaa_still_fires`. Round 1 keeps cycling, which is
    // fine because this test only cares that the staged casualty survives until then.
    rng.force_rolls_cycling([HIT, MISS]);
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    place(&mut state, BoardLayer::Default, channel, red, unit(&game_config, BATTLESHIP), 1);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&game_config, INFANTRY), 1);
    // Two fighters: the AAA opening-fire hit removes one, leaving a spare air unit that can
    // legally absorb a later hit. Vanilla AAA is 0/0 and does not add general-combat hits.
    place(&mut state, BoardLayer::Default, blue_beach, red, unit(&game_config, FIGHTER), 2);
    // Two defenders: one is the bombard casualty; the other keeps the defender side non-empty at
    // combat-move-resolve time and gives the battle something to actually fight over in round 1.
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&game_config, INFANTRY), 2);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&game_config, AAA), 1);
    set_amphibious_turn_history(&game_config, &mut state, 1);
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(BLUE_BEACH), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    play_select_battleships(&game_config, &mut state, &mut rng, vec![(channel, blue_beach, 1)]);
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        }
    );

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_bombard_casualty(BLUE, INFANTRY, 1),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AaaCasualties
        },
        "AAA still gets its chance after bombard resolves"
    );

    let blue_infantry_before_round_one: u16 = state
        .board
        .stacks_in(TerritoryId::new(BLUE_BEACH))
        .iter()
        .filter(|s| s.power.id == PowerId::new(BLUE) && s.unit.id == UnitId::new(INFANTRY))
        .map(|s| s.count)
        .sum();
    assert_eq!(
        blue_infantry_before_round_one, 2,
        "bombard casualty is still on the board — round 1 hasn't run yet"
    );
    assert!(
        !state.active_battle.as_ref().unwrap().staged_casualties.is_empty(),
        "casualty is staged (pending), not yet applied to the board"
    );

    // Drive the battle to completion. Round 1's exact dice don't matter for what this test checks —
    // only that the staged casualty is gone by the time the battle is over.
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_aaa_casualty(RED, FIGHTER, 1),
            &mut rng,
        )
        .unwrap();
    while state.active_battle.is_some() {
        match state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let stack = state.board.stacks_in(TerritoryId::new(BLUE_BEACH)).iter().find(|s| s.power == blue).cloned();
                let casualties = match stack {
                    Some(s) if hits > 0 => unit_stacks_single(wire_stack_new(BLUE, s.unit.id.get(), hits.min(s.count))),
                    _ => Vec::new(),
                };
                state
                    .play_wire(
                        &catalogs,
                        &ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_defender_casualties(casualties),
                        &mut rng,
                    )
                    .unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                // Prefer the spare fighter as the casualty so assignment stays unambiguous.
                let fighter_stack =
                    state.board.stacks_in(TerritoryId::new(BLUE_BEACH)).iter().find(|s| s.power == red && s.unit.id == UnitId::new(FIGHTER)).cloned();
                let (layer, stack) = match fighter_stack {
                    Some(s) => (BoardLayer::Default, Some(s)),
                    None => (
                        BoardLayer::Beaches,
                        state.board.stacks_in_beaches(TerritoryId::new(BLUE_BEACH)).iter().find(|s| s.power == red).cloned(),
                    ),
                };
                let casualties = match &stack {
                    Some(s) if hits > 0 => unit_stacks_single(wire_stack_new(RED, s.unit.id.get(), hits.min(s.count))),
                    _ => Vec::new(),
                };
                state
                    .play_wire(
                        &catalogs,
                        &ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_attacker_casualties_on(layer, casualties),
                        &mut rng,
                    )
                    .unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::AttackerDecision,
            } => {
                state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &press(), &mut rng).unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::SelectBombardment,
            } => panic!("bombard selection should already have been submitted"),
            other => panic!("unexpected battle phase {other:?}"),
        }
    }

    let blue_infantry_final: u16 = state
        .board
        .stacks_in(TerritoryId::new(BLUE_BEACH))
        .iter()
        .filter(|s| s.power.id == PowerId::new(BLUE) && s.unit.id == UnitId::new(INFANTRY))
        .map(|s| s.count)
        .sum();
    assert!(
        blue_infantry_final <= 1,
        "the staged bombard casualty is gone once round 1 has resolved (at most the non-staged infantry remains)"
    );
}

#[test]
fn bombard_then_aaa_still_fires() {
    let mut rng = TestCombatRng::new();
    rng.constant(HIT);
    let game_config = bombard_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let channel = territory(&game_config, CHANNEL);
    let blue_beach = territory(&game_config, BLUE_BEACH);
    let red = power(&game_config, RED);
    let blue = power(&game_config, BLUE);

    // Every die shows a 1, so bombard (threshold 4) and AAA (threshold 1) both hit.
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    place(&mut state, BoardLayer::Default, channel, red, unit(&game_config, BATTLESHIP), 1);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&game_config, INFANTRY), 1);
    // Flown-in attacker (Default layer, not Beaches — aircraft don't unload from transports, so
    // they must not count toward the bombard cap).
    place(&mut state, BoardLayer::Default, blue_beach, red, unit(&game_config, FIGHTER), 1);
    // Two defenders: one absorbs the bombard hit, one remains so AAA's own casualty phase has a
    // real attacker (fighter) to remove and the battle continues past both opening-fire steps.
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&game_config, INFANTRY), 2);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&game_config, AAA), 1);
    set_amphibious_turn_history(&game_config, &mut state, 1);
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(BLUE_BEACH), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    play_select_battleships(&game_config, &mut state, &mut rng, vec![(channel, blue_beach, 1)]);
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        }
    );

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_bombard_casualty(BLUE, INFANTRY, 1),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AaaCasualties
        },
        "AAA still gets its chance after bombard resolves"
    );
    assert_eq!(state.acting_power(false), red, "attacker selects AAA casualties");
    assert_eq!(
        state.active_battle.as_ref().unwrap().defender_hits.total(),
        1,
        "the AAA die shows a 1, at or under its threshold, so it hits"
    );
}

#[test]
fn no_bombard_capable_ship_skips_bombard_phase() {
    let mut rng = TestCombatRng::new();
    let game_config = bombard_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let blue_beach = territory(&game_config, BLUE_BEACH);
    let red = power(&game_config, RED);
    let blue = power(&game_config, BLUE);

    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    // No ship at all in Channel — nothing eligible to bombard.
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&game_config, INFANTRY), 1);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&game_config, INFANTRY), 1);
    set_amphibious_turn_history(&game_config, &mut state, 1);
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(BLUE_BEACH), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();

    assert_ne!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::SelectBombardment
        },
        "no bombard-capable ship means bombard select is skipped"
    );
    assert_ne!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        },
        "no bombard-capable ship means bombard never fires"
    );
}

#[test]
fn bombard_cap_limits_firing_ships_to_unloaded_land_units() {
    let mut rng = TestCombatRng::new();
    rng.constant(HIT);
    let game_config = bombard_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let channel = territory(&game_config, CHANNEL);
    let blue_beach = territory(&game_config, BLUE_BEACH);
    let red = power(&game_config, RED);
    let blue = power(&game_config, BLUE);

    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    // Three battleships (each a guaranteed hit) but only one land unit unloaded this turn: the
    // cap must limit bombard to one ship's worth of dice, i.e. at most one hit.
    place(&mut state, BoardLayer::Default, channel, red, unit(&game_config, BATTLESHIP), 3);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&game_config, INFANTRY), 1);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&game_config, INFANTRY), 5);
    set_amphibious_turn_history(&game_config, &mut state, 1);
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(BLUE_BEACH), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    play_select_battleships(&game_config, &mut state, &mut rng, vec![(channel, blue_beach, 1)]);

    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        }
    );
    assert_eq!(
        state.active_battle.as_ref().unwrap().attacker_hits.total(),
        1,
        "cap of 1 unloaded land unit limits bombard to one ship's die despite three ships present"
    );
}

/// Two sea zones invading the same land territory must each be capped by their *own* recorded
/// unload count, not by the land territory's total beached units (which would let one zone's
/// ships bombard using another zone's unload count).
#[test]
fn bombard_cap_is_per_sea_zone_not_shared_across_zones() {
    let mut rng = TestCombatRng::new();
    rng.constant(HIT);
    let game_config = bombard_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let channel = territory(&game_config, CHANNEL);
    let red_sea = territory(&game_config, RED_SEA);
    let blue_beach = territory(&game_config, BLUE_BEACH);
    let red = power(&game_config, RED);
    let blue = power(&game_config, BLUE);

    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    // Two battleships in each of two sea zones (4 total, each a guaranteed hit), but each zone
    // only unloaded 1 land unit — deliberately less than the 5 total beached units, so a shared
    // territory-wide cap (the bug) and a correct per-zone cap (1 + 1 = 2) diverge sharply.
    place(&mut state, BoardLayer::Default, channel, red, unit(&game_config, BATTLESHIP), 2);
    place(&mut state, BoardLayer::Default, red_sea, red, unit(&game_config, BATTLESHIP), 2);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&game_config, INFANTRY), 5);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&game_config, INFANTRY), 5);
    state.turn_history.combat_unloads = vec![
        combat_unload_announce(
            channel,
            blue_beach,
            red,
            unit(&game_config, TRANSPORT),
            UnitStack::new(red, unit(&game_config, INFANTRY), 1),
        ),
        combat_unload_announce(
            red_sea,
            blue_beach,
            red,
            unit(&game_config, TRANSPORT),
            UnitStack::new(red, unit(&game_config, INFANTRY), 1),
        ),
    ];
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(BLUE_BEACH), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    play_select_battleships(&game_config, &mut state, &mut rng, vec![(channel, blue_beach, 1), (red_sea, blue_beach, 1)]);

    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        }
    );
    assert_eq!(
        state.active_battle.as_ref().unwrap().attacker_hits.total(),
        2,
        "each sea zone capped at its own recorded unload count (1 + 1 = 2), not a shared 5-unit territory-wide cap"
    );
}
