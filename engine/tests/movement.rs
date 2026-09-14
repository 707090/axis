use axis_engine::action::{MovementError, NextPhaseError};
use axis_engine::domain::api::convert::{wire_move_new, wire_stack_aircraft, wire_stack_new};
use axis_engine::domain::api::loaded::LoadedRuleset;
use axis_engine::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
use axis_engine::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::stack::{UnitStack, UnitStacks};
use axis_engine::domain::state::GameState;
use axis_engine::random::TestCombatRng;
use axis_engine::test_support::ids::*;
use axis_engine::test_support::{
    air_fuel_red_vs_blue_loaded, combat_move, empty_mobilization, noncombat_move, red_fighter_fuel, resolve_regular_battle_to_noncombat, two_land_loaded,
};

#[test]
fn aircraft_combat_then_noncombat_spends_remaining_fuel() {
    let mut rng = TestCombatRng::new();
    rng.force_rolls_cycling([1, 6]);
    let loaded = air_fuel_red_vs_blue_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    const FIGHTER: u16 = 0;
    const BLUE_INFANTRY: u16 = 1;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(red_fighter_fuel(&state, HOME_B), Some(3));
    resolve_regular_battle_to_noncombat(&mut state, catalogs, &ruleset, TerritoryId::new(HOME_B), FIGHTER, BLUE_INFANTRY, &mut rng);

    let err = state
        .play_wire(
            catalogs,
            &ruleset,
            &noncombat_move(vec![wire_move_new([HOME_B, HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::InsufficientFuel {
            unit: UnitId::new(FIGHTER),
            need: 2,
            have: 1,
        })
    );

    state
        .play_wire(
            catalogs,
            &ruleset,
            &noncombat_move(vec![wire_move_new([HOME_B, HOME_A], wire_stack_aircraft(RED, FIGHTER, 1, 3))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(red_fighter_fuel(&state, HOME_A), Some(2));
}

#[test]
fn noncombat_allows_unmoved_half_after_partial_combat_move() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "partial-combat-then-noncombat",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
        vec![
            Territory::land("Home A", 2, RED),
            Territory::land("Home B", 2, BLUE),
            Territory::land("Home C", 2, RED),
        ],
        vec![],
        vec![(HOME_A, HOME_B), (HOME_A, HOME_C)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("partial-combat-then-noncombat ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
            &mut rng,
        )
        .unwrap();

    state
        .play_wire(
            catalogs,
            &ruleset,
            &noncombat_move(vec![wire_move_new([HOME_A, HOME_C], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();

    assert!(state.board.stacks_in(TerritoryId::new(HOME_A)).is_empty());
    let b = state.board.stacks_in(TerritoryId::new(HOME_B));
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].count, 2);
    assert!(!b[0].moved);
    let c = state.board.stacks_in(TerritoryId::new(HOME_C));
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].count, 1);
    assert!(!c[0].moved);
}

#[test]
fn retreated_attackers_stay_split_from_unmoved_until_noncombat_merge_up() {
    let mut rng = TestCombatRng::new();
    let loaded = two_land_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
    let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY)));
    let home_a = TerritoryId::new(HOME_A);
    let home_a_territory = TerritoryDef::expect_from_wire(&catalogs, &(home_a));

    // Simulate: 2 attacked and retreated (moved), 1 never left (unmoved).
    state.board.stacks_mut().insert(
        home_a_territory,
        UnitStacks::from_vec(vec![UnitStack::new(red, infantry, 1), UnitStack::new(red, infantry, 2).with_moved(true)]),
    );
    assert_eq!(state.board.stacks_in(home_a).len(), 2);

    state.phase = TurnPhase::NoncombatMove;
    // Unmoved half can still leave.
    state
        .play_wire(
            catalogs,
            &ruleset,
            &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(state.phase, TurnPhase::Mobilization);
    let remaining = state.board.stacks_in(home_a);
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].count, 2);
    assert!(!remaining[0].moved);

    // Restore a moved/unmoved split and finish the turn to merge-up.
    state.board.stacks_mut().insert(
        home_a_territory,
        UnitStacks::from_vec(vec![UnitStack::new(red, infantry, 1), UnitStack::new(red, infantry, 2).with_moved(true)]),
    );
    state.phase = TurnPhase::Mobilization;
    state.play_wire(catalogs, &ruleset, &empty_mobilization(), &mut rng).unwrap();

    let stacks = state.board.stacks_in(home_a);
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].count, 3);
    assert!(!stacks[0].moved);
}

#[test]
fn combat_move_merges_infantry_from_different_origins() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "combat-two-origin-merge",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
        vec![
            Territory::land("Home A", 2, RED),
            Territory::land("Home B", 2, BLUE),
            Territory::land("Home C", 2, RED),
        ],
        vec![],
        vec![(HOME_A, HOME_B), (HOME_C, HOME_B)],
        vec![
            (HOME_A, wire_stack_new(RED, INFANTRY, 2)),
            (HOME_B, wire_stack_new(BLUE, INFANTRY, 1)),
            (HOME_C, wire_stack_new(RED, INFANTRY, 3)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("combat-two-origin-merge ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![
                wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2)),
                wire_move_new([HOME_C, HOME_B], wire_stack_new(RED, INFANTRY, 3)),
            ]),
            &mut rng,
        )
        .unwrap();

    let attackers: Vec<_> = state.board.stacks_in(TerritoryId::new(HOME_B)).iter().filter(|s| s.power.id == PowerId::new(RED)).collect();
    assert_eq!(attackers.len(), 1);
    assert_eq!(attackers[0].count, 5);
    assert!(attackers[0].moved);
}

#[test]
fn noncombat_move_merges_infantry_from_different_origins() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "ncm-two-origin-merge",
        vec![Alliance::new("Axis")],
        vec![Power::new("Red", AXIS, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
        vec![
            Territory::land("Home A", 2, RED),
            Territory::land("Home B", 2, RED),
            Territory::land("Home C", 2, RED),
        ],
        vec![],
        vec![(HOME_A, HOME_B), (HOME_C, HOME_B)],
        vec![
            (HOME_A, wire_stack_new(RED, INFANTRY, 2)),
            (HOME_B, wire_stack_new(RED, INFANTRY, 1)),
            (HOME_C, wire_stack_new(RED, INFANTRY, 3)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ncm-two-origin-merge ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::NoncombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &noncombat_move(vec![
                wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2)),
                wire_move_new([HOME_C, HOME_B], wire_stack_new(RED, INFANTRY, 3)),
            ]),
            &mut rng,
        )
        .unwrap();

    let b = state.board.stacks_in(TerritoryId::new(HOME_B));
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].count, 6);
    assert!(!b[0].moved);
}

#[test]
fn allows_contested_sea_escape() {
    let mut rng = TestCombatRng::new();
    const SUBMARINE_UNIT: u16 = 0;
    const DESTROYER_UNIT: u16 = 1;
    let loaded = LoadedRuleset::from_parts(
        "contested-sea-escape",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new(
                "Submarine",
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
            ),
            Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, []),
        ],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
        vec![],
        vec![(0u16, 1u16)],
        vec![(0u16, wire_stack_new(RED, SUBMARINE_UNIT, 1)), (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("contested-sea-escape ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, SUBMARINE_UNIT, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.board.stacks_in(TerritoryId::new(0)).iter().all(|s| s.power.id != PowerId::new(RED)));
    assert_eq!(state.board.stacks_in(TerritoryId::new(1))[0].count, 1);
}

#[test]
fn allows_destroyer_contested_sea_escape() {
    let mut rng = TestCombatRng::new();
    const DESTROYER_UNIT: u16 = 0;
    let loaded = LoadedRuleset::from_parts(
        "destroyer-sea-escape",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, [])],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
        vec![],
        vec![(0u16, 1u16)],
        vec![(0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)), (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("destroyer-sea-escape ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER_UNIT, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles(&ruleset.board).is_empty());
    assert_eq!(state.board.stacks_in(TerritoryId::new(1))[0].count, 1);
}

#[test]
fn allows_contested_sea_escape_from_destroyer() {
    let mut rng = TestCombatRng::new();
    const TRANSPORT_UNIT: u16 = 0;
    const DESTROYER_UNIT: u16 = 1;
    let loaded = LoadedRuleset::from_parts(
        "transport-sea-escape",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new(
                "Transport",
                UnitDomain::Sea,
                CombatStats::new(0, 0, 2, 7),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Passive)],
            ),
            Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, []),
        ],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
        vec![],
        vec![(0u16, 1u16)],
        vec![(0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)), (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("transport-sea-escape ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, TRANSPORT_UNIT, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles(&ruleset.board).is_empty());
    assert_eq!(state.board.stacks_in(TerritoryId::new(1))[0].count, 1);
}
