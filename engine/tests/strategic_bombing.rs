use axis_engine::domain::api::convert::test::{
    combat_move_with_sbr, commit_interceptor_at, commit_interceptors_empty, resolve_combat_kind, select_sbr_attacker_casualties_on,
    select_sbr_defender_casualty_on, unit_stacks_single, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new,
    wire_unload,
};
use axis_engine::domain::api::openapi_gen::Options;
use axis_engine::domain::api::openapi_gen::Territory;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, TerritoryId, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::combat::CombatError;
use axis_engine::domain::pending_battle::PendingBattle;
use axis_engine::domain::phase::{SbrRaidStep, TurnPhase};
use axis_engine::domain::rules::test::GameConfigBuilder;
use axis_engine::domain::rules::test::{sbr_config, sbr_escorts_config, split_bomber_config};
use axis_engine::domain::stack::BoardLayer;
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::test::industrial_complex;
use axis_engine::domain::validate_battle_order;
use axis_engine::random::test::TestGameRng;

const SBR_BOMBER: u16 = 1;
const SBR_FIGHTER: UnitId = UnitId::new(2);

#[test]
fn sbr_combat_move_places_bomber_in_structure_airspace() {
    let mut rng = TestGameRng::new();
    let game_config = sbr_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert!(state.board.stacks_in(HOME_B).is_empty());
    assert_eq!(state.board.stacks_in_airspace(HOME_B).len(), 1);
}

#[test]
fn sbr_pending_after_combat_move() {
    let mut rng = TestGameRng::new();
    let game_config = sbr_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(state.pending_battles(), vec![PendingBattle::new(HOME_B, BattleKind::StrategicBombing)]);
}

#[test]
fn split_bombers_identical_path_create_regular_and_sbr_pending() {
    let mut rng = TestGameRng::new();
    let game_config = split_bomber_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;
    let path = [HOME_A, HOME_B];
    let stack = wire_stack_new(RED, BOMBER, 1);
    state
        .play_wire(
            &rules,
            &combat_move_with_sbr(vec![wire_move_new(path, stack.clone())], vec![wire_move_new(path, stack)]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles();
    assert_eq!(
        pending,
        vec![
            PendingBattle::new(HOME_B, BattleKind::StrategicBombing),
            PendingBattle::new(HOME_B, BattleKind::Regular),
        ]
    );
    assert_eq!(
        state.board.stacks_in(HOME_B).iter().filter(|s| s.unit == BOMBER).map(|s| s.count).sum::<u16>(),
        1
    );
    assert_eq!(state.board.stacks_in_airspace(HOME_B).iter().map(|s| s.count).sum::<u16>(), 1);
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
            territory: HOME_A,
            kind: BattleKind::Regular,
            required: BattleKind::StrategicBombing,
        }
    );
}

/// SBR and Regular share a territory: finishing the raid must not capture/assert on land defenders.
#[test]
fn sbr_then_regular_at_same_territory_returns_to_select() {
    let mut rng = TestGameRng::new();
    rng.constant(2); // facility AA miss @1, bomber damage 2
    let game_config = split_bomber_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;
    let path = [HOME_A, HOME_B];
    let stack = wire_stack_new(RED, BOMBER, 1);
    state
        .play_wire(
            &rules,
            &combat_move_with_sbr(vec![wire_move_new(path, stack.clone())], vec![wire_move_new(path, stack)]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.pending_battles(),
        vec![
            PendingBattle::new(HOME_B, BattleKind::StrategicBombing),
            PendingBattle::new(HOME_B, BattleKind::Regular),
        ]
    );

    state.play_wire(&rules, &resolve_combat_kind(HOME_B, BattleKind::StrategicBombing), &mut rng).unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(state.pending_battles(), vec![PendingBattle::new(HOME_B, BattleKind::Regular)]);
    assert_eq!(state.structure_at(HOME_B).expect("IC").damage, 2);
    assert!(state.board.stacks_in_airspace(HOME_B).is_empty());
    // Blue infantry still defending; SBR bomber on Retreated (not yet flattened).
    assert_eq!(
        state.board.stacks_in(HOME_B).iter().filter(|s| s.unit == INFANTRY && s.power == BLUE).map(|s| s.count).sum::<u16>(),
        1
    );
    assert_eq!(
        state.board.stacks_in_layer(BoardLayer::Retreated, HOME_B).iter().filter(|s| s.unit == BOMBER && s.power == RED).map(|s| s.count).sum::<u16>(),
        1
    );
}

#[test]
fn sbr_resolve_applies_structure_damage_without_combat_rounds() {
    // Every die shows a 2: the facility AA die (threshold 1) misses, and the lone bomber's damage
    // die is worth 2 points of damage.
    let mut rng = TestGameRng::new();
    rng.constant(2);
    let game_config = sbr_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    state.play_wire(&rules, &resolve_combat_kind(HOME_B, BattleKind::StrategicBombing), &mut rng).unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.structure_at(HOME_B).expect("bombed territory has IC").damage, 2);
    assert!(state.board.stacks_in_airspace(HOME_B).is_empty());
    // Surviving bombers retreat then flatten into Default when combat ends.
    assert_eq!(
        state.board.stacks_in(HOME_B).iter().filter(|s| s.unit == BOMBER).map(|s| s.count).sum::<u16>(),
        1
    );
}

#[test]
fn sbr_uses_facility_aa_not_ground_aaa() {
    let mut rng = TestGameRng::new();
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
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));

    // Three ground AAA would roll three dice and score three hits on a regular battle.
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    state.play_wire(&rules, &resolve_combat_kind(HOME_B, BattleKind::StrategicBombing), &mut rng).unwrap();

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
    let mut rng = TestGameRng::new();
    let game_config = sbr_escorts_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &rules,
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

    let mut rng = TestGameRng::new();
    let mut game_config = sbr_escorts_config();
    game_config.rules.options = Some(Options {
        sbr_escorts_interceptors: true,
        ..Default::default()
    });
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &rules,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_FIGHTER, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::NeedsCompanion(NeedsCompanion::EscortWithoutBomber { destination: HOME_B }))
    );
}

#[test]
fn escort_sbr_move_and_commit_when_flag_on() {
    let mut rng = TestGameRng::new();
    // AA miss then damage 2; air-duel rolls unused when interceptor commits after move.
    rng.constant(2);
    let mut game_config = sbr_escorts_config();
    game_config.rules.options = Some(Options {
        sbr_escorts_interceptors: true,
        ..Default::default()
    });
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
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

    assert_eq!(state.phase, TurnPhase::CommitInterceptors { power: BLUE });
    assert_eq!(state.board.stacks_in_airspace(HOME_B).iter().map(|s| s.count).sum::<u16>(), 2);

    state.play_wire(&rules, &commit_interceptor_at(HOME_B, wire_stack_new(BLUE, SBR_FIGHTER, 2)), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.board.stacks_in_airspace(HOME_B).iter().filter(|s| s.power == BLUE).map(|s| s.count).sum::<u16>(),
        2
    );
}

#[test]
fn sbr_air_duel_phases_then_escorts_retreated_before_aa() {
    // Attacker fire @1: one hit (escort+bomber roll); interceptor return @2 hits; AA miss; damage 2.
    let mut rng = TestGameRng::new();
    rng.force_rolls_cycling([HIT, MISS, HIT, 3, 2]);
    let mut game_config = sbr_escorts_config();
    game_config.rules.options = Some(Options {
        sbr_escorts_interceptors: true,
        ..Default::default()
    });
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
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
    state.play_wire(&rules, &commit_interceptor_at(HOME_B, wire_stack_new(BLUE, SBR_FIGHTER, 2)), &mut rng).unwrap();
    state.play_wire(&rules, &resolve_combat_kind(HOME_B, BattleKind::StrategicBombing), &mut rng).unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::StrategicBombing {
            step: SbrRaidStep::DefenderCasualties
        }
    );
    // Kill one interceptor; the other returns fire @2.
    state
        .play_wire(
            &rules,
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
            &rules,
            &select_sbr_attacker_casualties_on(BoardLayer::StructureAirspace, unit_stacks_single(wire_stack_aircraft(RED, SBR_FIGHTER, 1, 3))),
            &mut rng,
        )
        .unwrap();

    // Escort destroyed; bomber retreated then flattened when combat ended.
    assert!(state.active_battle.is_none());
    assert!(state.board.stacks_in_airspace(HOME_B).is_empty());
    assert_eq!(
        state.board.stacks_in(HOME_B).iter().filter(|s| s.unit == UnitId::new(SBR_BOMBER)).map(|s| s.count).sum::<u16>(),
        1
    );
    assert_eq!(state.structure_at(HOME_B).expect("IC").damage, 2);
}

#[test]
fn jets_raise_interceptor_sbr_defense_to_three() {
    // Attacker air-duel miss; interceptor return face 3 hits only with Jets (base defense 2 → 3).
    let mut rng = TestGameRng::new();
    rng.force_rolls_cycling([MISS, MISS, 3, MISS, 2]);
    let mut game_config = sbr_escorts_config();
    game_config.rules.options = Some(Options {
        sbr_escorts_interceptors: true,
        ..Default::default()
    });
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.techs = std::collections::BTreeMap::from([(BLUE, std::collections::BTreeSet::from([axis_engine::domain::tech::ids::JET_FIGHTERS]))]);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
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
    state.play_wire(&rules, &commit_interceptor_at(HOME_B, wire_stack_new(BLUE, SBR_FIGHTER, 1)), &mut rng).unwrap();
    state.play_wire(&rules, &resolve_combat_kind(HOME_B, BattleKind::StrategicBombing), &mut rng).unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::StrategicBombing {
            step: SbrRaidStep::AttackerCasualties
        },
        "Jets interceptor defense 3 should hit on face 3"
    );
}

#[test]
fn flag_on_no_interceptors_still_withdraws_escorts_before_aa() {
    let mut rng = TestGameRng::new();
    rng.constant(2); // AA miss, damage 2
    let mut game_config = sbr_escorts_config();
    game_config.rules.options = Some(Options {
        sbr_escorts_interceptors: true,
        ..Default::default()
    });
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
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
    state.play_wire(&rules, &commit_interceptors_empty(), &mut rng).unwrap();
    state.play_wire(&rules, &resolve_combat_kind(HOME_B, BattleKind::StrategicBombing), &mut rng).unwrap();

    assert!(state.active_battle.is_none());
    // Combat ended → overlays flattened; escort + bomber land on Default at the raid site.
    assert!(state.board.stacks_in_airspace(HOME_B).is_empty());
    assert_eq!(
        state.board.stacks_in(HOME_B).iter().filter(|s| s.unit == UnitId::new(SBR_BOMBER)).map(|s| s.count).sum::<u16>(),
        1
    );
    assert_eq!(
        state.board.stacks_in(HOME_B).iter().filter(|s| s.unit == SBR_FIGHTER && s.power == RED).map(|s| s.count).sum::<u16>(),
        1
    );
    assert_eq!(state.structure_at(HOME_B).expect("IC").damage, 2);
}

/// SBR must fully resolve before any amphibious assault, even a trivial/undefended one reached via
/// a never-contested sea (1942 2e p.11). Regression for a bug where the trivial amphibious
/// assault's cargo materialized onto the beach -- and the land auto-captured -- immediately at
/// Combat Move commit, racing ahead of the still-pending SBR raid.
#[test]
fn sbr_resolves_before_trivial_amphibious_assault_materializes() {
    const SEA: TerritoryId = TerritoryId::new(2);
    const TARGET_LAND: TerritoryId = TerritoryId::new(3);

    let mut rng = TestGameRng::new();
    rng.constant(2); // Facility AA misses (threshold 1); the damage die is worth 2.
    let game_config = GameConfigBuilder::new("sbr-before-amphibious")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .land(3, RED)
        .land(2, BLUE)
        .sea()
        .land(0, BLUE)
        .units([UNIT_INFANTRY.clone(), UNIT_BOMBER.clone(), UNIT_TRANSPORT.clone()])
        .structure(industrial_complex())
        .edges([(HOME_A, HOME_B), (SEA, TARGET_LAND)])
        .stack(HOME_A, wire_stack_new(RED, SBR_BOMBER, 1))
        .stack(SEA, wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, INFANTRY, 1))))
        .structure_at(HOME_B, 0u16)
        .expect_build("sbr-before-amphibious ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move_with_sbr(
                vec![wire_move_with_actions(
                    SEA,
                    [wire_unload(TARGET_LAND)],
                    wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, INFANTRY, 1))),
                )],
                vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, SBR_BOMBER, 1))],
            ),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.pending_battles(),
        vec![
            PendingBattle::new(HOME_B, BattleKind::StrategicBombing),
            PendingBattle::trivial(TARGET_LAND, BattleKind::Amphibious),
        ]
    );
    assert!(
        state.board.stacks_in_beaches(TARGET_LAND).is_empty(),
        "amphibious cargo must not materialize before the pending SBR raid resolves"
    );

    state.play_wire(&rules, &resolve_combat_kind(HOME_B, BattleKind::StrategicBombing), &mut rng).unwrap();

    // SBR is now fully resolved; the trivial amphibious assault auto-drains behind it.
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TARGET_LAND).map(|p| p.id), Some(RED));
}
