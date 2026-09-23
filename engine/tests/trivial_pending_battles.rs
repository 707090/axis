//! Trivial pending battles: empty/AAA-only land takeovers and transport-only seas auto-resolve
//! without player ResolveCombat, respecting battle order.

use axis_engine::domain::api::convert::{
    game_state_from_openapi, game_state_to_openapi, unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions, wire_stack_carrier, wire_stack_new,
    wire_travel, wire_unload,
};
use axis_engine::domain::api::loaded::LoadedRuleset;
use axis_engine::domain::api::openapi_gen::Territory;
use axis_engine::domain::catalog::{PowerId, TerritoryId, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::state::GameState;
use axis_engine::random::TestCombatRng;
use axis_engine::test_support::ids::*;
use axis_engine::test_support::{
    HIT, MISS, UNIT_AAA, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis_allies, combat_move, empty_combat_move, pending_battle, powers_red_blue,
    resolve_combat_kind, select_defender_casualties,
};

const AAA: u16 = 1;
const TRANSPORT: u16 = 1;
const DESTROYER: u16 = 2;

#[test]
fn empty_hostile_land_auto_captures_and_skips_to_noncombat() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "trivial-empty-land",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone()],
        vec![Territory::land("Home A", 1, RED), Territory::land("Home B", 1, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles(&ruleset.board).is_empty());
    assert_eq!(state.owner(TerritoryId::new(HOME_B)).map(|p| p.id.get()), Some(RED));
}

#[test]
fn aaa_only_without_air_auto_captures_and_destroys_aaa() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "trivial-aaa-land",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_AAA.clone()],
        vec![Territory::land("Home A", 1, RED), Territory::land("Home B", 1, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 1)), (HOME_B, wire_stack_new(BLUE, AAA, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(HOME_B)).map(|p| p.id.get()), Some(RED));
    assert!(
        state.board.stacks_in(TerritoryId::new(HOME_B)).iter().all(|s| s.unit.id != UnitId::new(AAA)),
        "1942 2e: AAA guns are destroyed on capture, not transferred"
    );
}

#[test]
fn transport_only_sea_auto_sinks_transports_and_cargo() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "trivial-transport-sea",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone(), UNIT_DESTROYER.clone()],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
        vec![],
        vec![(0u16, 1u16)],
        vec![
            (0u16, wire_stack_new(RED, DESTROYER, 1)),
            (1u16, wire_stack_carrier(BLUE, TRANSPORT, vec![Box::new(wire_stack_new(BLUE, INFANTRY, 1))])),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles(&ruleset.board).is_empty());
    let sea_b = state.board.stacks_in(TerritoryId::new(1));
    assert_eq!(sea_b.len(), 1);
    assert_eq!(sea_b[0].unit.id, UnitId::new(DESTROYER));
    assert_eq!(sea_b[0].power.id, PowerId::new(RED));
}

#[test]
fn staying_warships_that_sink_transports_are_marked_moved() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "trivial-stay-sink",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone(), UNIT_DESTROYER.clone()],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
        vec![],
        vec![(0u16, 1u16)],
        vec![
            (0u16, wire_stack_new(RED, DESTROYER, 1)),
            (0u16, wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    let sea_a = state.board.stacks_in(TerritoryId::new(0));
    assert_eq!(sea_a.len(), 1);
    assert_eq!(sea_a[0].unit.id, UnitId::new(DESTROYER));
    assert!(sea_a[0].moved);
}

#[test]
fn amphibious_empty_beach_with_clear_seas_auto_captures() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "trivial-amphib-empty",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone()],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16)],
        vec![(0u16, wire_stack_new(RED, INFANTRY, 1)), (1u16, wire_stack_carrier(RED, TRANSPORT, Vec::new()))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, INFANTRY, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, TRANSPORT, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(RED));
}

#[test]
fn amphibious_with_contested_sea_is_not_trivial_until_sea_clears() {
    let mut rng = TestCombatRng::new();
    // Transport (atk 0) + destroyer (atk 2) vs destroyer (def 2).
    rng.force_rolls_cycling([HIT, HIT, MISS]);
    let loaded = LoadedRuleset::from_parts(
        "trivial-amphib-sea-first",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone(), UNIT_DESTROYER.clone()],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
            Territory::sea("Pickup"),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16), (0u16, 3u16), (3u16, 1u16)],
        vec![
            (0u16, wire_stack_new(RED, 0u16, 1)),
            (3u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (1u16, wire_stack_new(RED, 2u16, 1)),
            (1u16, wire_stack_new(BLUE, 2u16, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_with_actions(
                3u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_travel(1u16), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![pending_battle(2u16, BattleKind::Amphibious)],
        "contested sea keeps the assault non-trivial"
    );
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(BLUE));

    state.play_wire(catalogs, &ruleset, &resolve_combat_kind(2u16, BattleKind::Amphibious), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatDefenderCasualties);
    state
        .play_wire(
            catalogs,
            &ruleset,
            &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, 2u16, 1))),
            &mut rng,
        )
        .unwrap();

    // Sea cleared; empty beach is trivial and auto-captures via amphibious chain short-circuit.
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(RED));
}

#[test]
fn amphibious_blocks_trivial_regular_until_resolved_then_auto_drains() {
    let mut rng = TestCombatRng::new();
    rng.force_rolls_cycling([HIT, MISS]);
    let loaded = LoadedRuleset::from_parts(
        "trivial-behind-amphib",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone()],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
            Territory::land("Empty Blue", 1, BLUE),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16), (0u16, 3u16)],
        vec![
            (0u16, wire_stack_new(RED, 0u16, 2)),
            (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                ),
                wire_move_new([0u16, 3u16], wire_stack_new(RED, 0u16, 1)),
            ]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    let pending = state.pending_battles(&ruleset.board);
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(2) && b.kind == BattleKind::Amphibious && !b.trivial),
        "contested beach amphibious is non-trivial: {pending:?}"
    );
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(3) && b.kind == BattleKind::Regular && b.trivial),
        "empty land waits behind amphibious: {pending:?}"
    );
    assert_eq!(state.owner(TerritoryId::new(3)).map(|p| p.id.get()), Some(BLUE));

    state.play_wire(catalogs, &ruleset, &resolve_combat_kind(2u16, BattleKind::Amphibious), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatDefenderCasualties);
    state
        .play_wire(
            catalogs,
            &ruleset,
            &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, 0u16, 1))),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(RED));
    assert_eq!(state.owner(TerritoryId::new(3)).map(|p| p.id.get()), Some(RED));
    assert!(state.pending_battles(&ruleset.board).is_empty());
}

#[test]
fn trivial_flag_survives_wire_round_trip_when_blocked_by_amphibious() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "trivial-parity",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone()],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
            Territory::land("Empty Blue", 1, BLUE),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16), (0u16, 3u16)],
        vec![
            (0u16, wire_stack_new(RED, 0u16, 2)),
            (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                ),
                wire_move_new([0u16, 3u16], wire_stack_new(RED, 0u16, 1)),
            ]),
            &mut rng,
        )
        .unwrap();

    let live = state.pending_battles(&ruleset.board);
    assert!(live.iter().any(|b| b.trivial));
    let wire = game_state_to_openapi(catalogs, &state).expect("encode");
    let restored = game_state_from_openapi(catalogs, &wire).expect("decode");
    assert_eq!(restored.pending_battles(&ruleset.board), live);
}
