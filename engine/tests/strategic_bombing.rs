use axis_engine::domain::api::convert::test::{
    combat_move_with_sbr, commit_interceptor_at, commit_interceptors_empty, resolve_combat_kind, select_sbr_attacker_casualties_on,
    select_sbr_defender_casualty_on, unit_stacks_single, wire_move_new, wire_stack_aircraft, wire_stack_new,
};
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::Territory;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, TerritoryId, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::combat::CombatError;
use axis_engine::domain::pending_battle::PendingBattle;
use axis_engine::domain::phase::{SbrRaidStep, TurnPhase};
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::ruleset::test::{sbr_config, sbr_escorts_config, split_bomber_config};
use axis_engine::domain::stack::BoardLayer;
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::test::industrial_complex;
use axis_engine::domain::validate_battle_order;
use axis_engine::random::test::TestCombatRng;

const SBR_BOMBER: u16 = 1;
const SBR_FIGHTER: u16 = 2;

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
            &GameConfigOptionalRules::default(),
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
            &GameConfigOptionalRules::default(),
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
            &GameConfigOptionalRules::default(),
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
        validate_battle_order(&pending, &pending[1]).unwrap_err(),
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
            &GameConfigOptionalRules::default(),
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            &mut rng,
        )
        .unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.structure_at(TerritoryId::new(HOME_B)).expect("bombed territory has IC").damage, 2);
    assert!(state.board.stacks_in_airspace(TerritoryId::new(HOME_B)).is_empty());
    // Surviving bombers retreat then flatten into Default when combat ends.
    assert_eq!(
        state.board.stacks_in(TerritoryId::new(HOME_B)).iter().filter(|s| s.unit.id == UnitId::new(BOMBER)).map(|s| s.count).sum::<u16>(),
        1
    );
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
            &GameConfigOptionalRules::default(),
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            &mut rng,
        )
        .unwrap();

    // Facility AA rolls one die per bomber (not three from ground guns), so exactly one hit lands.
    assert_eq!(
        state.phase,
        TurnPhase::StrategicBombing {
            step: SbrRaidStep::FacilityAaaCasualties
        }
    );
    assert_eq!(state.active_battle.as_ref().unwrap().defender_hits.total(), 1);
}
#[test]
fn escort_sbr_move_rejected_when_flag_off() {
    let mut rng = TestCombatRng::new();
    let game_config = sbr_escorts_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_with_sbr(
                Vec::new(),
                vec![
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1)),
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_FIGHTER, 1)),
                ],
            ),
            &mut rng,
        )
        .unwrap_err();
    let _ = err;
}

#[test]
fn escort_alone_needs_bomber_when_flag_on() {
    use axis_engine::action::error::NextPhaseError;
    use axis_engine::action::{MovementError, NeedsCompanion};

    let mut rng = TestCombatRng::new();
    let game_config = sbr_escorts_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let escorts_on = GameConfigOptionalRules {
        sbr_escorts_interceptors: Some(true),
        ..Default::default()
    };
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_FIGHTER, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::NeedsCompanion(NeedsCompanion::EscortWithoutBomber {
            destination: TerritoryId::new(HOME_B),
        }))
    );
}

#[test]
fn escort_sbr_move_and_commit_when_flag_on() {
    let mut rng = TestCombatRng::new();
    // AA miss then damage 2; air-duel rolls unused when interceptor commits after move.
    rng.constant(2);
    let game_config = sbr_escorts_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let escorts_on = GameConfigOptionalRules {
        sbr_escorts_interceptors: Some(true),
        ..Default::default()
    };
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &combat_move_with_sbr(
                Vec::new(),
                vec![
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1)),
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_FIGHTER, 1)),
                ],
            ),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CommitInterceptors { power: PowerId::new(BLUE) });
    assert_eq!(state.board.stacks_in_airspace(TerritoryId::new(HOME_B)).iter().map(|s| s.count).sum::<u16>(), 2);

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &commit_interceptor_at(TerritoryId::new(HOME_B), wire_stack_new(BLUE, SBR_FIGHTER, 2)),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.board.stacks_in_airspace(TerritoryId::new(HOME_B)).iter().filter(|s| s.power.id.get() == BLUE).map(|s| s.count).sum::<u16>(),
        2
    );
}

#[test]
fn sbr_air_duel_phases_then_escorts_retreated_before_aa() {
    // Attacker fire @1: one hit (escort+bomber roll); interceptor return @2 hits; AA miss; damage 2.
    let mut rng = TestCombatRng::new();
    rng.force_rolls_cycling([HIT, MISS, HIT, 3, 2]);
    let game_config = sbr_escorts_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let escorts_on = GameConfigOptionalRules {
        sbr_escorts_interceptors: Some(true),
        ..Default::default()
    };
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &combat_move_with_sbr(
                Vec::new(),
                vec![
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1)),
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_FIGHTER, 1)),
                ],
            ),
            &mut rng,
        )
        .unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &commit_interceptor_at(TerritoryId::new(HOME_B), wire_stack_new(BLUE, SBR_FIGHTER, 2)),
            &mut rng,
        )
        .unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::StrategicBombing {
            step: SbrRaidStep::DefenderCasualties
        }
    );
    // Kill one interceptor; the other returns fire @2.
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &select_sbr_defender_casualty_on(BoardLayer::StructureAirspace, BLUE, SBR_FIGHTER, 1),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::StrategicBombing {
            step: SbrRaidStep::AttackerCasualties
        }
    );
    // Escort spent 1 fuel on the raid path; wire identity must include remaining fuel.
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &select_sbr_attacker_casualties_on(BoardLayer::StructureAirspace, unit_stacks_single(wire_stack_aircraft(RED, SBR_FIGHTER, 1, 3))),
            &mut rng,
        )
        .unwrap();

    // Escort destroyed; bomber retreated then flattened when combat ended.
    assert!(state.active_battle.is_none());
    assert!(state.board.stacks_in_airspace(TerritoryId::new(HOME_B)).is_empty());
    assert_eq!(
        state.board.stacks_in(TerritoryId::new(HOME_B)).iter().filter(|s| s.unit.id == UnitId::new(SBR_BOMBER)).map(|s| s.count).sum::<u16>(),
        1
    );
    assert_eq!(state.structure_at(TerritoryId::new(HOME_B)).expect("IC").damage, 2);
}

#[test]
fn flag_on_no_interceptors_still_withdraws_escorts_before_aa() {
    let mut rng = TestCombatRng::new();
    rng.constant(2); // AA miss, damage 2
    let game_config = sbr_escorts_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let escorts_on = GameConfigOptionalRules {
        sbr_escorts_interceptors: Some(true),
        ..Default::default()
    };
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &combat_move_with_sbr(
                Vec::new(),
                vec![
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1)),
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_FIGHTER, 1)),
                ],
            ),
            &mut rng,
        )
        .unwrap();
    // Empty commit — no interceptors.
    state.play_wire(&catalogs, &ruleset, &escorts_on, &commit_interceptors_empty(), &mut rng).unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &escorts_on,
            &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            &mut rng,
        )
        .unwrap();

    assert!(state.active_battle.is_none());
    // Combat ended → overlays flattened; escort + bomber land on Default at the raid site.
    assert!(state.board.stacks_in_airspace(TerritoryId::new(HOME_B)).is_empty());
    assert_eq!(
        state.board.stacks_in(TerritoryId::new(HOME_B)).iter().filter(|s| s.unit.id == UnitId::new(SBR_BOMBER)).map(|s| s.count).sum::<u16>(),
        1
    );
    assert_eq!(
        state
            .board
            .stacks_in(TerritoryId::new(HOME_B))
            .iter()
            .filter(|s| s.unit.id == UnitId::new(SBR_FIGHTER) && s.power.id.get() == RED)
            .map(|s| s.count)
            .sum::<u16>(),
        1
    );
    assert_eq!(state.structure_at(TerritoryId::new(HOME_B)).expect("IC").damage, 2);
}
