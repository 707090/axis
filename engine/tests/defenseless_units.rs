//! Mid-battle conclusion once the only remaining defenders have 0 defense (AAA-only land
//! defense, defenseless transports) at each of `destroy_defenseless_units`'s three checkpoints:
//! after AAA opening fire, after first-strike casualties, and at the end-of-round decision point.

use axis_engine::domain::api::convert::test::{
    combat_move, resolve_combat, resolve_combat_kind, select_attacker_submerge, select_defender_casualty, wire_move_new, wire_stack_new,
};
use axis_engine::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitDomain};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{TerritoryId, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::rules::test::GameConfigBuilder;
use axis_engine::domain::stack::BattleSide;
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestGameRng;

const AAA: u16 = 2;

/// Checkpoint 1 (`begin_combat_round`, right after AAA's opening fire): a mixed land+air attacker
/// against an AAA-only defense destroys the AAA unconditionally and captures the territory,
/// without ever opening a real combat round — per the rulebook, AAA's destruction here doesn't
/// depend on whether its opening fire actually hit any attacking air.
#[test]
fn mixed_land_air_vs_aaa_only_auto_destroys() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("defenseless-mixed-aaa")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_FIGHTER, &UNIT_AAA])
        .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([
            (HOME_A, wire_stack_new(RED, INFANTRY, 1)),
            (HOME_A, wire_stack_new(RED, FIGHTER, 1)),
            (HOME_B, wire_stack_new(BLUE, AAA, 1)),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![
                wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1)),
                wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, FIGHTER, 1)),
            ]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::CombatSelectBattle,
        "mixed attacker is not pre-battle trivial; requires an explicit ResolveCombat"
    );

    rng.constant(MISS); // AAA opening fire misses every die (hits only on "1")
    state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::Regular), &mut rng).unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::NoncombatMove,
        "AAA-only defense must conclude immediately, not open a round or offer a retreat"
    );
    assert!(
        !state.board.stacks_in(TerritoryId::new(HOME_B)).iter().any(|s| s.unit == UnitId::new(AAA)),
        "AAA is destroyed unconditionally once the attacker includes land, regardless of its own opening-fire result"
    );
    assert_eq!(state.owner(TerritoryId::new(HOME_B)).map(|p| p.id.get()), Some(RED));
}

const DESTROYER: u16 = 0;
const TRANSPORT: u16 = 1;
const SEA: u16 = 0;

/// Checkpoint 3 (`enter_attacker_order_or_end`, the round-boundary check): a destroyer attacking a
/// destroyer+transport, with round 1 reducing the defender to transport-only, must conclude right
/// there — the "Defenseless Transports" rule's mid-combat half, which previously required an
/// explicit (redundant) Press before the transport was ever destroyed.
#[test]
fn destroyer_vs_destroyer_and_transport_auto_concludes_after_round_1() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("defenseless-sea-transport")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_DESTROYER, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::sea()])
        .stacks([
            (SEA, wire_stack_new(RED, DESTROYER, 1)),
            (SEA, wire_stack_new(BLUE, DESTROYER, 1)),
            (SEA, wire_stack_new(BLUE, TRANSPORT, 1)),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;

    rng.force_rolls_cycling([HIT, MISS]); // attacking destroyer hits, defending destroyer misses
    state.play_wire(&rules, &resolve_combat(TerritoryId::new(SEA)), &mut rng).unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        }
    );

    // Transport-before-warship casualty ordering already forces the destroyer to be chosen here.
    state.play_wire(&rules, &select_defender_casualty(BLUE, DESTROYER, 1), &mut rng).unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::NoncombatMove,
        "defender reduced to transport-only must conclude at the round boundary, not offer AttackerDecision"
    );
    assert!(
        !state.board.stacks_in(TerritoryId::new(SEA)).iter().any(|s| s.unit == UnitId::new(TRANSPORT)),
        "defenseless transport is destroyed"
    );
    assert!(
        state.board.stacks_in(TerritoryId::new(SEA)).iter().any(|s| s.unit == UnitId::new(DESTROYER) && s.power.get() == RED),
        "attacker survives"
    );
}

const SUB: u16 = 0;
const CRUISER: u16 = 1;
const SUB_TRANSPORT: u16 = 2;
const SUB_SEA: u16 = 0;

/// Checkpoint 2 (`execute_general_combat`, entered right after first-strike casualties resolve): a
/// submarine's first-strike hit that kills the only warship present leaves nothing but a
/// defenseless transport — the battle must conclude there, without ever opening a general-combat
/// round.
#[test]
fn submarine_first_strike_kills_only_warship_then_auto_sinks_transport() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("defenseless-firststrike")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units(vec![
            UNIT_SUBMARINE.clone(),
            Unit::new(UnitDomain::Sea, CombatStats::new(3, 3, 2, 12), HitConstraint::Any, []),
            UNIT_TRANSPORT.clone(),
        ])
        .catalog_territories(vec![Territory::sea()])
        .stacks([
            (SUB_SEA, wire_stack_new(RED, SUB, 1)),
            (SUB_SEA, wire_stack_new(BLUE, CRUISER, 1)),
            (SUB_SEA, wire_stack_new(BLUE, SUB_TRANSPORT, 1)),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;

    rng.constant(HIT); // sub's first-strike attack hits
    state.play_wire(&rules, &resolve_combat(TerritoryId::new(SUB_SEA)), &mut rng).unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Submerge {
                battleside: BattleSide::Attacker,
            },
        }
    );
    state.play_wire(&rules, &select_attacker_submerge(TerritoryId::new(SUB_SEA), Vec::new()), &mut rng).unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: true,
            },
        }
    );

    // Only the cruiser can meaningfully be chosen; the transport has nothing to lose to first strike either way.
    state.play_wire(&rules, &select_defender_casualty(BLUE, CRUISER, 1), &mut rng).unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::NoncombatMove,
        "defender reduced to a defenseless transport by first strike must conclude before general combat opens"
    );
    assert!(
        !state.board.stacks_in(TerritoryId::new(SUB_SEA)).iter().any(|s| s.unit == UnitId::new(SUB_TRANSPORT)),
        "defenseless transport is destroyed"
    );
    assert!(
        state.board.stacks_in(TerritoryId::new(SUB_SEA)).iter().any(|s| s.unit == UnitId::new(SUB) && s.power.get() == RED),
        "attacker's submarine survives"
    );
}
