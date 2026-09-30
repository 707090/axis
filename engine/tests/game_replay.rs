//! A game's public record — wire history plus the roll log — must reproduce the game exactly,
//! without ever handing a client the secret master seed it was rolled from.

use axis_engine::domain::Game;
use axis_engine::domain::api::convert::test::{
    empty_combat_move, press, purchase_stack, resolve_combat, select_attacker_casualties, select_defender_casualties,
};
use axis_engine::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
use axis_engine::domain::api::openapi_gen;
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, TerritoryId, UnitId};
use axis_engine::domain::game::ReplayError;
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::ruleset::test::red_blue;
use axis_engine::domain::stack::BattleSide;
use axis_engine::domain::state::GameState;
use axis_engine::random::RollSeed;
use axis_engine::random::test::TestCombatRng;

const MASTER: [u8; 32] = [0x5c; 32];

/// Six infantry a side in HOME_A: big enough that round 1 cannot wipe either side out, so the
/// battle always reaches a press/retreat decision and then several more rounds.
fn pitched_battle_config() -> GameConfig {
    red_blue()
        .name("pitched-battle")
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 6)), (HOME_A, wire_stack_new(BLUE, INFANTRY, 6))])
        .expect_build("pitched battle ruleset")
}

fn infantry_left(state: &GameState<'_>, power: u16) -> u16 {
    state
        .board
        .stacks_in(TerritoryId::new(HOME_A))
        .iter()
        .filter(|s| s.power.id == PowerId::new(power) && s.unit.id == UnitId::new(INFANTRY))
        .map(|s| s.count)
        .sum()
}

/// Fight HOME_A to a finish, each side giving up as many infantry as it has left, and return the
/// wire actions that were played. Every roll comes from `game`'s own secret master seed.
fn fight_out_home_a(game: &mut Game<'_>) -> Vec<openapi_gen::PhaseAction> {
    let mut played = vec![purchase_stack(RED, INFANTRY, 0), empty_combat_move(), resolve_combat(TerritoryId::new(HOME_A))];
    for action in &played {
        game.play_wire(action.clone()).unwrap();
    }

    while game.state.active_battle.is_some() {
        let battle = game.state.active_battle.as_ref().unwrap();
        let action = match game.state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = battle.attacker_hits.total().min(infantry_left(&game.state, BLUE));
                select_defender_casualties(casualty_stacks(BLUE, hits))
            }
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: false,
                },
            } => {
                let hits = battle.defender_hits.total().min(infantry_left(&game.state, RED));
                select_attacker_casualties(casualty_stacks(RED, hits))
            }
            TurnPhase::Combat {
                step: CombatStep::AttackerDecision,
            } => press(),
            other => panic!("unexpected battle phase {other:?}"),
        };
        game.play_wire(action.clone()).unwrap();
        played.push(action);
    }
    played
}

fn casualty_stacks(power: u16, hits: u16) -> openapi_gen::UnitStacks {
    if hits == 0 {
        Vec::new()
    } else {
        unit_stacks_single(wire_stack_new(power, INFANTRY, hits))
    }
}

#[test]
fn a_fought_battle_replays_from_its_public_record_alone() {
    let game_config = pitched_battle_config();
    let mut live = Game::secure(&game_config, MASTER);
    fight_out_home_a(&mut live);
    assert!(live.roll_log.len() > 1, "a multi-round battle mints a batch seed per roll batch");

    let rebuilt = Game::replay_from_log(&game_config, live.history.clone(), live.roll_log.clone()).unwrap();

    assert_eq!(rebuilt.state, live.state, "replayed dice land exactly where the live dice landed");
    assert_eq!(rebuilt.roll_log, live.roll_log);
    assert_eq!(rebuilt.history.len(), live.history.len());
}

/// The whole point of minting a sub-seed per roll batch: at a press/retreat prompt the attacker
/// holds every seed rolled so far and none of the seed that decides the next round.
#[test]
fn a_press_prompt_publishes_no_seed_for_the_round_it_is_deciding() {
    let game_config = pitched_battle_config();
    let mut rng = TestCombatRng::new();
    rng.constant(MISS);
    let mut game = Game::with_rng(&game_config, rng.into());
    for action in [purchase_stack(RED, INFANTRY, 0), empty_combat_move(), resolve_combat(TerritoryId::new(HOME_A))] {
        game.play_wire(action).unwrap();
    }

    // Clear round 1's casualties without ending the battle, to reach the decision.
    while game.state.phase
        != (TurnPhase::Combat {
            step: CombatStep::AttackerDecision,
        })
    {
        let battle = game.state.active_battle.as_ref().expect("battle still running");
        let action = match game.state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = battle.attacker_hits.total().min(infantry_left(&game.state, BLUE));
                select_defender_casualties(casualty_stacks(BLUE, hits))
            }
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: false,
                },
            } => {
                let hits = battle.defender_hits.total().min(infantry_left(&game.state, RED));
                select_attacker_casualties(casualty_stacks(RED, hits))
            }
            other => panic!("expected to reach the press/retreat decision, got {other:?}"),
        };
        game.play_wire(action).unwrap();
    }

    let published = game.roll_log.clone();
    assert_eq!(
        game.state.active_battle.as_ref().unwrap().roll_seed,
        published.last().copied(),
        "the battle advertises the batch it already rolled, not a future one"
    );

    game.play_wire(press()).unwrap();
    let after_press = &game.roll_log;
    assert_eq!(
        &after_press[..published.len()],
        &published[..],
        "pressing appends to the log rather than rewriting it"
    );
    assert!(
        after_press.len() > published.len(),
        "round 2's seed only exists once the attacker committed to pressing"
    );
}

#[test]
fn replay_reports_a_roll_log_too_short_for_its_history() {
    let game_config = pitched_battle_config();
    let mut live = Game::secure(&game_config, MASTER);
    fight_out_home_a(&mut live);

    let mut truncated = live.roll_log.clone();
    let dropped = truncated.pop().expect("battle logged at least one batch");
    assert_ne!(dropped, RollSeed([0; 32]));

    let err = Game::replay_from_log(&game_config, live.history.clone(), truncated).unwrap_err();
    assert_eq!(err, ReplayError::RollLogExhausted { missing: 1 });
}
