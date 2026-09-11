use std::collections::BTreeMap;

use axis_engine::action::{
    BattleKind, CombatError, MobilizationAction, MobilizationError, MovementError, NextPhaseError, PendingBattle, PurchaseAction, PurchaseError, TurnPhase,
    check_battle_order,
};
use axis_engine::domain::api::convert::{
    empty_purchases, unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_unload,
};
use axis_engine::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Territory, TerritoryTrait, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter,
    UnitFilterInclude,
};
use axis_engine::domain::catalog::{Catalogs, PowerId, StructureId, TerritoryId, UnitId};
use axis_engine::domain::combat::ActiveBattle;
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::domain::purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::stack::{PlacedUnitStacks, UnitStack, UnitStacks};
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::{PlacedStructures, StructurePlacement};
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
fn sbr_combat_move_places_bomber_in_structure_airspace() {
    let loaded = sbr_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert!(state.board.stacks_in(TerritoryId::new(HOME_B)).is_empty());
    assert_eq!(state.board.stacks_in_airspace(TerritoryId::new(HOME_B)).len(), 1);
}

#[test]
fn sbr_pending_after_combat_move() {
    let loaded = sbr_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::StrategicBombing)]
    );
}

#[test]
fn split_bombers_identical_path_create_regular_and_sbr_pending() {
    let loaded = split_bomber_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    let path = [HOME_A, HOME_B];
    let stack = wire_stack_new(RED, BOMBER, 1);
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_sbr(vec![wire_move_new(path, stack.clone())], vec![wire_move_new(path, stack)]),
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.contains(&PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::StrategicBombing)));
    assert!(pending.contains(&PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::Regular)));
    assert_eq!(
        state.board.stacks_in(TerritoryId::new(HOME_B)).iter().filter(|s| s.unit.id == UnitId::new(BOMBER)).map(|s| s.count).sum::<u16>(),
        1
    );
    assert_eq!(state.board.stacks_in_airspace(TerritoryId::new(HOME_B)).iter().map(|s| s.count).sum::<u16>(), 1);
}

#[test]
fn sbr_must_resolve_before_regular_battle() {
    let pending = vec![
        PendingBattle::new(HOME_B, BattleKind::StrategicBombing),
        PendingBattle::new(HOME_A, BattleKind::Regular),
    ];
    assert_eq!(
        check_battle_order(&pending, &pending[1]).unwrap_err(),
        CombatError::SbrMustResolveFirst {
            territory: TerritoryId::new(HOME_A),
            kind: BattleKind::Regular,
        }
    );
}

#[test]
fn sbr_resolve_applies_structure_damage_without_combat_rounds() {
    let loaded = sbr_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 3);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
        )
        .unwrap();

    state.play_wire(catalogs, ruleset, &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing)).unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(state.structure_at(TerritoryId::new(HOME_B)).expect("bombed territory has IC").damage, 1);
}

#[test]
fn sbr_uses_facility_aa_not_ground_aaa() {
    const SBR_BOMBER: u16 = 0;
    const SBR_AAA: u16 = 1;

    let loaded = LoadedRuleset::from_parts(
        "sbr-ground-aaa",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new(
                "Bomber",
                UnitDomain::Air,
                CombatStats::new(4, 1, 6, 12),
                HitConstraint::Air,
                [UnitAbilityTag::StrategicBomber.into()],
            ),
            Unit::new(
                "AAA",
                UnitDomain::Land,
                CombatStats::new(0, 1, 1, 5),
                HitConstraint::Air,
                [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
            ),
        ],
        vec![Territory::land("Home A", 3, RED), Territory::land("Home B", 2, BLUE)],
        vec![industrial_complex()],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, SBR_BOMBER, 1)), (HOME_B, wire_stack_new(BLUE, SBR_AAA, 3))],
        vec![(HOME_B, 0u16)],
    )
    .expect("sbr-ground-aaa ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;

    // Seed 0: three ground AAA would roll three dice and score hits on a regular battle.
    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1))]),
        )
        .unwrap();

    state.play_wire(catalogs, ruleset, &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing)).unwrap();

    // Facility AA rolls one die per bomber (not three from ground guns); seed 0 scores one hit.
    assert_eq!(state.phase, TurnPhase::CombatAaaCasualties);
    assert_eq!(state.active_battle.as_ref().unwrap().defender_hits.total(), 1);
}
