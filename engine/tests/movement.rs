use axis_engine::action::{MovementError, NeedsContinuation, NextPhaseError};
use axis_engine::domain::PendingBattle;
use axis_engine::domain::api::convert::test::{combat_move, empty_mobilization, noncombat_move};
use axis_engine::domain::api::convert::test::{
    wire_load, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_unload,
};
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory as ApiTerritory, Unit as ApiUnit, UnitAbility, UnitAbilityTag, UnitDomain};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, TerritoryId, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::combat::test::resolve_regular_battle_to_noncombat;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::ruleset::test::{air_fuel_red_vs_blue_config, two_land_config};
use axis_engine::domain::stack::test::red_fighter_fuel;
use axis_engine::domain::stack::{UnitStack, UnitStacks};
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestGameRng;

#[test]
fn aircraft_combat_then_noncombat_spends_remaining_fuel() {
    let mut rng = TestGameRng::new();
    rng.force_rolls_cycling([HIT, MISS]);
    let game_config = air_fuel_red_vs_blue_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    const FIGHTER: u16 = 0;
    const BLUE_INFANTRY: u16 = 1;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(red_fighter_fuel(&state, HOME_B), Some(3));
    resolve_regular_battle_to_noncombat(&mut state, &catalogs, &ruleset, TerritoryId::new(HOME_B), FIGHTER, BLUE_INFANTRY, &mut rng);

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_new([HOME_B, HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::ExceedsFuel {
            unit: UnitId::new(FIGHTER),
            need: 2,
            have: 1,
        })
    );

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_new([HOME_B, HOME_A], wire_stack_aircraft(RED, FIGHTER, 1, 3))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(red_fighter_fuel(&state, HOME_A), Some(2));
}

#[test]
fn noncombat_allows_unmoved_half_after_partial_combat_move() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("partial-combat-then-noncombat")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, BLUE), ApiTerritory::land(2, RED)])
        .edges([(HOME_A, HOME_B), (HOME_A, HOME_C)])
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 3))])
        .expect_build("partial-combat-then-noncombat ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
            &mut rng,
        )
        .unwrap();

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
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
    let mut rng = TestGameRng::new();
    let game_config = two_land_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let red = *catalogs.expect_power(PowerId::new(RED));
    let infantry = catalogs.expect_unit(UnitId::new(INFANTRY));
    let home_a = TerritoryId::new(HOME_A);
    let home_a_territory = catalogs.expect_territory(home_a).clone();

    // Simulate: 2 attacked and retreated (moved), 1 never left (unmoved).
    state.board.stacks_mut().insert(
        home_a_territory,
        UnitStacks::from_vec(vec![
            UnitStack::new(red, infantry.clone(), 1),
            UnitStack::new(red, infantry.clone(), 2).with_moved(&catalogs, true),
        ]),
    );
    assert_eq!(state.board.stacks_in(home_a).len(), 2);

    state.phase = TurnPhase::NoncombatMove;
    // Unmoved half can still leave.
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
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
        UnitStacks::from_vec(vec![
            UnitStack::new(red, infantry.clone(), 1),
            UnitStack::new(red, infantry.clone(), 2).with_moved(&catalogs, true),
        ]),
    );
    state.phase = TurnPhase::Mobilization;
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_mobilization(), &mut rng).unwrap();

    let stacks = state.board.stacks_in(home_a);
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].count, 3);
    assert!(!stacks[0].moved);
}

#[test]
fn combat_move_merges_infantry_from_different_origins() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("combat-two-origin-merge")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, BLUE), ApiTerritory::land(2, RED)])
        .edges([(HOME_A, HOME_B), (HOME_C, HOME_B)])
        .stacks([
            (HOME_A, wire_stack_new(RED, INFANTRY, 2)),
            (HOME_B, wire_stack_new(BLUE, INFANTRY, 1)),
            (HOME_C, wire_stack_new(RED, INFANTRY, 3)),
        ])
        .expect_build("combat-two-origin-merge ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![
                wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2)),
                wire_move_new([HOME_C, HOME_B], wire_stack_new(RED, INFANTRY, 3)),
            ]),
            &mut rng,
        )
        .unwrap();

    let attackers: Vec<_> = state.board.stacks_in(TerritoryId::new(HOME_B)).iter().filter(|s| s.power == PowerId::new(RED)).collect();
    assert_eq!(attackers.len(), 1);
    assert_eq!(attackers[0].count, 5);
    assert!(attackers[0].moved);
}

#[test]
fn noncombat_move_merges_infantry_from_different_origins() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("ncm-two-origin-merge")
        .alliances(alliances_axis())
        .powers(powers_red())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, RED), ApiTerritory::land(2, RED)])
        .edges([(HOME_A, HOME_B), (HOME_C, HOME_B)])
        .stacks([
            (HOME_A, wire_stack_new(RED, INFANTRY, 2)),
            (HOME_B, wire_stack_new(RED, INFANTRY, 1)),
            (HOME_C, wire_stack_new(RED, INFANTRY, 3)),
        ])
        .expect_build("ncm-two-origin-merge ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::NoncombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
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
    let mut rng = TestGameRng::new();
    const SUBMARINE_UNIT: u16 = 0;
    const DESTROYER_UNIT: u16 = 1;
    let game_config = GameConfigBuilder::new("contested-sea-escape")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units(vec![
            ApiUnit::new(
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
            ),
            UNIT_DESTROYER.clone(),
        ])
        .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([(0u16, wire_stack_new(RED, SUBMARINE_UNIT, 1)), (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))])
        .expect_build("contested-sea-escape ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, SUBMARINE_UNIT, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.board.stacks_in(TerritoryId::new(0)).iter().all(|s| s.power != PowerId::new(RED)));
    assert_eq!(state.board.stacks_in(TerritoryId::new(1))[0].count, 1);
}

#[test]
fn allows_destroyer_contested_sea_escape() {
    let mut rng = TestGameRng::new();
    const DESTROYER_UNIT: u16 = 0;
    let game_config = GameConfigBuilder::new("destroyer-sea-escape")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_DESTROYER])
        .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([(0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)), (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))])
        .expect_build("destroyer-sea-escape ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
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
    let mut rng = TestGameRng::new();
    const TRANSPORT_UNIT: u16 = 0;
    const DESTROYER_UNIT: u16 = 1;
    let game_config = GameConfigBuilder::new("transport-sea-escape")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([(0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)), (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))])
        .expect_build("transport-sea-escape ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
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
    let mut rng = TestGameRng::new();
    const DESTROYER_UNIT: u16 = 0;
    let game_config = GameConfigBuilder::new("hostile-sea-leave-return")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_DESTROYER])
        .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([(0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)), (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))])
        .expect_build("hostile-sea-leave-return ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([0u16, 1u16, 0u16], wire_stack_new(RED, DESTROYER_UNIT, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(0), BattleKind::Regular)]
    );
    assert!(state.board.stacks_in(TerritoryId::new(0)).iter().any(|s| s.power == PowerId::new(RED)));
}

#[test]
fn allows_combat_load_unload_in_friendly_passive_only_sea() {
    let mut rng = TestGameRng::new();
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;
    const SUBMARINE: u16 = 2;
    let game_config = GameConfigBuilder::new("friendly-sub-sea-load")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_SUBMARINE])
        .catalog_territories(vec![ApiTerritory::land(1, RED), ApiTerritory::sea(), ApiTerritory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INFANTRY, 1)),
            (1u16, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1u16, wire_stack_new(BLUE, SUBMARINE, 1)),
            (2u16, wire_stack_new(BLUE, INFANTRY, 1)),
        ])
        .expect_build("friendly-sub-sea-load ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let channel = catalogs.expect_territory(TerritoryId::new(1)).clone();
    let red = *catalogs.expect_power(PowerId::new(RED));
    assert!(state.is_territory_friendly(channel, red), "Passive-only sea stays friendly");
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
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
    let mut rng = TestGameRng::new();
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;
    const DESTROYER: u16 = 2;
    let game_config = GameConfigBuilder::new("hostile-sea-load")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![ApiTerritory::land(1, RED), ApiTerritory::sea(), ApiTerritory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INFANTRY, 1)),
            (1u16, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1u16, wire_stack_new(BLUE, DESTROYER, 1)),
            (2u16, wire_stack_new(BLUE, INFANTRY, 1)),
        ])
        .expect_build("hostile-sea-load ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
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
    let mut rng = TestGameRng::new();
    const DESTROYER: u16 = 0;
    const CRUISER: u16 = 1;
    let game_config = GameConfigBuilder::new("escape-hostile-intermediate")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_DESTROYER, &UNIT_CRUISER])
        .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea(), ApiTerritory::sea()])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, DESTROYER, 1)),
            (0u16, wire_stack_new(BLUE, DESTROYER, 1)),
            (1u16, wire_stack_new(BLUE, CRUISER, 1)),
        ])
        .expect_build("escape-hostile-intermediate ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
}

#[test]
fn rejects_passive_only_sea_escape_to_empty_friendly() {
    let mut rng = TestGameRng::new();
    const DESTROYER: u16 = 0;
    const SUBMARINE: u16 = 1;
    let game_config = GameConfigBuilder::new("passive-only-no-escape")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_DESTROYER, &UNIT_SUBMARINE])
        .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([(0u16, wire_stack_new(RED, DESTROYER, 1)), (0u16, wire_stack_new(BLUE, SUBMARINE, 1))])
        .expect_build("passive-only-no-escape ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let sea_a = catalogs.expect_territory(TerritoryId::new(0)).clone();
    let red = *catalogs.expect_power(PowerId::new(RED));
    assert!(!state.is_territory_hostile(sea_a, red));
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::Incomplete(TerritoryId::new(1))))
    );
}
