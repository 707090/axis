//! Combat Move `disengaged_territories`: default engage Passive-only co-presence; listed
//! territories suppress pending battles when every defender has the Passive tag.

use axis_engine::action::NextPhaseError;
use axis_engine::action::{MovementError, NeedsCompanion};
use axis_engine::domain::api::convert::test::{combat_move, combat_move_disengaged, empty_combat_move};
use axis_engine::domain::api::convert::test::{wire_load, wire_move_new, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_unload};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::{Power, Territory};
use axis_engine::domain::catalog::test::{
    AXIS, BLUE, RED, UNIT_BATTLESHIP, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_SUBMARINE, UNIT_TRANSPORT, alliances_axis_allies, power_blue, power_red,
    powers_red_blue,
};
use axis_engine::domain::catalog::{PowerId, TerritoryId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::pending_battle::PendingBattle;
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestCombatRng;
use std::collections::BTreeMap;

const INFANTRY: u16 = 0;
const TRANSPORT: u16 = 1;
const SUBMARINE: u16 = 2;
const DESTROYER: u16 = 3;

fn passive_sea_shared() -> GameConfig {
    GameConfigBuilder::new("disengage-passive-sea")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .unit(&UNIT_TRANSPORT)
        .unit(&UNIT_SUBMARINE)
        .unit(&UNIT_DESTROYER)
        .unit(&UNIT_BATTLESHIP)
        .land(1, RED)
        .sea()
        .land(1, BLUE)
        .sea()
        .sea()
        .edges([(0, 1), (1, 2), (0, 3), (3, 1), (1, 4)])
        .stacks([
            (0u16, wire_stack_new(RED, INFANTRY, 1)),
            (1u16, wire_stack_new(RED, DESTROYER, 1)),
            (1u16, wire_stack_new(BLUE, SUBMARINE, 1)),
            (2u16, wire_stack_new(BLUE, INFANTRY, 1)),
            (3u16, wire_stack_new(RED, DESTROYER, 1)),
            (4u16, wire_stack_new(BLUE, TRANSPORT, 1)),
        ])
        .expect_build("disengage-passive-sea ruleset")
}

#[test]
fn default_engage_opens_regular_pending_for_passive_only_sea() {
    let mut rng = TestCombatRng::new();
    let game_config = passive_sea_shared();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
    );
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
}

#[test]
fn disengage_suppresses_passive_only_sea_battle() {
    let mut rng = TestCombatRng::new();
    let game_config = passive_sea_shared();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_disengaged(Vec::new(), vec![1u16]),
            &mut rng,
        )
        .unwrap();

    assert!(state.pending_battles(&ruleset.board).is_empty());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.turn_history.is_disengaged(TerritoryId::new(1)));
}

#[test]
fn mixed_stop_and_pass_engages_destination_and_stop_sea() {
    let mut rng = TestCombatRng::new();
    let game_config = passive_sea_shared();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    // Home Sea DD passes through Channel (Passive sub) into Far Sea (Passive transport).
    // Channel DD stays put. Channel keeps a Regular fight (sub); Far Sea is a trivial transport
    // sink drained immediately after Combat Move.
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([3u16, 1u16, 4u16], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
    );
    assert!(
        state.board.stacks_in(TerritoryId::new(4)).iter().any(|s| s.power.id.get() == RED && s.unit.id.get() == DESTROYER),
        "passer ended in Far Sea"
    );
    assert!(
        !state.board.stacks_in(TerritoryId::new(4)).iter().any(|s| s.power.id.get() == BLUE),
        "Far Sea transport was trivially sunk"
    );
}

#[test]
fn rejects_disengage_of_hostile_sea() {
    let mut rng = TestCombatRng::new();
    const DD: u16 = 0;
    let game_config = GameConfigBuilder::new("disengage-hostile-sea")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_DESTROYER])
        .catalog_territories(vec![Territory::sea(), Territory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([(0u16, wire_stack_new(RED, DD, 1)), (0u16, wire_stack_new(BLUE, DD, 1))])
        .expect_build("disengage-hostile-sea ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_disengaged(Vec::new(), vec![0u16]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::DisengageNotEligible {
            territory: TerritoryId::new(0)
        })
    );
}

#[test]
fn amphibious_disengage_skips_sea_step_and_keeps_bombard_eligible() {
    let mut rng = TestCombatRng::new();
    const INF: u16 = 0;
    const TRANS: u16 = 1;
    const SUB: u16 = 2;
    const BB: u16 = 3;
    let game_config = GameConfigBuilder::new("amphib-disengage-bombard")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_SUBMARINE, &UNIT_BATTLESHIP])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INF, 1)),
            (1u16, wire_stack_carrier(RED, TRANS, Vec::new())),
            (1u16, wire_stack_new(RED, BB, 1)),
            (1u16, wire_stack_new(BLUE, SUB, 1)),
            (2u16, wire_stack_new(BLUE, INF, 1)),
        ])
        .expect_build("amphib-disengage-bombard ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_disengaged(
                vec![wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INF, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANS, Vec::new()),
                )],
                vec![1u16],
            ),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(2), BattleKind::Amphibious)]
    );
    assert!(!state.turn_history.has_combat_concluded(TerritoryId::new(1)));

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &axis_engine::domain::api::convert::test::resolve_combat_kind(TerritoryId::new(2), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::SelectBombardment
        }
    );
    assert_eq!(state.active_battle.as_ref().map(|b| b.territory.id), Some(TerritoryId::new(2)));
}

#[test]
fn amphibious_default_engage_opens_sea_step_and_blocks_bombard() {
    let mut rng = TestCombatRng::new();
    const INF: u16 = 0;
    const TRANS: u16 = 1;
    const SUB: u16 = 2;
    const BB: u16 = 3;
    let game_config = GameConfigBuilder::new("amphib-engage-blocks-bombard")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_SUBMARINE, &UNIT_BATTLESHIP])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INF, 1)),
            (1u16, wire_stack_carrier(RED, TRANS, Vec::new())),
            (1u16, wire_stack_new(RED, BB, 1)),
            (1u16, wire_stack_new(BLUE, SUB, 1)),
            (2u16, wire_stack_new(BLUE, INF, 1)),
        ])
        .expect_build("amphib-engage-blocks-bombard ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, INF, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, TRANS, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(2), BattleKind::Amphibious)]
    );

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &axis_engine::domain::api::convert::test::resolve_combat_kind(TerritoryId::new(2), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    assert_eq!(state.active_battle.as_ref().map(|b| b.territory.id), Some(TerritoryId::new(1)));
    // Concluded only after the sea battle ends (`end_battle`), not when it opens.
    assert!(!state.turn_history.has_combat_concluded(TerritoryId::new(1)));
    assert_ne!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::SelectBombardment
        }
    );
}

#[test]
fn rejects_disengage_with_no_attackers_present() {
    let mut rng = TestCombatRng::new();
    const SUB: u16 = 0;
    const DD: u16 = 1;
    let game_config = GameConfigBuilder::new("disengage-no-attackers")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_SUBMARINE, &UNIT_DESTROYER])
        .catalog_territories(vec![Territory::sea(), Territory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([(0u16, wire_stack_new(BLUE, SUB, 1)), (1u16, wire_stack_new(RED, DD, 1))])
        .expect_build("disengage-no-attackers ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_disengaged(Vec::new(), vec![0u16]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::DisengageNoAttackers {
            territory: TerritoryId::new(0)
        })
    );
}

#[test]
fn amphibious_disengage_with_ignored_subs_rejects_transport_only() {
    let mut rng = TestCombatRng::new();
    const INF: u16 = 0;
    const TRANS: u16 = 1;
    const SUB: u16 = 2;
    let game_config = GameConfigBuilder::new("amphib-disengage-needs-warship")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_SUBMARINE])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INF, 1)),
            (1u16, wire_stack_carrier(RED, TRANS, Vec::new())),
            (1u16, wire_stack_new(BLUE, SUB, 1)),
            (2u16, wire_stack_new(BLUE, INF, 1)),
        ])
        .expect_build("amphib-disengage-needs-warship ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_disengaged(
                vec![wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INF, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANS, Vec::new()),
                )],
                vec![1u16],
            ),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::NeedsCompanion(NeedsCompanion::LoneTransportDisengagingSub {
            sea: TerritoryId::new(1)
        }))
    );
}

#[test]
fn amphibious_disengage_with_ignored_subs_allows_own_sub_as_warship() {
    let mut rng = TestCombatRng::new();
    const INF: u16 = 0;
    const TRANS: u16 = 1;
    const SUB: u16 = 2;
    let game_config = GameConfigBuilder::new("amphib-disengage-own-sub-warship")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_SUBMARINE])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INF, 1)),
            (1u16, wire_stack_carrier(RED, TRANS, Vec::new())),
            (1u16, wire_stack_new(RED, SUB, 1)),
            (1u16, wire_stack_new(BLUE, SUB, 1)),
            (2u16, wire_stack_new(BLUE, INF, 1)),
        ])
        .expect_build("amphib-disengage-own-sub-warship ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_disengaged(
                vec![wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INF, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANS, Vec::new()),
                )],
                vec![1u16],
            ),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(2), BattleKind::Amphibious)]
    );
    assert!(!state.turn_history.has_combat_concluded(TerritoryId::new(1)));
}

#[test]
fn amphibious_disengage_transports_only_allows_without_warship() {
    let mut rng = TestCombatRng::new();
    const INF: u16 = 0;
    const TRANS: u16 = 1;
    let game_config = GameConfigBuilder::new("amphib-disengage-transports-only")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INF, 1)),
            (1u16, wire_stack_carrier(RED, TRANS, Vec::new())),
            (1u16, wire_stack_carrier(BLUE, TRANS, Vec::new())),
            (2u16, wire_stack_new(BLUE, INF, 1)),
        ])
        .expect_build("amphib-disengage-transports-only ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_disengaged(
                vec![wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INF, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANS, Vec::new()),
                )],
                vec![1u16],
            ),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(2), BattleKind::Amphibious)]
    );
    assert!(!state.turn_history.has_combat_concluded(TerritoryId::new(1)));
}

#[test]
fn amphibious_disengage_ally_warship_does_not_satisfy_gate() {
    let mut rng = TestCombatRng::new();
    const INF: u16 = 0;
    const TRANS: u16 = 1;
    const SUB: u16 = 2;
    const DD: u16 = 3;
    const GREEN: u16 = 2;
    let game_config = GameConfigBuilder::new("amphib-disengage-ally-warship")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([
            (PowerId::new(0), power_red(20)),
            (PowerId::new(1), power_blue(20)),
            (PowerId::new(2), Power::new(AXIS, 20)),
        ]))
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_SUBMARINE, &UNIT_DESTROYER])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INF, 1)),
            (1u16, wire_stack_carrier(RED, TRANS, Vec::new())),
            (1u16, wire_stack_new(GREEN, DD, 1)),
            (1u16, wire_stack_new(BLUE, SUB, 1)),
            (2u16, wire_stack_new(BLUE, INF, 1)),
        ])
        .expect_build("amphib-disengage-ally-warship ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_disengaged(
                vec![wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INF, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANS, Vec::new()),
                )],
                vec![1u16],
            ),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(
        err,
        NextPhaseError::MovementError(MovementError::NeedsCompanion(NeedsCompanion::LoneTransportDisengagingSub {
            sea: TerritoryId::new(1)
        }))
    );
}
