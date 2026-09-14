use axis_engine::action::{MobilizationError, NextPhaseError};
use axis_engine::domain::api::convert::{empty_purchases, unit_stacks_single, wire_move_new, wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
use axis_engine::domain::api::loaded::LoadedRuleset;
use axis_engine::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter,
    UnitFilterInclude,
};
use axis_engine::domain::catalog::{CatalogResolved, StructureDef, StructureId, TerritoryDef, TerritoryId};
use axis_engine::domain::combat::CombatError;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::StructurePlacement;
use axis_engine::random::TestCombatRng;
use axis_engine::test_support::ids::*;
use axis_engine::test_support::{
    combat_move, empty_combat_move, empty_noncombat_move, mobilization_on, noncombat_move, purchase_orders, purchase_stack, resolve_combat, retreat,
};

#[test]
fn mobilization_rejects_ic_not_controlled_since_turn_start() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::example_tiny();
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    let westland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));
    let ic = StructureDef::expect_from_wire(&catalogs, &(StructureId::new(0)));

    state.play_wire(catalogs, &ruleset, &purchase_stack(RED, INFANTRY, 1), &mut rng).unwrap();
    state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
    state.play_wire(catalogs, &ruleset, &empty_noncombat_move(), &mut rng).unwrap();

    state.structures.insert(westland, StructurePlacement { structure: ic, damage: 0 });
    state.control.insert(westland, state.current_power());

    let err = state
        .play_wire(
            catalogs,
            &ruleset,
            &mobilization_on(westland.id, unit_stacks_single(wire_stack_new(RED, INFANTRY, 1))),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::Mobilization(MobilizationError::NotControlledSinceTurnStart(westland.id)));
}

#[test]
fn air_landing_rejects_ally_territory_lost_since_turn_start() {
    let mut rng = TestCombatRng::new();
    const RED_HOME: u16 = 0;
    const BLUE_HOME: u16 = 1;
    const FIGHTER: u16 = 0;
    let loaded = LoadedRuleset::from_parts(
        "ally-landing-turn-history",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Fighter", UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, [])],
        vec![Territory::land("Red Home", 2, RED), Territory::land("Blue Home", 2, BLUE)],
        vec![],
        vec![(RED_HOME, BLUE_HOME)],
        vec![(RED_HOME, wire_stack_aircraft(RED, FIGHTER, 1, 4))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    let blue_home = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(BLUE_HOME)));

    state.play_wire(catalogs, &ruleset, &purchase_orders(empty_purchases()), &mut rng).unwrap();
    state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
    state.control.insert(blue_home, state.current_power());

    let err = state
        .play_wire(
            catalogs,
            &ruleset,
            &noncombat_move(vec![wire_move_new([RED_HOME, BLUE_HOME], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(err, NextPhaseError::MovementError(_)));
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn land_combat_without_combat_unload_is_not_amphibious_sea_battle() {
    let mut rng = TestCombatRng::new();
    const RED_SHORE: u16 = 0;
    const BLUE_BEACH: u16 = 1;
    const CHANNEL: u16 = 2;
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;
    let loaded = LoadedRuleset::from_parts(
        "walked-not-amphibious",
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
    assert!(pending.iter().any(|battle| battle.territory == TerritoryId::new(BLUE_BEACH)));
    assert!(!pending.iter().any(|battle| battle.territory == TerritoryId::new(CHANNEL)));
}

#[test]
fn retreat_rejects_destination_not_used_as_attack_source() {
    let mut rng = TestCombatRng::new();
    rng.constant(6);
    const LAND_A: u16 = 0;
    const LAND_B: u16 = 1;
    const LAND_C: u16 = 2;
    let loaded = LoadedRuleset::from_parts(
        "retreat-attack-source",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
        vec![
            Territory::land("Land A", 2, RED),
            Territory::land("Land B", 2, BLUE),
            Territory::land("Land C", 2, BLUE),
        ],
        vec![],
        vec![(LAND_A, LAND_B), (LAND_B, LAND_C)],
        vec![(LAND_A, wire_stack_new(RED, INFANTRY, 3)), (LAND_B, wire_stack_new(BLUE, INFANTRY, 1))],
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
            &combat_move(vec![wire_move_new([LAND_A, LAND_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state.play_wire(catalogs, &ruleset, &resolve_combat(TerritoryId::new(LAND_B)), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);

    let err = state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(LAND_C)), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::InvalidRetreat(TerritoryId::new(LAND_C))));
}

#[test]
fn retreat_allows_destination_matching_combat_move_origin() {
    let mut rng = TestCombatRng::new();
    rng.constant(6);
    let loaded = LoadedRuleset::from_parts(
        "retreat-turn-history",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("retreat-turn-history ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let mut state = GameState::from_loaded(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state.play_wire(catalogs, &ruleset, &resolve_combat(TerritoryId::new(HOME_B)), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);

    state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(HOME_A)), &mut rng).unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    let red_in_a: u16 =
        state.board.stacks_in(TerritoryId::new(HOME_A)).iter().filter(|s| s.power.id == axis_engine::domain::catalog::PowerId::new(RED)).map(|s| s.count).sum();
    assert!(red_in_a > 0);
}

#[test]
fn retreat_rejects_air_only_attack_source() {
    let mut rng = TestCombatRng::new();
    rng.constant(6);
    const LAND_A: u16 = 0;
    const LAND_B: u16 = 1;
    const LAND_C: u16 = 2;
    const FIGHTER: u16 = 1;
    let loaded = LoadedRuleset::from_parts(
        "retreat-air-source",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new("Fighter", UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, []),
        ],
        vec![
            Territory::land("Land A", 2, RED),
            Territory::land("Land B", 2, BLUE),
            Territory::land("Land C", 2, RED),
        ],
        vec![],
        vec![(LAND_A, LAND_B), (LAND_C, LAND_B)],
        vec![
            (LAND_A, wire_stack_new(RED, INFANTRY, 3)),
            (LAND_C, wire_stack_aircraft(RED, FIGHTER, 1, 4)),
            (LAND_B, wire_stack_new(BLUE, INFANTRY, 1)),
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
                wire_move_new([LAND_A, LAND_B], wire_stack_new(RED, INFANTRY, 3)),
                wire_move_new([LAND_C, LAND_B], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
            ]),
            &mut rng,
        )
        .unwrap();
    assert!(
        !state.turn_history.valid_retreat_destination(TerritoryId::new(LAND_B), TerritoryId::new(LAND_C)),
        "air origin must not be a retreat destination"
    );
    assert!(state.turn_history.valid_retreat_destination(TerritoryId::new(LAND_B), TerritoryId::new(LAND_A)));

    state.play_wire(catalogs, &ruleset, &resolve_combat(TerritoryId::new(LAND_B)), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);

    let err = state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(LAND_C)), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::InvalidRetreat(TerritoryId::new(LAND_C))));
}
