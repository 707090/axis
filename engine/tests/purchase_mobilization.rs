use std::collections::BTreeMap;

use axis_engine::action::MobilizationAction;
use axis_engine::domain::api::convert::test::{empty_combat_move, empty_noncombat_move, mobilization_on, purchase_stack};
use axis_engine::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, StructureId, TerritoryId, UnitId};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::purchases::{Purchases, StructureOrder, StructureOrders};
use axis_engine::domain::stack::UnitStacks;
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::{PlacedStructures, StructureStack};
use axis_engine::random::test::TestGameRng;

#[test]
fn full_turn_purchase_skip_moves_mobilize() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &purchase_stack(RED, INFANTRY, 1),
            &mut rng,
        )
        .unwrap();
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &mobilization_on(TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 1))),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::Purchase);
    assert_eq!(state.current_power().id, PowerId::new(BLUE));
    assert!(state.pending_purchases.is_empty());
    // 20 - 3 purchase + 3 Eastland income
    assert_eq!(state.ipc_of(*catalogs.expect_power(PowerId::new(RED))), 20);

    let east = state.board.stacks_in(TerritoryId::new(EASTLAND));
    let infantry = east.iter().find(|s| s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(INFANTRY)).expect("red infantry on eastland");
    assert_eq!(infantry.count, 4);
}

#[test]
fn purchase_structure_and_mobilize_on_eligible_territory() {
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let ic = catalogs.expect_structure(StructureId::new(0)).clone();
    let eastland = catalogs.expect_territory(TerritoryId::new(EASTLAND)).clone();
    state.structures = PlacedStructures::new();

    let purchase = axis_engine::action::PurchaseAction::new(Purchases {
        units: UnitStacks::new(),
        structures: StructureOrders::from_vec(vec![StructureOrder {
            structure: ic.clone(),
            count: 1,
        }]),
        repairs: Default::default(),
    });
    axis_engine::action::purchase::apply(&mut state, &ruleset.board, purchase).unwrap();
    assert_eq!(state.ipc_of(state.current_power()), 5);

    state.phase = TurnPhase::Mobilization;
    let action = MobilizationAction::new(
        BTreeMap::new(),
        BTreeMap::from([(
            eastland.id,
            StructureStack {
                structure: ic.clone(),
                damage: 0,
            },
        )]),
    );
    axis_engine::action::mobilization::apply(&mut state, &game_config.ruleset().board, action).unwrap();
    assert!(state.pending_purchases.is_empty());
    let placement = state.structure_at(eastland.id).expect("IC placed");
    assert_eq!(placement.structure, ic);
}
