//! OpenAPI ↔ engine wire conversion checks.

use axis::api_convert::{game_state_to_openapi, phase_action_to_engine};
use axis::openapi_gen;
use axis::{
    AttackOrderIds, MobilizationActionIds, PhaseActionIds, PurchaseActionIds, TerritoryId,
    UnitMovementIds, UnitStackIds, UnitStacksIds,
};
use axis::{GameStateIds, PowerId, TurnPhase, UnitId};

#[test]
fn purchase_action_converts_from_openapi_types() {
    let engine = PhaseActionIds::Purchase(PurchaseActionIds::new(vec![
        (UnitId::new(0), 2),
        (UnitId::new(3), 1),
    ]));
    // Build the generated type from shared JSON wire shape, then convert explicitly.
    let openapi: openapi_gen::PhaseAction =
        serde_json::from_value(serde_json::to_value(&engine).unwrap()).unwrap();
    let back = phase_action_to_engine(&openapi).unwrap();
    assert_eq!(back, engine);
}

#[test]
fn combat_and_decision_actions_convert_from_openapi_types() {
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
        PhaseActionIds::Mobilization(MobilizationActionIds::new(vec![(
            UnitId::new(0),
            TerritoryId::new(135),
            2,
        )])),
    ];
    for engine in cases {
        let openapi: openapi_gen::PhaseAction =
            serde_json::from_value(serde_json::to_value(&engine).unwrap()).unwrap();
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
        pending_purchases: vec![(UnitId::new(1), 3)],
        rng_seed: 42,
        active_battle: None,
        pending_battles: vec![],
    };
    let openapi = game_state_to_openapi(&state).unwrap();
    assert_eq!(openapi.current_power, 0);
    assert_eq!(openapi.rng_seed, 42);
    assert_eq!(openapi.control, vec![Some(0), None, Some(2)]);
    assert_eq!(openapi.pending_purchases, vec![vec![1, 3]]);
    assert!(openapi.active_battle.is_none());
    assert!(openapi.stacks.additional_properties.is_empty());
}
