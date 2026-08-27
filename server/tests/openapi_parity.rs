//! OpenAPI ↔ engine wire conversion checks.

use axis::api_convert::{
    game_state_to_openapi, phase_action_from_engine, phase_action_to_engine,
};
use axis::{
    AttackOrderIds, MobilizationActionIds, PhaseActionIds, PurchaseActionIds, TerritoryId,
    UnitMovementIds, UnitStackIds, UnitStacksIds,
};
use axis::{GameStateIds, PowerId, TurnPhase, UnitId};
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
    let state = GameStateIds {
        control: vec![Some(PowerId::new(0)), None, Some(PowerId::new(2))],
        stacks: Default::default(),
        ipc: vec![10, 20],
        current_power: PowerId::new(0),
        phase: TurnPhase::Purchase,
        pending_purchases: UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 3)),
        rng_seed: 42,
        active_battle: None,
        pending_battles: vec![],
    };
    let openapi = game_state_to_openapi(&state).unwrap();
    assert_eq!(openapi.current_power, 0);
    assert_eq!(openapi.rng_seed, 42u64);
    assert_eq!(openapi.control, vec![Some(0), None, Some(2)]);
    assert_eq!(openapi.pending_purchases.len(), 1);
    assert!(openapi.active_battle.is_none());
    assert!(openapi.stacks.additional_properties.is_empty());
}
