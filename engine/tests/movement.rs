use std::collections::BTreeMap;

use axis_engine::action::{
    BattleKind, MobilizationAction, MobilizationError, MovementError, NextPhaseError, PendingBattle, PurchaseAction, PurchaseError, TurnPhase,
    check_battle_order,
};
use axis_engine::domain::api::convert::{
    empty_purchases, unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_unload,
};
use axis_engine::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Territory, TerritoryTrait, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter,
    UnitFilterInclude,
};
use axis_engine::domain::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId, StructureId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use axis_engine::domain::combat::ActiveBattle;
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::domain::purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::stack::{PlacedUnitStacks, UnitStack, UnitStacks};
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::{PlacedStructures, StructurePlacement};
use axis_engine::random::TestCombatRng;
use axis_engine::test_support::ids::*;
use axis_engine::test_support::{
    air_assault_linear_loaded, air_fuel_empty_enemy_b_loaded, air_fuel_in_carrier_cargo, air_fuel_loaded, air_fuel_on_map, air_fuel_red_vs_blue_loaded,
    air_sea_landing_loaded, carrier_for_fighter, carrier_sea_setup_with_fighter_in_cargo, combat_move, combat_move_with_sbr, contested_land_loaded,
    empty_combat_move, empty_mobilization, empty_noncombat_move, fighter_unit, industrial_complex, mobilization, noncombat_move, press, purchase,
    purchase_orders, purchase_stack, red_fighter_fuel, resolve_combat, resolve_combat_kind, resolve_regular_battle_to_noncombat, retreat, sbr_ruleset,
    select_aaa_casualty, select_attacker_submerge_stack, select_defender_casualties, select_defender_submerge_stack, split_bomber_ruleset, transport,
    transport_ruleset, two_land_loaded, two_land_red_vs_blue_loaded,
};

#[test]
fn aircraft_combat_then_noncombat_spends_remaining_fuel() {
    let mut rng = TestCombatRng::new();
    let loaded = air_fuel_red_vs_blue_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    const FIGHTER: u16 = 0;
    const BLUE_INFANTRY: u16 = 1;

    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(red_fighter_fuel(&state, HOME_B), Some(3));
    resolve_regular_battle_to_noncombat(&mut state, catalogs, ruleset, TerritoryId::new(HOME_B), FIGHTER, BLUE_INFANTRY, &mut rng);

    let err = state
        .play_wire(
            catalogs,
            ruleset,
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
            ruleset,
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
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
            &mut rng,
        )
        .unwrap();

    state
        .play_wire(
            catalogs,
            ruleset,
            &noncombat_move(vec![wire_move_new([HOME_A, HOME_C], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();

    assert!(state.board.stacks_in(TerritoryId::new(HOME_A)).is_empty());
    let b = state.board.stacks_in(TerritoryId::new(HOME_B));
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].count, 2);
    assert!(b[0].moved);
    let c = state.board.stacks_in(TerritoryId::new(HOME_C));
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].count, 1);
    assert!(c[0].moved);
}

#[test]
fn retreated_attackers_stay_split_from_unmoved_until_merge_up() {
    let mut rng = TestCombatRng::new();
    let loaded = two_land_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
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
            ruleset,
            &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(state.phase, TurnPhase::Mobilization);
    assert!(state.board.stacks_in(home_a).iter().all(|s| s.moved));
    assert_eq!(state.board.stacks_in(home_a).iter().map(|s| s.count).sum::<u16>(), 2);

    // Remaining retreated units cannot move again (already spent).
    state.phase = TurnPhase::NoncombatMove;
    let err = state
        .play_wire(
            catalogs,
            ruleset,
            &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::AlreadyMoved {
            territory: home_a,
            unit: UnitId::new(INFANTRY),
        })
    );

    // Restore a moved/unmoved split and finish the turn to merge-up.
    state.board.stacks_mut().insert(
        home_a_territory,
        UnitStacks::from_vec(vec![UnitStack::new(red, infantry, 1), UnitStack::new(red, infantry, 2).with_moved(true)]),
    );
    state.phase = TurnPhase::Mobilization;
    state.play_wire(catalogs, ruleset, &empty_mobilization(), &mut rng).unwrap();

    let stacks = state.board.stacks_in(home_a);
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].count, 3);
    assert!(!stacks[0].moved);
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
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            ruleset,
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
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            ruleset,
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
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, TRANSPORT_UNIT, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles(&ruleset.board).is_empty());
    assert_eq!(state.board.stacks_in(TerritoryId::new(1))[0].count, 1);
}
