use std::collections::BTreeMap;

use axis::action::{
    BattleKind, LoadError, MobilizationAction, MobilizationError, MovementError, NextPhaseError, PendingBattle, PurchaseAction, PurchaseError, TurnPhase,
    check_battle_order,
};
use axis::domain::api::convert::{
    empty_purchases, unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_unload,
};
use axis::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CargoUnitFilter, CargoUnitFilterInclude, CombatStats, HitConstraint, Power, Territory, TerritoryTrait, Unit, UnitAbility,
    UnitAbilityTag, UnitDomain,
};
use axis::domain::catalog::{Catalogs, PowerId, StructureId, TerritoryId, UnitId};
use axis::domain::combat::ActiveBattle;
use axis::domain::loaded::LoadedRuleset;
use axis::domain::purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
use axis::domain::ruleset::Ruleset;
use axis::domain::stack::{PlacedUnitStacks, UnitStack, UnitStacks};
use axis::domain::state::GameState;
use axis::domain::structure::{PlacedStructures, StructurePlacement};
use axis::test_support::ids::*;
use axis::test_support::{
    air_assault_linear_loaded, air_fuel_empty_enemy_b_loaded, air_fuel_in_carrier_cargo, air_fuel_loaded, air_fuel_on_map, air_fuel_red_vs_blue_loaded,
    air_sea_landing_loaded, carrier_for_fighter, carrier_sea_setup_with_fighter_in_cargo, combat_move, combat_move_with_sbr, contested_land_loaded,
    empty_combat_move, empty_mobilization, empty_noncombat_move, fighter_unit, industrial_complex, mobilization, noncombat_move, press, purchase,
    purchase_orders, purchase_stack, red_fighter_fuel, resolve_combat, resolve_combat_kind, resolve_regular_battle_to_noncombat, retreat, sbr_ruleset,
    select_aaa_casualty, select_attacker_submerge_stack, select_defender_casualties, select_defender_submerge_stack, split_bomber_ruleset, transport,
    transport_ruleset, two_land_loaded, two_land_red_vs_blue_loaded,
};

#[test]
fn transport_load_and_unload_noncombat() {
    let loaded = transport_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::NoncombatMove;

    state
        .play_wire(
            catalogs,
            ruleset,
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
        )
        .unwrap();

    let beach = state.stacks_in(TerritoryId::new(2));
    assert_eq!(beach.len(), 1);
    assert_eq!(beach[0].count, 1);
    assert!(beach[0].moved);
    let transport = state.stacks_in(TerritoryId::new(1))[0].clone();
    assert!(transport.abilities.cargo.as_ref().is_some_and(|c| c.is_empty()));
}

#[test]
#[ignore = "combat destination validation does not yet account for unload-only amphibious paths"]
fn combat_amphibious_unload_classifies_battle() {
    let loaded = LoadedRuleset::from_parts(
        "amphibious",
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
                            filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include: vec![0] }),
                        }],
                    }]),
                ],
            ),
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
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("amphibious ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
        )
        .unwrap();

    assert!(state.pending_battles(&ruleset.board).iter().any(|battle| { battle.territory == TerritoryId::new(1) && battle.kind == BattleKind::Amphibious }));
}

#[test]
fn rejects_combat_transport_without_hostile_unload() {
    let loaded = transport_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1))],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
        )
        .unwrap_err();
    assert!(matches!(err, NextPhaseError::LoadError(LoadError::HostileUnloadRequired)));
}
