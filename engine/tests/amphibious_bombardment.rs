//! Amphibious shore bombardment: opening fire before AAA, casualty selection, and the
//! "no sea battle in the origin zone" eligibility rule.
//!
//! Most fixtures place units directly via [`GameState::layer_mut`] and inject
//! [`TurnHistory::from_parts`] rather than replaying a full combat-move phase, mirroring
//! `combat_flow.rs`'s `aaa_fires_immediately_on_resolve_and_requires_air_casualties` — this
//! sidesteps unrelated fuel/landing-reachability setup and keeps the bombard-specific behavior
//! under direct, deterministic control (seed-chosen so `roll_hits` outcomes are known).

use std::collections::BTreeSet;

use axis_engine::action::TurnPhase;
use axis_engine::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
use axis_engine::domain::board_layer::BoardLayer;
use axis_engine::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::domain::stack::UnitStack;
use axis_engine::domain::state::GameState;
use axis_engine::domain::turn_history::TurnHistory;
use axis_engine::test_support::ids::{ALLIES, AXIS, BLUE, RED};
use axis_engine::test_support::{resolve_combat, select_bombard_casualty};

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
            Unit::new("Battleship", UnitDomain::Sea, CombatStats::new(4, 4, 2, 20), HitConstraint::Any, [UnitAbility::bombard(6)]),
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

/// Inject a Channel -> Blue Beach combat-unload edge recording `unload_count` land units, and,
/// optionally, mark Channel as a sea zone that hosted a battle this turn (forfeiting bombard for
/// every ship there). `unload_count` drives the per-sea-zone bombard cap directly — it need not
/// match how many units a test happens to place on the Beaches layer.
fn set_amphibious_turn_history<'a>(state: &mut GameState<'a>, unload_count: u16, channel_had_battle: bool) {
    let sea_zones_with_battle = if channel_had_battle { BTreeSet::from([TerritoryId::new(CHANNEL)]) } else { BTreeSet::new() };
    state.turn_history = TurnHistory::from_parts(
        state.control.clone(),
        vec![(TerritoryId::new(CHANNEL), TerritoryId::new(BLUE_BEACH), unload_count)],
        Default::default(),
        sea_zones_with_battle,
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
    assert_eq!(state.active_battle.as_ref().unwrap().attacker_hits.total(), 1, "guaranteed hit from Bombard.attack=6");

    state.play_wire(catalogs, ruleset, &select_bombard_casualty(BLUE, INFANTRY, 1)).unwrap();

    let blue_infantry_left: u16 = state.stacks_in(TerritoryId::new(BLUE_BEACH)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum();
    assert_eq!(blue_infantry_left, 0, "bombard casualty removed the sole defender");
    assert!(state.active_battle.is_none() || state.active_battle.as_ref().unwrap().attacker_hits.is_empty(), "attacker_hits cleared after casualty selection");
    assert_ne!(state.phase, TurnPhase::CombatBombardCasualties, "bombard is one-shot, not re-entered");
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
    assert_eq!(state.active_battle.as_ref().unwrap().defender_hits.total(), 1, "seed 117 guarantees the AAA die hits");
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

    assert_ne!(state.phase, TurnPhase::CombatBombardCasualties, "no bombard-capable ship means bombard never fires");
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
