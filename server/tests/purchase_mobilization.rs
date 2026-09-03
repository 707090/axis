use std::collections::BTreeMap;

use axis::action::{MobilizationAction, TurnPhase};
use axis::domain::api::convert::{unit_stacks_single, wire_stack_new};
use axis::domain::catalog::{PowerId, StructureId, TerritoryId, UnitId};
use axis::domain::loaded::LoadedRuleset;
use axis::domain::purchases::{Purchases, StructureOrder, StructureOrders};
use axis::domain::stack::{PlacedUnitStacks, UnitStacks};
use axis::domain::state::GameState;
use axis::domain::structure::{PlacedStructures, StructurePlacement};
use axis::test_support::ids::*;
use axis::test_support::{empty_combat_move, empty_noncombat_move, mobilization, purchase_stack};

#[test]
fn full_turn_purchase_skip_moves_mobilize() {
    let loaded = LoadedRuleset::example_tiny();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);

    state.play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 1)).unwrap();
    state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
    state
        .play_wire(
            catalogs,
            ruleset,
            &mobilization(BTreeMap::from([(
                TerritoryId::new(EASTLAND),
                unit_stacks_single(wire_stack_new(RED, INFANTRY, 1)),
            )])),
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::Purchase);
    assert_eq!(state.current_power().id, PowerId::new(BLUE));
    assert!(state.pending_purchases.is_empty());
    // 20 - 3 purchase + 3 Eastland income
    assert_eq!(state.ipc_of(catalogs.power_at(PowerId::new(RED))), 20);

    let east = state.stacks_in(TerritoryId::new(EASTLAND));
    let infantry = east.iter().find(|s| s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(INFANTRY)).expect("red infantry on eastland");
    assert_eq!(infantry.count, 4);
}

#[test]
fn purchase_structure_and_mobilize_on_eligible_territory() {
    let loaded = LoadedRuleset::example_tiny();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    let ic = catalogs.structure_at(StructureId::new(0));
    let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
    state.structures = PlacedStructures::new();

    let purchase = axis::action::PurchaseAction::new(Purchases {
        units: UnitStacks::new(),
        structures: StructureOrders::from_vec(vec![StructureOrder { structure: ic, count: 1 }]),
        repairs: Default::default(),
    });
    axis::action::purchase::apply(&mut state, purchase).unwrap();
    assert_eq!(state.ipc_of(state.current_power()), 5);

    state.phase = TurnPhase::Mobilization;
    let action = MobilizationAction::new(
        PlacedUnitStacks::new(),
        BTreeMap::from([(eastland, StructurePlacement { structure: ic, damage: 0 })]),
    );
    axis::action::mobilization::apply(&mut state, &loaded.ruleset.board, action).unwrap();
    assert!(state.pending_purchases.is_empty());
    let placement = state.structure_at(eastland.id).expect("IC placed");
    assert_eq!(placement.structure, ic);
}
