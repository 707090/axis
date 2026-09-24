use axis_engine::action::{MovementError, NextPhaseError};
use axis_engine::domain::PendingBattle;
use axis_engine::domain::api::convert::{
    wire_load, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_unload,
};
use axis_engine::domain::api::loaded::LoadedRuleset;
use axis_engine::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
use axis_engine::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::stack::{UnitStack, UnitStacks};
use axis_engine::domain::state::GameState;
use axis_engine::random::TestCombatRng;
use axis_engine::test_support::ids::*;
use axis_engine::test_support::{
    HIT, MISS, UNIT_CRUISER, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_SUBMARINE, UNIT_TRANSPORT, air_fuel_red_vs_blue_loaded, alliances_axis, alliances_axis_allies,
    combat_move, empty_mobilization, noncombat_move, powers_red, powers_red_blue, red_fighter_fuel, resolve_regular_battle_to_noncombat, two_land_loaded,
};

#[test]
fn aircraft_combat_then_noncombat_spends_remaining_fuel() {
    let mut rng = TestCombatRng::new();
    rng.force_rolls_cycling([HIT, MISS]);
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
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone()],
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
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone()],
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
        alliances_axis(),
        powers_red(),
        vec![UNIT_INFANTRY.clone()],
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
        alliances_axis_allies(),
        powers_red_blue(),
        vec![
            Unit::new(
                "Submarine",
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
            ),
            UNIT_DESTROYER.clone(),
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
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_DESTROYER.clone()],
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
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_TRANSPORT.clone(), UNIT_DESTROYER.clone()],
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

#[test]
fn allows_hostile_sea_leave_and_return_to_fight() {
    let mut rng = TestCombatRng::new();
    const DESTROYER_UNIT: u16 = 0;
    let loaded = LoadedRuleset::from_parts(
        "hostile-sea-leave-return",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_DESTROYER.clone()],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
        vec![],
        vec![(0u16, 1u16)],
        vec![(0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)), (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("hostile-sea-leave-return ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([0u16, 1u16, 0u16], wire_stack_new(RED, DESTROYER_UNIT, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(0), BattleKind::Regular)]
    );
    assert!(state.board.stacks_in(TerritoryId::new(0)).iter().any(|s| s.power.id == PowerId::new(RED)));
}

#[test]
fn allows_combat_load_unload_in_friendly_passive_only_sea() {
    let mut rng = TestCombatRng::new();
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;
    const SUBMARINE: u16 = 2;
    let loaded = LoadedRuleset::from_parts(
        "friendly-sub-sea-load",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone(), UNIT_SUBMARINE.clone()],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16)],
        vec![
            (0u16, wire_stack_new(RED, INFANTRY, 1)),
            (1u16, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1u16, wire_stack_new(BLUE, SUBMARINE, 1)),
            (2u16, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("friendly-sub-sea-load ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    let channel = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(1));
    let red = PowerDef::expect_from_wire(catalogs, &PowerId::new(RED));
    assert!(state.is_territory_friendly(channel, red), "Passive-only sea stays friendly");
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

    assert!(state.pending_battles(&ruleset.board).iter().any(|b| b.territory == TerritoryId::new(2) && b.kind == BattleKind::Amphibious));
}

#[test]
fn rejects_combat_load_in_hostile_sea() {
    let mut rng = TestCombatRng::new();
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;
    const DESTROYER: u16 = 2;
    let loaded = LoadedRuleset::from_parts(
        "hostile-sea-load",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone(), UNIT_DESTROYER.clone()],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16)],
        vec![
            (0u16, wire_stack_new(RED, INFANTRY, 1)),
            (1u16, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1u16, wire_stack_new(BLUE, DESTROYER, 1)),
            (2u16, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("hostile-sea-load ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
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
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::LoadInNonFriendlySea {
            territory: TerritoryId::new(1)
        })
    );
}

#[test]
fn rejects_surface_combat_escape_through_hostile_intermediate() {
    let mut rng = TestCombatRng::new();
    const DESTROYER: u16 = 0;
    const CRUISER: u16 = 1;
    let loaded = LoadedRuleset::from_parts(
        "escape-hostile-intermediate",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_DESTROYER.clone(), UNIT_CRUISER.clone()],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B"), Territory::sea("Sea C")],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16)],
        vec![
            (0u16, wire_stack_new(RED, DESTROYER, 1)),
            (0u16, wire_stack_new(BLUE, DESTROYER, 1)),
            (1u16, wire_stack_new(BLUE, CRUISER, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("escape-hostile-intermediate ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
}

#[test]
fn rejects_passive_only_sea_escape_to_empty_friendly() {
    let mut rng = TestCombatRng::new();
    const DESTROYER: u16 = 0;
    const SUBMARINE: u16 = 1;
    let loaded = LoadedRuleset::from_parts(
        "passive-only-no-escape",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_DESTROYER.clone(), UNIT_SUBMARINE.clone()],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
        vec![],
        vec![(0u16, 1u16)],
        vec![(0u16, wire_stack_new(RED, DESTROYER, 1)), (0u16, wire_stack_new(BLUE, SUBMARINE, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("passive-only-no-escape ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    let sea_a = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(0));
    let red = PowerDef::expect_from_wire(catalogs, &PowerId::new(RED));
    assert!(!state.is_territory_hostile(sea_a, red));
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(1)))
    );
}
