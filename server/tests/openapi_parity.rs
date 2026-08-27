//! OpenAPI ↔ engine wire conversion checks.

use axis::api_convert::{
    game_state_to_openapi, phase_action_from_engine, phase_action_to_engine,
};
use axis::{
    AttackOrderIds, GameState, MobilizationActionIds, PhaseActionIds, PurchaseActionIds, Ruleset,
    TerritoryId, TurnPhase, UnitId, UnitMovementIds, UnitStackIds, UnitStacksIds,
};
use std::collections::BTreeMap;

#[test]
fn purchase_action_round_trips_explicitly() {
    let engine = PhaseActionIds::Purchase(PurchaseActionIds::new(UnitStacksIds::from_vec(vec![
        UnitStackIds::new(0u16, 0u16, 2),
        UnitStackIds::new(0u16, 3u16, 1),
    ])));
    let openapi = phase_action_from_engine(&engine);
    let back = phase_action_to_engine(&openapi).unwrap();
    assert_eq!(back, engine);
}

#[test]
fn combat_and_decision_actions_round_trip_explicitly() {
    let cases = [
        PhaseActionIds::ResolveCombat {
            territory: TerritoryId::new(12),
        },
        PhaseActionIds::SelectAaaCasualties {
            stacks: UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 2)),
        },
        PhaseActionIds::AttackerCombatDecision {
            casualties: UnitStacksIds::new(),
            order: AttackOrderIds::Press,
        },
        PhaseActionIds::AttackerCombatDecision {
            casualties: UnitStacksIds::new(),
            order: AttackOrderIds::Retreat {
                territory: TerritoryId::new(4),
            },
        },
        PhaseActionIds::CombatMove(UnitMovementIds::default()),
        PhaseActionIds::Mobilization(MobilizationActionIds::new(BTreeMap::from([(
            TerritoryId::new(135),
            UnitStacksIds::single(UnitStackIds::new(0u16, UnitId::new(0), 2)),
        )]))),
    ];
    for engine in cases {
        let openapi = phase_action_from_engine(&engine);
        let back = phase_action_to_engine(&openapi).unwrap();
        assert_eq!(back, engine);
    }
}

#[test]
fn game_state_with_null_control_converts_to_openapi() {
    let ruleset = Ruleset::example_tiny();
    let mut state = GameState::from_ruleset_with_seed(&ruleset, 42);
    state.control = vec![
        Some(&ruleset.powers[0]),
        None,
        Some(&ruleset.powers[1]),
    ];
    state.phase = TurnPhase::Purchase;
    state.pending_purchases = ruleset
        .resolve_stacks(&UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 3)))
        .unwrap();

    let openapi = game_state_to_openapi(&ruleset, &state).unwrap();
    assert_eq!(openapi.current_power, 0);
    assert_eq!(openapi.rng_seed, 42u64);
    assert_eq!(openapi.control, vec![Some(0), None, Some(1)]);
    assert_eq!(openapi.pending_purchases.len(), 1);
    assert!(openapi.active_battle.is_none());
}
