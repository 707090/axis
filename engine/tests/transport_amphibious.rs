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
use axis_engine::domain::board_layer::BoardLayer;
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
    select_aaa_casualty, select_attacker_casualties, select_attacker_submerge_stack, select_defender_casualties, select_defender_submerge_stack,
    split_bomber_ruleset, transport, transport_ruleset, two_land_loaded, two_land_red_vs_blue_loaded,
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

    let beach = state.board.stacks_in(TerritoryId::new(2));
    assert_eq!(beach.len(), 1);
    assert_eq!(beach[0].count, 1);
    assert!(beach[0].moved);
    let transport = state.board.stacks_in(TerritoryId::new(1))[0].clone();
    assert!(transport.abilities.cargo.as_ref().is_some_and(|c| c.is_empty()));
}

#[test]
fn combat_unload_places_cargo_on_beaches() {
    let loaded = LoadedRuleset::from_parts(
        "amphibious-beaches",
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
    .expect("amphibious beaches ruleset");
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

    let land = TerritoryId::new(2);
    assert!(state.board.stacks_in(land).iter().all(|s| s.power.id.get() == BLUE));
    assert_eq!(state.board.stacks_in_beaches(land).iter().map(|s| s.count).sum::<u16>(), 2);
    assert!(state.pending_battles(&ruleset.board).iter().any(|b| b.territory == land && b.kind == BattleKind::Regular));
}

#[test]
fn combat_amphibious_unload_classifies_contested_sea_battle() {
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

    assert!(state.pending_battles(&ruleset.board).iter().any(|battle| { battle.territory == TerritoryId::new(2) && battle.kind == BattleKind::Amphibious }));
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
    assert!(matches!(err, NextPhaseError::MovementError(MovementError::HostileUnloadRequired)));
}

fn beach_assault_ruleset(with_overland_neighbor: bool) -> LoadedRuleset {
    let mut territories = vec![
        Territory::land("Red Shore", 1, RED),
        Territory::sea("Channel"),
        Territory::land("Blue Beach", 1, BLUE),
    ];
    let mut edges = vec![(0u16, 1u16), (1u16, 2u16)];
    let mut stacks = vec![
        (0u16, wire_stack_new(RED, 0u16, 2)),
        (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
        (2u16, wire_stack_new(BLUE, 0u16, 2)),
    ];
    if with_overland_neighbor {
        territories.push(Territory::land("Red Inland", 1, RED));
        edges.push((3u16, 2u16));
        stacks.push((3u16, wire_stack_new(RED, 0u16, 2)));
    }
    LoadedRuleset::from_parts(
        "beach-assault",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(0, 0, 1, 3), HitConstraint::Any, []),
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
        territories,
        vec![],
        edges,
        stacks,
        Vec::<(u16, u16)>::new(),
    )
    .expect("beach assault ruleset")
}

fn play_to_attacker_decision_on_land<'a>(state: &mut GameState<'a>, catalogs: &'a Catalogs, ruleset: &'a Ruleset, land: TerritoryId) {
    state.play_wire(catalogs, ruleset, &resolve_combat(land)).unwrap();
    while state.phase != TurnPhase::CombatAttackerDecision {
        match state.phase {
            TurnPhase::CombatDefenderCasualties => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let blue_left = state.board.stacks_in(land).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum::<u16>();
                state
                    .play_wire(
                        catalogs,
                        ruleset,
                        &select_defender_casualties(if hits > 0 && blue_left > 0 {
                            unit_stacks_single(wire_stack_new(BLUE, 0u16, hits.min(blue_left)))
                        } else {
                            Vec::new()
                        }),
                    )
                    .unwrap();
            }
            TurnPhase::CombatAttackerCasualties => {
                let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                let overland = state.board.stacks_in(land).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum::<u16>();
                let beached = state.board.stacks_in_beaches(land).iter().map(|s| s.count).sum::<u16>();
                // Prefer leaving ≥1 overland and ≥1 beach when both layers are present (mixed retreat tests).
                let mut from_default = if overland > 0 && beached > 0 {
                    hits.min(overland.saturating_sub(1))
                } else {
                    hits.min(overland)
                };
                let mut from_beaches = hits.saturating_sub(from_default).min(if overland > 0 && beached > 0 { beached.saturating_sub(1) } else { beached });
                let mut remaining = hits.saturating_sub(from_default + from_beaches);
                let default_room = overland.saturating_sub(from_default);
                let take_default = remaining.min(default_room);
                from_default += take_default;
                remaining -= take_default;
                from_beaches += remaining.min(beached.saturating_sub(from_beaches));
                let mut casualties = axis_engine::domain::api::convert::layered_unit_stacks_on(BoardLayer::Default, Vec::new());
                if from_default > 0 {
                    casualties = axis_engine::domain::api::convert::layered_unit_stacks_on(
                        BoardLayer::Default,
                        unit_stacks_single(wire_stack_new(RED, 0u16, from_default)),
                    );
                }
                if from_beaches > 0 {
                    casualties.additional_properties.insert(
                        BoardLayer::Beaches.as_str().to_string(),
                        Box::new(unit_stacks_single(wire_stack_new(RED, 0u16, from_beaches))),
                    );
                }
                state
                    .play_wire(
                        catalogs,
                        ruleset,
                        &axis_engine::domain::api::convert::phase_action_select_attacker_casualties(casualties),
                    )
                    .unwrap();
            }
            TurnPhase::CombatAaaCasualties
            | TurnPhase::CombatAttackerSubmerge
            | TurnPhase::CombatDefenderSubmerge
            | TurnPhase::CombatDefenderFirstStrikeCasualties
            | TurnPhase::CombatAttackerFirstStrikeCasualties => {
                panic!("unexpected phase in land-only beach fight: {:?}", state.phase);
            }
            other => panic!("unexpected phase {other:?}"),
        }
        if state.active_battle.is_none() {
            panic!("battle ended before attacker decision");
        }
    }
}

#[test]
fn pure_beach_retreat_is_rejected() {
    let loaded = beach_assault_ruleset(false);
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 1);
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

    let land = TerritoryId::new(2);
    play_to_attacker_decision_on_land(&mut state, catalogs, ruleset, land);
    let err = state.play_wire(catalogs, ruleset, &retreat(TerritoryId::new(0))).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::InvalidRetreat(TerritoryId::new(0))));
    assert!(state.active_battle.is_some());
    assert!(!state.board.stacks_in_beaches(land).is_empty());
}

#[test]
fn mixed_retreat_leaves_beaches_and_continues_battle() {
    let loaded = beach_assault_ruleset(true);
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 1);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_unload(2u16)],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                ),
                wire_move_new([3u16, 2u16], wire_stack_new(RED, 0u16, 2)),
            ]),
        )
        .unwrap();

    let land = TerritoryId::new(2);
    assert!(!state.board.stacks_in_beaches(land).is_empty());
    assert!(state.board.stacks_in(land).iter().any(|s| s.power.id.get() == RED));

    play_to_attacker_decision_on_land(&mut state, catalogs, ruleset, land);
    // Casualties already assigned in CombatAttackerCasualties; decision is order-only.
    // Ensure survivors remain on both overland and beach for a continuing battle after retreat.
    let overland = state.board.stacks_in(land).iter().filter(|s| s.power.id.get() == RED).map(|s| s.count).sum::<u16>();
    let beached = state.board.stacks_in_beaches(land).iter().map(|s| s.count).sum::<u16>();
    assert!(overland >= 1, "need surviving overland attackers to retreat");
    assert!(beached >= 1, "need surviving beach attackers after casualties");
    state
        .play_wire(
            catalogs,
            ruleset,
            &axis_engine::domain::api::convert::phase_action_attacker_retreat(TerritoryId::new(3)),
        )
        .unwrap();

    assert!(state.active_battle.is_some(), "beach attackers keep the battle open");
    assert!(
        state.board.stacks_in(land).iter().all(|s| s.power.id.get() != RED),
        "overland attackers retreated"
    );
    assert!(!state.board.stacks_in_beaches(land).is_empty(), "beached attackers remain");
    assert!(matches!(
        state.phase,
        TurnPhase::CombatAttackerSubmerge
            | TurnPhase::CombatDefenderSubmerge
            | TurnPhase::CombatDefenderFirstStrikeCasualties
            | TurnPhase::CombatAttackerFirstStrikeCasualties
            | TurnPhase::CombatDefenderCasualties
            | TurnPhase::CombatAttackerCasualties
            | TurnPhase::CombatAttackerDecision
    ));
}
