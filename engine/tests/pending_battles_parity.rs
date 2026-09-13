//! Live vs wire-reconstructed `pending_battles` parity.
//!
//! `game_state_from_openapi` must recompute the same pending battles as the
//! live state (derived field is not on the wire snapshot).

use axis_engine::domain::PendingBattle;
use axis_engine::domain::api::convert::{
    game_state_from_openapi, game_state_to_openapi, wire_load, wire_move_new, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_unload,
};
use axis_engine::domain::api::loaded::LoadedRuleset;
use axis_engine::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter,
    UnitFilterInclude,
};
use axis_engine::domain::catalog::{Catalogs, TerritoryId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::state::GameState;
use axis_engine::random::TestCombatRng;
use axis_engine::test_support::ids::*;
use axis_engine::test_support::{
    combat_move, combat_move_with_sbr, contested_land_loaded, empty_combat_move, pending_battle, sbr_ruleset, split_bomber_ruleset,
};

fn assert_pending_battles_parity(catalogs: &Catalogs, ruleset: &Ruleset<'_>, state: &GameState<'_>) {
    let live = state.pending_battles(&ruleset.board);
    let wire = game_state_to_openapi(catalogs, state).expect("encode");
    let restored = game_state_from_openapi(catalogs, &wire).expect("decode");
    assert_eq!(
        restored.pending_battles(&ruleset.board),
        live,
        "reconstructed state must recompute the same pending_battles"
    );
    assert_eq!(
        restored.resolvable_battles(&ruleset.board),
        state.resolvable_battles(&ruleset.board),
        "reconstructed state must recompute the same resolvable_battles"
    );
}

#[test]
fn regular_contested_pending_survives_wire_round_trip() {
    let mut rng = TestCombatRng::new();
    let loaded = contested_land_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();

    assert_eq!(state.pending_battles(&ruleset.board), vec![PendingBattle::new(HOME_A, BattleKind::Regular)]);
    assert_pending_battles_parity(catalogs, &ruleset, &state);
}

#[test]
fn amphibious_pending_survives_wire_round_trip() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "amphibious-parity",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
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
            Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(3, 3, 2, 8), HitConstraint::Any, []),
        ],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16)],
        vec![
            (0u16, wire_stack_new(RED, 0u16, 2)),
            (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (1u16, wire_stack_new(BLUE, 2u16, 1)),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("amphibious ruleset");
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
                [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(2) && b.kind == BattleKind::Amphibious),
        "amphibious assault is keyed by the land territory being invaded, not the sea zone"
    );
    assert!(
        !pending.iter().any(|b| b.territory == TerritoryId::new(1)),
        "the invading sea zone is subsumed into the land's pending battle, not listed separately"
    );
    assert_pending_battles_parity(catalogs, &ruleset, &state);
}

#[test]
fn sbr_pending_survives_wire_round_trip() {
    let mut rng = TestCombatRng::new();
    let loaded = sbr_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![pending_battle(TerritoryId::new(HOME_B), BattleKind::StrategicBombing)]
    );
    assert_pending_battles_parity(catalogs, &ruleset, &state);
}

#[test]
fn split_sbr_and_regular_pending_survives_wire_round_trip() {
    let mut rng = TestCombatRng::new();
    let loaded = split_bomber_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    let path = [HOME_A, HOME_B];
    let stack = wire_stack_new(RED, BOMBER, 1);
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move_with_sbr(vec![wire_move_new(path, stack.clone())], vec![wire_move_new(path, stack)]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert_eq!(
        pending,
        vec![
            PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::Regular),
        ]
    );
    assert_pending_battles_parity(catalogs, &ruleset, &state);
}

/// A land battle unrelated to an amphibious assault must not be deferred just because it shares a
/// neighboring sea zone with that assault's (unrelated) `Amphibious` sea battle.
///
/// Regression test for `is_deferred_amphibious_land_battle` incorrectly using
/// `is_amphibious_assault_sea_zone` (which only checks "did this sea unload into *some* land"),
/// rather than the specific (sea, land) pairing — see `docs/backlog/backend/amphibious-assault-sequence.md`
/// history. Blue Beach has no combat-unload edge at all (it's invaded overland from Red Shore);
/// it merely neighbors Channel, which is separately, genuinely amphibious against Green Isle.
#[test]
fn unrelated_land_battle_is_not_deferred_by_neighboring_amphibious_sea_zone() {
    let mut rng = TestCombatRng::new();
    const RED_SHORE: u16 = 0;
    const CHANNEL: u16 = 1;
    const GREEN_ISLE: u16 = 2;
    const BLUE_BEACH: u16 = 3;
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;
    const DESTROYER: u16 = 2;

    let loaded = LoadedRuleset::from_parts(
        "cross-contamination-parity",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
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
                            filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
                        }],
                    }]),
                ],
            ),
            Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(3, 3, 2, 8), HitConstraint::Any, []),
        ],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Green Isle", 1, BLUE),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![],
        vec![(RED_SHORE, CHANNEL), (CHANNEL, GREEN_ISLE), (CHANNEL, BLUE_BEACH), (RED_SHORE, BLUE_BEACH)],
        vec![
            (RED_SHORE, wire_stack_new(RED, INFANTRY, 4)),
            (CHANNEL, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (CHANNEL, wire_stack_new(BLUE, DESTROYER, 1)),
            (GREEN_ISLE, wire_stack_new(BLUE, INFANTRY, 1)),
            (BLUE_BEACH, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("cross-contamination ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![
                // Genuine amphibious assault: Channel -> Green Isle, contested by the Blue destroyer.
                wire_move_with_actions(
                    CHANNEL,
                    [wire_load(RED_SHORE, wire_stack_new(RED, INFANTRY, 2)), wire_unload(GREEN_ISLE)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                // Unrelated ordinary overland attack: Red Shore -> Blue Beach (no sea zone involved).
                wire_move_new([RED_SHORE, BLUE_BEACH], wire_stack_new(RED, INFANTRY, 2)),
            ]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(GREEN_ISLE) && b.kind == BattleKind::Amphibious),
        "Green Isle must be the genuinely amphibious battle, keyed by the invaded land"
    );
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(BLUE_BEACH) && b.kind == BattleKind::Regular),
        "Blue Beach's own ordinary battle must not be deferred by Green Isle's unrelated amphibious assault"
    );
    assert!(
        !pending.iter().any(|b| b.territory == TerritoryId::new(CHANNEL)),
        "Channel is subsumed into Green Isle's pending battle, not listed separately"
    );
    assert_pending_battles_parity(catalogs, &ruleset, &state);
}

#[test]
fn land_assault_without_combat_unload_is_regular_not_amphibious_after_round_trip() {
    let mut rng = TestCombatRng::new();
    const RED_SHORE: u16 = 0;
    const BLUE_BEACH: u16 = 1;
    const CHANNEL: u16 = 2;
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;

    let loaded = LoadedRuleset::from_parts(
        "land-not-amphibious-parity",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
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
                            filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
                        }],
                    }]),
                ],
            ),
        ],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::land("Blue Beach", 1, BLUE),
            Territory::sea("Channel"),
        ],
        vec![],
        vec![(RED_SHORE, BLUE_BEACH), (BLUE_BEACH, CHANNEL)],
        vec![
            (RED_SHORE, wire_stack_new(RED, INFANTRY, 2)),
            (BLUE_BEACH, wire_stack_new(BLUE, INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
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
            &combat_move(vec![wire_move_new([RED_SHORE, BLUE_BEACH], wire_stack_new(RED, INFANTRY, 2))]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.iter().any(|b| b.territory == TerritoryId::new(BLUE_BEACH) && b.kind == BattleKind::Regular));
    assert!(!pending.iter().any(|b| b.kind == BattleKind::Amphibious));
    assert_pending_battles_parity(catalogs, &ruleset, &state);
}
