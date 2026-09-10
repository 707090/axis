//! Amphibious shore bombardment: opening fire before AAA, casualty selection, and the
//! "no sea battle in the origin zone" eligibility rule.
//!
//! Most fixtures place units directly via [`GameState::layer_mut`] and inject
//! [`TurnHistory::from_parts`] rather than replaying a full combat-move phase, mirroring
//! `combat_flow.rs`'s `aaa_fires_immediately_on_resolve_and_requires_air_casualties` — this
//! sidesteps unrelated fuel/landing-reachability setup and keeps the bombard-specific behavior
//! under direct, deterministic control (seed-chosen so `roll_hits` outcomes are known).

use std::collections::BTreeSet;

use axis_engine::action::{MovementError, NextPhaseError, TurnPhase};
use axis_engine::domain::api::convert::{unit_stacks_single, wire_load, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_unload};
use axis_engine::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter,
    UnitFilterInclude,
};
use axis_engine::domain::board_layer::BoardLayer;
use axis_engine::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::domain::stack::UnitStack;
use axis_engine::domain::state::GameState;
use axis_engine::domain::turn_history::TurnHistory;
use axis_engine::test_support::ids::{ALLIES, AXIS, BLUE, RED};
use axis_engine::test_support::{
    bombard_commitment, combat_move_with_bombard, press, resolve_combat, select_aaa_casualty, select_attacker_casualties_on, select_bombard_casualty,
    select_defender_casualties,
};

const CHANNEL: u16 = 0;
const BLUE_BEACH: u16 = 1;
const RED_SEA: u16 = 2;

const INFANTRY: u16 = 0;
const BATTLESHIP: u16 = 1;
const FIGHTER: u16 = 2;
const AAA: u16 = 3;

/// Sea zone + land territory with the full bombard-relevant unit catalog; no setup stacks —
/// each test places units directly on the layers it needs.
fn bombard_ruleset() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "bombard",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new(
                "Battleship",
                UnitDomain::Sea,
                CombatStats::new(4, 4, 2, 20),
                HitConstraint::Any,
                [UnitAbility::bombard(6)],
            ),
            Unit::new("Fighter", UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, []),
            Unit::new(
                "AAA",
                UnitDomain::Land,
                CombatStats::new(0, 1, 1, 5),
                HitConstraint::Air,
                [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
            ),
        ],
        vec![Territory::sea("Channel"), Territory::land("Blue Beach", 1, BLUE), Territory::sea("Red Sea")],
        vec![],
        vec![(CHANNEL, BLUE_BEACH), (RED_SEA, BLUE_BEACH)],
        Vec::<(u16, axis_engine::domain::api::openapi_gen::UnitStack)>::new(),
        Vec::<(u16, u16)>::new(),
    )
    .expect("bombard ruleset")
}

fn power<'a>(loaded: &'a LoadedRuleset, id: u16) -> PowerDef<'a> {
    PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(id)))
}

fn unit<'a>(loaded: &'a LoadedRuleset, id: u16) -> UnitDef<'a> {
    UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(id)))
}

fn territory<'a>(loaded: &'a LoadedRuleset, id: u16) -> TerritoryDef<'a> {
    TerritoryDef::expect_from_wire(&loaded.catalogs, &(TerritoryId::new(id)))
}

fn place<'a>(state: &mut GameState<'a>, layer: BoardLayer, territory: TerritoryDef<'a>, power: PowerDef<'a>, unit: UnitDef<'a>, count: u16) {
    state.layer_mut(layer).merge(territory, UnitStack::new(power, unit, count)).unwrap();
}

/// Inject a Channel -> Blue Beach combat-unload edge recording `unload_count` land units, a
/// matching shore-bombardment commitment of `unload_count` battleships from Channel (i.e. exactly
/// what a real Combat Move commit would allow — see `commit_bombard_commitments`), and,
/// optionally, mark Channel as a sea zone that hosted a battle this turn (forfeiting bombard for
/// every ship there). `unload_count` drives the per-sea-zone bombard cap directly — it need not
/// match how many units a test happens to place on the Beaches or Channel layers (a commitment
/// for more battleships than are actually present just resolves fewer eligible ships).
fn set_amphibious_turn_history<'a>(state: &mut GameState<'a>, unload_count: u16, channel_had_battle: bool) {
    let sea_zones_with_battle = if channel_had_battle {
        BTreeSet::from([TerritoryId::new(CHANNEL)])
    } else {
        BTreeSet::new()
    };
    state.turn_history = TurnHistory::from_parts(
        state.control.clone(),
        vec![(TerritoryId::new(CHANNEL), TerritoryId::new(BLUE_BEACH), unload_count)],
        Default::default(),
        sea_zones_with_battle,
        vec![(TerritoryId::new(CHANNEL), TerritoryId::new(BLUE_BEACH), UnitId::new(BATTLESHIP), unload_count)],
    );
}

#[test]
fn bombard_fires_before_aaa_and_casualty_selection_clears_hits() {
    let loaded = bombard_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let channel = territory(&loaded, CHANNEL);
    let blue_beach = territory(&loaded, BLUE_BEACH);
    let red = power(&loaded, RED);
    let blue = power(&loaded, BLUE);

    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
    // One battleship present in an uncontested Channel; one beached infantry attacker; one
    // defender — exactly enough for bombard's guaranteed (attack 6) hit to be checkable.
    place(&mut state, BoardLayer::Default, channel, red, unit(&loaded, BATTLESHIP), 1);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&loaded, INFANTRY), 1);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, INFANTRY), 1);
    set_amphibious_turn_history(&mut state, 1, false);
    state.phase = TurnPhase::CombatSelectBattle;

    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(BLUE_BEACH))).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatBombardCasualties, "bombard must fire before AAA/round 1");
    assert_eq!(state.acting_power(), blue, "defender selects bombard casualties");
    assert_eq!(
        state.active_battle.as_ref().unwrap().attacker_hits.total(),
        1,
        "guaranteed hit from Bombard.attack=6"
    );

    state.play_wire(catalogs, ruleset, &select_bombard_casualty(BLUE, INFANTRY, 1)).unwrap();

    // The sole defender was staged as a bombard casualty, not removed outright — it still fought
    // round 1 (as the only defender) before being eliminated, so by the time this call returns the
    // battle has already run its course.
    let blue_infantry_left: u16 = state.stacks_in(TerritoryId::new(BLUE_BEACH)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum();
    assert_eq!(blue_infantry_left, 0, "bombard casualty eliminated once round 1 (in which it fought) resolved");
    assert!(
        state.active_battle.is_none() || state.active_battle.as_ref().unwrap().attacker_hits.is_empty(),
        "attacker_hits cleared after casualty selection"
    );
    assert!(
        state.active_battle.is_none() || state.active_battle.as_ref().unwrap().staged_casualties.is_empty(),
        "staged casualty resolved once round 1 ran"
    );
    assert_ne!(state.phase, TurnPhase::CombatBombardCasualties, "bombard is one-shot, not re-entered");
}

/// A bombard casualty must remain a live participant — present on the board and eligible to roll
/// defense — through round 1 of land combat, and only be removed once that round resolves. This
/// mirrors the rulebook: "these casualties will be able to defend during the land combat step
/// before they are eliminated" (p.15). Uses the AAA pause between bombard and round 1 (see
/// `bombard_then_aaa_still_fires`) as an observation point where the staged casualty must still be
/// on the board, then drives the battle to completion to confirm it's gone afterward.
#[test]
fn bombard_casualty_stays_on_board_until_round_one_resolves() {
    let loaded = bombard_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let channel = territory(&loaded, CHANNEL);
    let blue_beach = territory(&loaded, BLUE_BEACH);
    let red = power(&loaded, RED);
    let blue = power(&loaded, BLUE);

    // Seed 117: bombard's die (threshold 6, always a hit) rolls first, then AAA's single die
    // (threshold 1) rolls a 1 — both hits are deterministic under this seed (see
    // `bombard_then_aaa_still_fires`).
    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 117);
    place(&mut state, BoardLayer::Default, channel, red, unit(&loaded, BATTLESHIP), 1);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&loaded, INFANTRY), 1);
    // Two fighters: the AAA opening-fire hit removes one, leaving a spare Air-domain unit that can
    // legally absorb a round-1 hit regardless of whether it came from blue's AAA (Air-only
    // hit_constraint) or blue's infantry (Any) — keeps casualty selection below unambiguous.
    place(&mut state, BoardLayer::Default, blue_beach, red, unit(&loaded, FIGHTER), 2);
    // Two defenders: one is the bombard casualty; the other keeps the defender side non-empty at
    // combat-move-resolve time and gives the battle something to actually fight over in round 1.
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, INFANTRY), 2);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, AAA), 1);
    set_amphibious_turn_history(&mut state, 1, false);
    state.phase = TurnPhase::CombatSelectBattle;

    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(BLUE_BEACH))).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatBombardCasualties);

    state.play_wire(catalogs, ruleset, &select_bombard_casualty(BLUE, INFANTRY, 1)).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatAaaCasualties, "AAA still gets its chance after bombard resolves");

    let blue_infantry_before_round_one: u16 = state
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
    state.play_wire(catalogs, ruleset, &select_aaa_casualty(RED, FIGHTER, 1)).unwrap();
    while state.active_battle.is_some() {
        match state.phase {
            TurnPhase::CombatDefenderCasualties => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let stack = state.stacks_in(TerritoryId::new(BLUE_BEACH)).iter().find(|s| s.power == blue).cloned();
                let casualties = match stack {
                    Some(s) if hits > 0 => unit_stacks_single(wire_stack_new(BLUE, s.unit.id.get(), hits.min(s.count))),
                    _ => Vec::new(),
                };
                state.play_wire(catalogs, ruleset, &select_defender_casualties(casualties)).unwrap();
            }
            TurnPhase::CombatAttackerCasualties => {
                let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                // Prefer the spare fighter (Air domain) as the casualty: it can legally absorb a
                // hit regardless of the firer's hit_constraint (Air-only or Any), unlike the
                // ground infantry, which an Air-only-constrained hit could not legally target.
                let fighter_stack = state.stacks_in(TerritoryId::new(BLUE_BEACH)).iter().find(|s| s.power == red && s.unit.id == UnitId::new(FIGHTER)).cloned();
                let (layer, stack) = match fighter_stack {
                    Some(s) => (BoardLayer::Default, Some(s)),
                    None => (
                        BoardLayer::Beaches,
                        state.stacks_in_beaches(TerritoryId::new(BLUE_BEACH)).iter().find(|s| s.power == red).cloned(),
                    ),
                };
                let casualties = match &stack {
                    Some(s) if hits > 0 => unit_stacks_single(wire_stack_new(RED, s.unit.id.get(), hits.min(s.count))),
                    _ => Vec::new(),
                };
                state.play_wire(catalogs, ruleset, &select_attacker_casualties_on(layer, casualties)).unwrap();
            }
            TurnPhase::CombatAttackerDecision => {
                state.play_wire(catalogs, ruleset, &press()).unwrap();
            }
            other => panic!("unexpected battle phase {other:?}"),
        }
    }

    let blue_infantry_final: u16 = state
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
    let loaded = bombard_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let channel = territory(&loaded, CHANNEL);
    let blue_beach = territory(&loaded, BLUE_BEACH);
    let red = power(&loaded, RED);
    let blue = power(&loaded, BLUE);

    // Seed 117: bombard's die (threshold 6, always a hit) rolls first, then AAA's single die
    // (threshold 1) rolls a 1 — both hits are deterministic under this seed.
    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 117);
    place(&mut state, BoardLayer::Default, channel, red, unit(&loaded, BATTLESHIP), 1);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&loaded, INFANTRY), 1);
    // Flown-in attacker (Default layer, not Beaches — aircraft don't unload from transports, so
    // they must not count toward the bombard cap).
    place(&mut state, BoardLayer::Default, blue_beach, red, unit(&loaded, FIGHTER), 1);
    // Two defenders: one absorbs the bombard hit, one remains so AAA's own casualty phase has a
    // real attacker (fighter) to remove and the battle continues past both opening-fire steps.
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, INFANTRY), 2);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, AAA), 1);
    set_amphibious_turn_history(&mut state, 1, false);
    state.phase = TurnPhase::CombatSelectBattle;

    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(BLUE_BEACH))).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatBombardCasualties);

    state.play_wire(catalogs, ruleset, &select_bombard_casualty(BLUE, INFANTRY, 1)).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatAaaCasualties, "AAA still gets its chance after bombard resolves");
    assert_eq!(state.acting_power(), red, "attacker selects AAA casualties");
    assert_eq!(
        state.active_battle.as_ref().unwrap().defender_hits.total(),
        1,
        "seed 117 guarantees the AAA die hits"
    );
}

#[test]
fn no_bombard_capable_ship_skips_bombard_phase() {
    let loaded = bombard_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let blue_beach = territory(&loaded, BLUE_BEACH);
    let red = power(&loaded, RED);
    let blue = power(&loaded, BLUE);

    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
    // No ship at all in Channel — nothing eligible to bombard.
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&loaded, INFANTRY), 1);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, INFANTRY), 1);
    set_amphibious_turn_history(&mut state, 1, false);
    state.phase = TurnPhase::CombatSelectBattle;

    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(BLUE_BEACH))).unwrap();

    assert_ne!(
        state.phase,
        TurnPhase::CombatBombardCasualties,
        "no bombard-capable ship means bombard never fires"
    );
}

#[test]
fn sea_battle_in_origin_zone_forfeits_bombard_even_for_a_surviving_ship() {
    let loaded = bombard_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let channel = territory(&loaded, CHANNEL);
    let blue_beach = territory(&loaded, BLUE_BEACH);
    let red = power(&loaded, RED);
    let blue = power(&loaded, BLUE);

    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
    // The battleship is present and would otherwise bombard, but Channel is marked as having
    // hosted a battle this turn — every ship there forfeits bombard regardless of outcome.
    place(&mut state, BoardLayer::Default, channel, red, unit(&loaded, BATTLESHIP), 1);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&loaded, INFANTRY), 1);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, INFANTRY), 1);
    set_amphibious_turn_history(&mut state, 1, true);
    state.phase = TurnPhase::CombatSelectBattle;

    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(BLUE_BEACH))).unwrap();

    assert_ne!(
        state.phase,
        TurnPhase::CombatBombardCasualties,
        "a sea zone that hosted a battle this turn forfeits bombard for all its ships"
    );
}

#[test]
fn bombard_cap_limits_firing_ships_to_unloaded_land_units() {
    let loaded = bombard_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let channel = territory(&loaded, CHANNEL);
    let blue_beach = territory(&loaded, BLUE_BEACH);
    let red = power(&loaded, RED);
    let blue = power(&loaded, BLUE);

    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
    // Three battleships (each a guaranteed hit) but only one land unit unloaded this turn: the
    // cap must limit bombard to one ship's worth of dice, i.e. at most one hit.
    place(&mut state, BoardLayer::Default, channel, red, unit(&loaded, BATTLESHIP), 3);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&loaded, INFANTRY), 1);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, INFANTRY), 5);
    set_amphibious_turn_history(&mut state, 1, false);
    state.phase = TurnPhase::CombatSelectBattle;

    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(BLUE_BEACH))).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatBombardCasualties);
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
    let loaded = bombard_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let channel = territory(&loaded, CHANNEL);
    let red_sea = territory(&loaded, RED_SEA);
    let blue_beach = territory(&loaded, BLUE_BEACH);
    let red = power(&loaded, RED);
    let blue = power(&loaded, BLUE);

    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
    // Two battleships in each of two sea zones (4 total, each a guaranteed hit), but each zone
    // only unloaded 1 land unit — deliberately less than the 5 total beached units, so a shared
    // territory-wide cap (the bug) and a correct per-zone cap (1 + 1 = 2) diverge sharply.
    place(&mut state, BoardLayer::Default, channel, red, unit(&loaded, BATTLESHIP), 2);
    place(&mut state, BoardLayer::Default, red_sea, red, unit(&loaded, BATTLESHIP), 2);
    place(&mut state, BoardLayer::Beaches, blue_beach, red, unit(&loaded, INFANTRY), 5);
    place(&mut state, BoardLayer::Default, blue_beach, blue, unit(&loaded, INFANTRY), 5);
    state.turn_history = TurnHistory::from_parts(
        state.control.clone(),
        vec![
            (TerritoryId::new(CHANNEL), TerritoryId::new(BLUE_BEACH), 1),
            (TerritoryId::new(RED_SEA), TerritoryId::new(BLUE_BEACH), 1),
        ],
        Default::default(),
        BTreeSet::new(),
        // One battleship committed from each sea zone — exactly the cap for its own recorded
        // unload count (1 + 1 = 2 total), matching what a real commit would allow.
        vec![
            (TerritoryId::new(CHANNEL), TerritoryId::new(BLUE_BEACH), UnitId::new(BATTLESHIP), 1),
            (TerritoryId::new(RED_SEA), TerritoryId::new(BLUE_BEACH), UnitId::new(BATTLESHIP), 1),
        ],
    );
    state.phase = TurnPhase::CombatSelectBattle;

    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(BLUE_BEACH))).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatBombardCasualties);
    assert_eq!(
        state.active_battle.as_ref().unwrap().attacker_hits.total(),
        2,
        "each sea zone capped at its own recorded unload count (1 + 1 = 2), not a shared 5-unit territory-wide cap"
    );
}

/// Combat-move-time validation for shore-bombardment commitments (a real amphibious assault via
/// transports, not the direct-`TurnHistory`-injection fixtures above): a sea zone with two land
/// targets and only one battleship, committing that one ship to bombard *both* targets.
fn overcommit_ruleset() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "bombard-overcommit",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new(
                "Battleship",
                UnitDomain::Sea,
                CombatStats::new(4, 4, 2, 20),
                HitConstraint::Any,
                [UnitAbility::bombard(6)],
            ),
            Unit::new(
                "Transport",
                UnitDomain::Sea,
                CombatStats::new(0, 0, 2, 7),
                HitConstraint::Any,
                [
                    UnitAbility::named(UnitAbilityTag::MoveLoading),
                    UnitAbility::named(UnitAbilityTag::Passive),
                    UnitAbility::cargo([CargoLayout {
                        slots: vec![CargoSlot {
                            min: 0,
                            max: 2,
                            filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![0] }),
                        }],
                    }]),
                ],
            ),
        ],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Beach A", 1, BLUE),
            Territory::land("Beach B", 1, BLUE),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16), (1u16, 3u16)],
        {
            let mut transports = wire_stack_carrier(RED, 2u16, Vec::new());
            transports.count = 2;
            vec![
                (0u16, wire_stack_new(RED, INFANTRY, 2)),
                (1u16, transports),
                (1u16, wire_stack_new(RED, BATTLESHIP, 1)),
            ]
        },
        Vec::<(u16, u16)>::new(),
    )
    .expect("bombard-overcommit ruleset")
}

#[test]
fn bombard_commitment_rejected_when_it_overcommits_one_ship_across_two_targets() {
    const TRANSPORT: u16 = 2;
    let loaded = overcommit_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;

    // Two transports (already in Channel) each unload 1 infantry into a different hostile beach —
    // a real amphibious assault feeding two land battles from one sea zone. Only one battleship is
    // present in Channel; committing it to bombard both beaches (1 ship each, 2 total) exceeds the
    // 1 ship actually there.
    let moves = vec![
        wire_move_with_actions(
            1u16,
            [wire_load(0u16, wire_stack_new(RED, INFANTRY, 1)), wire_unload(2u16)],
            wire_stack_carrier(RED, TRANSPORT, Vec::new()),
        ),
        wire_move_with_actions(
            1u16,
            [wire_load(0u16, wire_stack_new(RED, INFANTRY, 1)), wire_unload(3u16)],
            wire_stack_carrier(RED, TRANSPORT, Vec::new()),
        ),
    ];
    let commitments = vec![
        bombard_commitment(1u16, 2u16, RED, BATTLESHIP, 1),
        bombard_commitment(1u16, 3u16, RED, BATTLESHIP, 1),
    ];

    let err = state.play_wire(catalogs, ruleset, &combat_move_with_bombard(moves, commitments)).unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::InsufficientUnits {
            territory: TerritoryId::new(1),
            unit: UnitId::new(BATTLESHIP),
            need: 2,
            have: 1,
        })
    );
}

#[test]
fn bombard_commitment_rejected_when_sea_zone_is_hostile() {
    let loaded = bombard_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let channel = territory(&loaded, CHANNEL);
    let red = power(&loaded, RED);
    let blue = power(&loaded, BLUE);

    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
    place(&mut state, BoardLayer::Default, channel, red, unit(&loaded, BATTLESHIP), 1);
    // A live Blue fighter in Channel makes the sea zone hostile to Red — bombardment can't be
    // committed from a sea zone that isn't clear of enemy warships.
    place(&mut state, BoardLayer::Default, channel, blue, unit(&loaded, FIGHTER), 1);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_bombard(Vec::new(), vec![bombard_commitment(CHANNEL, BLUE_BEACH, RED, BATTLESHIP, 1)]),
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::BombardSeaZoneHostile(TerritoryId::new(CHANNEL)))
    );
}
