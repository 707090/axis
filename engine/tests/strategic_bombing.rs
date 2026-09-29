use axis_engine::domain::api::convert::test::{combat_move_with_sbr, resolve_combat_kind};
use axis_engine::domain::api::convert::test::{wire_move_new, wire_stack_new};
use axis_engine::domain::api::openapi_gen::Territory;
use axis_engine::domain::catalog::catalogs::test::{HIT, UNIT_AAA, UNIT_BOMBER, alliances_axis_allies, powers_red_blue};
use axis_engine::domain::catalog::ids::test::*;
use axis_engine::domain::catalog::{TerritoryId, UnitId};
use axis_engine::domain::check_battle_order;
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::combat::CombatError;
use axis_engine::domain::pending_battle::PendingBattle;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::ruleset::test::{sbr_config, split_bomber_config};
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::test::industrial_complex;
use axis_engine::random::test::TestCombatRng;

#[test]
fn sbr_combat_move_places_bomber_in_structure_airspace() {
    let mut rng = TestCombatRng::new();
    let game_config = sbr_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert!(state.board.stacks_in(TerritoryId::new(HOME_B)).is_empty());
    assert_eq!(state.board.stacks_in_airspace(TerritoryId::new(HOME_B)).len(), 1);
}

#[test]
fn sbr_pending_after_combat_move() {
    let mut rng = TestCombatRng::new();
    let game_config = sbr_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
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
    let mut rng = TestCombatRng::new();
    let game_config = split_bomber_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    let path = [HOME_A, HOME_B];
    let stack = wire_stack_new(RED, BOMBER, 1);
    state
        .play_wire(
            &catalogs,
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
        CombatError::MustResolveFirst {
            territory: TerritoryId::new(HOME_A),
            kind: BattleKind::Regular,
            required: BattleKind::StrategicBombing,
        }
    );
}

#[test]
fn sbr_resolve_applies_structure_damage_without_combat_rounds() {
    // Every die shows a 2: the facility AA die (threshold 1) misses, and the lone bomber's damage
    // die is worth 2 points of damage.
    let mut rng = TestCombatRng::new();
    rng.constant(2);
    let game_config = sbr_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            &mut rng,
        )
        .unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(state.structure_at(TerritoryId::new(HOME_B)).expect("bombed territory has IC").damage, 2);
}

#[test]
fn sbr_uses_facility_aa_not_ground_aaa() {
    let mut rng = TestCombatRng::new();
    rng.constant(HIT);
    const SBR_BOMBER: u16 = 0;
    const SBR_AAA: u16 = 1;

    let game_config = GameConfigBuilder::new("sbr-ground-aaa")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_BOMBER, &UNIT_AAA])
        .catalog_territories(vec![Territory::land(3, RED), Territory::land(2, BLUE)])
        .catalog_structures(vec![industrial_complex()])
        .edges([(HOME_A, HOME_B)])
        .stacks([(HOME_A, wire_stack_new(RED, SBR_BOMBER, 1)), (HOME_B, wire_stack_new(BLUE, SBR_AAA, 3))])
        .structure_placements([(HOME_B, 0u16)])
        .expect_build("sbr-ground-aaa ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();

    // Three ground AAA would roll three dice and score three hits on a regular battle.
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            &mut rng,
        )
        .unwrap();

    // Facility AA rolls one die per bomber (not three from ground guns), so exactly one hit lands.
    assert_eq!(state.phase, TurnPhase::CombatAaaCasualties);
    assert_eq!(state.active_battle.as_ref().unwrap().defender_hits.total(), 1);
}
