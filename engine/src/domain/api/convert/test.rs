//! Helpers for building OpenAPI [`PhaseAction`](crate::domain::api::openapi_gen::PhaseAction) values from wire stack/move models.

use std::collections::BTreeMap;

use super::{WireMobilizationPlacements, wire_stack_count};
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
use crate::domain::combat::BattleKind;
use crate::domain::rules::Rules;
use crate::domain::stack::{BoardLayer, UnitMove};

pub use wire_stack_new as wire_stack;

pub fn wire_stack_new(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack {
        power: power.into().0,
        unit: unit.into().0,
        count,
        moved: None,
        abilities: Box::new(openapi_gen::AbilityState::default()),
    }
}

pub fn wire_stack_carrier(power: impl Into<PowerId>, unit: impl Into<UnitId>, cargo: openapi_gen::UnitStacks) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack {
        power: power.into().0,
        unit: unit.into().0,
        count: 1,
        moved: None,
        abilities: Box::new(openapi_gen::AbilityState {
            cargo: Some(Box::new(cargo)),
            fuel: None,
            sustain_damage: None,
            bombarded: None,
        }),
    }
}

pub fn wire_stack_aircraft(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16, fuel: u16) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack {
        power: power.into().0,
        unit: unit.into().0,
        count,
        moved: None,
        abilities: Box::new(openapi_gen::AbilityState {
            cargo: None,
            fuel: Some(i64::from(fuel)),
            sustain_damage: None,
            bombarded: None,
        }),
    }
}

/// Build wire-format stacks, dropping zero-count entries.
pub fn unit_stacks_from_wire(stacks: impl IntoIterator<Item = openapi_gen::UnitStack>) -> openapi_gen::UnitStacks {
    stacks.into_iter().filter(|stack| wire_stack_count(stack) > 0).map(|stack| Box::new(stack)).collect()
}

/// Single non-zero stack as wire-format stacks.
pub fn unit_stacks_single(stack: openapi_gen::UnitStack) -> openapi_gen::UnitStacks {
    unit_stacks_from_wire([stack])
}

pub fn wire_travel(territory: impl Into<TerritoryId>) -> openapi_gen::MoveAction {
    openapi_gen::MoveAction::MoveActionTravel(openapi_gen::MoveActionTravel { territory: territory.into().0 })
}

pub fn wire_load(territory: impl Into<TerritoryId>, cargo: openapi_gen::UnitStack) -> openapi_gen::MoveAction {
    openapi_gen::MoveAction::MoveActionLoad(openapi_gen::MoveActionLoad {
        territory: territory.into().0,
        cargo: Box::new(cargo),
    })
}

pub fn wire_unload(territory: impl Into<TerritoryId>) -> openapi_gen::MoveAction {
    openapi_gen::MoveAction::MoveActionUnload(openapi_gen::MoveActionUnload { territory: territory.into().0 })
}

pub fn wire_travel_path(
    origin: impl Into<TerritoryId>,
    destinations: impl IntoIterator<Item = impl Into<TerritoryId>>,
    stack: openapi_gen::UnitStack,
) -> openapi_gen::UnitMove {
    wire_move_with_actions(origin, destinations.into_iter().map(|t| wire_travel(t)), stack)
}

/// Build a move: first territory id is `origin`, remaining ids are consecutive `Travel` steps.
pub fn wire_move_new(territories: impl IntoIterator<Item = impl Into<TerritoryId>>, stack: openapi_gen::UnitStack) -> openapi_gen::UnitMove {
    let mut iter = territories.into_iter().map(Into::into);
    let origin = iter.next().expect("unit move requires at least an origin territory");
    wire_travel_path(origin, iter, stack)
}

pub fn wire_move_with_actions(
    origin: impl Into<TerritoryId>,
    path: impl IntoIterator<Item = openapi_gen::MoveAction>,
    stack: openapi_gen::UnitStack,
) -> openapi_gen::UnitMove {
    openapi_gen::UnitMove {
        origin: origin.into().0,
        path: path.into_iter().collect(),
        stack: Box::new(stack),
        destination_layer: None,
    }
}

/// Build a domain [`UnitMove`] for test fixtures that need to seed `TurnHistory::combat_unloads`
/// directly (bypassing a real Combat Move commit): an abbreviated single-step `Unload` tail move
/// resting at `sea` with `carrier` (its cargo hold already loaded) unloading into `land`.
pub fn unload_tail_move(rules: &Rules, sea: impl Into<TerritoryId>, land: impl Into<TerritoryId>, carrier: openapi_gen::UnitStack) -> UnitMove {
    let wire = wire_move_with_actions(sea, [wire_unload(land)], carrier);
    super::unit_move_from_openapi(rules, &wire).expect("valid tail unload move")
}

pub fn wire_move_sbr(territories: impl IntoIterator<Item = impl Into<TerritoryId>>, stack: openapi_gen::UnitStack) -> openapi_gen::UnitMove {
    let mut mv = wire_move_new(territories, stack);
    mv.destination_layer = Some(openapi_gen::BoardLayer::StructureAirspace);
    mv
}

/// Same-territory layer transfer (empty path) for submerge / interceptor commit.
pub fn wire_move_in_place(origin: impl Into<TerritoryId>, stack: openapi_gen::UnitStack, destination_layer: openapi_gen::BoardLayer) -> openapi_gen::UnitMove {
    openapi_gen::UnitMove {
        origin: origin.into().0,
        path: Vec::new(),
        stack: Box::new(stack),
        destination_layer: Some(destination_layer),
    }
}

pub fn empty_purchases() -> openapi_gen::Purchases {
    openapi_gen::Purchases {
        units: Box::new(Vec::new()),
        structures: Vec::new(),
        repairs: openapi_gen::StructureRepairs {
            additional_properties: BTreeMap::new(),
        },
    }
}

pub fn purchases_from_units(orders: openapi_gen::UnitStacks) -> openapi_gen::Purchases {
    openapi_gen::Purchases {
        units: Box::new(orders),
        structures: Vec::new(),
        repairs: openapi_gen::StructureRepairs {
            additional_properties: BTreeMap::new(),
        },
    }
}

pub fn phase_action_purchase(orders: openapi_gen::Purchases) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionPurchase(openapi_gen::PhaseActionPurchase { orders })
}

pub fn phase_action_combat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_combat_move_disengaged(moves, Vec::new())
}

pub fn phase_action_combat_move_disengaged(moves: Vec<openapi_gen::UnitMove>, disengaged_territories: Vec<u16>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionCombatMove(openapi_gen::PhaseActionCombatMove { moves, disengaged_territories })
}

pub fn phase_action_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionMove(openapi_gen::PhaseActionMove { moves })
}

pub fn phase_action_noncombat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_move(moves)
}

pub fn phase_action_stranded_aircraft_landing(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_move(moves)
}

pub fn phase_action_resolve_combat(territory: TerritoryId, kind: BattleKind) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResolveCombat(openapi_gen::PhaseActionResolveCombat {
        resolve_combat: openapi_gen::ResolveCombatTarget {
            territory: territory.get(),
            kind: kind.into(),
        },
    })
}

pub fn phase_action_select_bombardment(selections: Vec<openapi_gen::BombardSelection>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectBombardment(openapi_gen::PhaseActionSelectBombardment {
        select_bombardment: selections,
    })
}

/// Wrap `stacks` under a single board-layer key for casualty wire payloads.
pub fn layered_unit_stacks_on(layer: impl IntoBoardLayerKey, stacks: openapi_gen::UnitStacks) -> openapi_gen::LayeredUnitStacks {
    let mut additional_properties = BTreeMap::new();
    if !stacks.is_empty() {
        additional_properties.insert(layer.into_board_layer_key(), Box::new(stacks));
    }
    openapi_gen::LayeredUnitStacks { additional_properties }
}

pub trait IntoBoardLayerKey {
    fn into_board_layer_key(self) -> String;
}

impl IntoBoardLayerKey for BoardLayer {
    fn into_board_layer_key(self) -> String {
        self.as_str().to_string()
    }
}

impl IntoBoardLayerKey for &str {
    fn into_board_layer_key(self) -> String {
        self.to_string()
    }
}

impl IntoBoardLayerKey for String {
    fn into_board_layer_key(self) -> String {
        self
    }
}

pub fn phase_action_select_stacks(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectStacks(openapi_gen::PhaseActionSelectStacks { select_stacks: stacks })
}

pub fn phase_action_select_bombard_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_stacks(stacks)
}

pub fn phase_action_select_aaa_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_stacks(stacks)
}

pub fn phase_action_select_defender_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_stacks(stacks)
}

pub fn phase_action_select_attacker_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_stacks(stacks)
}

pub fn phase_action_select_strategic_bombing_defender_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_stacks(stacks)
}

pub fn phase_action_select_strategic_bombing_attacker_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_stacks(stacks)
}

pub fn phase_action_select_strategic_bombing_aaa_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_stacks(stacks)
}

pub fn phase_action_attacker_press() -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(openapi_gen::PhaseActionAttackerCombatDecision {
        order: openapi_gen::AttackOrder::AttackOrderPress(openapi_gen::AttackOrderPress {}),
    })
}

pub fn phase_action_attacker_retreat(territory: Option<TerritoryId>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(openapi_gen::PhaseActionAttackerCombatDecision {
        order: openapi_gen::AttackOrder::AttackOrderRetreat(openapi_gen::AttackOrderRetreat {
            territory: territory.map(|id| id.get()),
        }),
    })
}

pub fn phase_action_mobilization(
    placements: WireMobilizationPlacements,
    structure_placements: BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionMobilization(openapi_gen::PhaseActionMobilization {
        placements: super::mobilization_placements_to_openapi(&placements),
        structure_placements: super::mobilization_structure_placements_to_openapi(&structure_placements),
    })
}

pub fn purchase(orders: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_purchase(purchases_from_units(orders))
}

pub fn purchase_orders(orders: openapi_gen::Purchases) -> openapi_gen::PhaseAction {
    phase_action_purchase(orders)
}

pub fn purchase_stacks(stacks: impl IntoIterator<Item = openapi_gen::UnitStack>) -> openapi_gen::PhaseAction {
    purchase(unit_stacks_from_wire(stacks))
}

pub fn purchase_stack(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    purchase(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn combat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_combat_move(moves)
}

pub fn combat_move_disengaged(
    moves: Vec<openapi_gen::UnitMove>,
    disengaged_territories: impl IntoIterator<Item = impl Into<TerritoryId>>,
) -> openapi_gen::PhaseAction {
    phase_action_combat_move_disengaged(moves, disengaged_territories.into_iter().map(|t| t.into().0).collect())
}

pub fn combat_move_with_sbr(moves: Vec<openapi_gen::UnitMove>, strategic_bombing_moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    let mut all = moves;
    for mut sbr in strategic_bombing_moves {
        if sbr.destination_layer.is_none() {
            sbr.destination_layer = Some(openapi_gen::BoardLayer::StructureAirspace);
        }
        all.push(sbr);
    }
    phase_action_combat_move(all)
}

pub fn commit_interceptors(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_move(moves)
}

pub fn commit_interceptors_empty() -> openapi_gen::PhaseAction {
    phase_action_move(Vec::new())
}

pub fn commit_interceptor_at(territory: impl Into<TerritoryId>, stack: openapi_gen::UnitStack) -> openapi_gen::PhaseAction {
    phase_action_move(vec![wire_move_in_place(territory, stack, openapi_gen::BoardLayer::StructureAirspace)])
}

pub fn select_sbr_defender_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_defender_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_defender_casualty_on(layer: BoardLayer, power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    select_sbr_defender_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_sbr_attacker_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_attacker_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_attacker_casualty_on(layer: BoardLayer, power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    select_sbr_attacker_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_sbr_aaa_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_aaa_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_aaa_casualty_on(layer: BoardLayer, power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    select_sbr_aaa_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn noncombat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_noncombat_move(moves)
}

pub fn stranded_aircraft_landing(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_stranded_aircraft_landing(moves)
}

pub fn empty_stranded_aircraft_landing() -> openapi_gen::PhaseAction {
    stranded_aircraft_landing(Vec::new())
}

pub fn resolve_combat(territory: impl Into<TerritoryId>) -> openapi_gen::PhaseAction {
    phase_action_resolve_combat(territory.into(), BattleKind::Regular)
}

pub fn resolve_combat_kind(territory: impl Into<TerritoryId>, kind: BattleKind) -> openapi_gen::PhaseAction {
    phase_action_resolve_combat(territory.into(), kind)
}

pub fn select_rocket_target(target: Option<impl Into<TerritoryId>>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectRocketTarget(openapi_gen::PhaseActionSelectRocketTarget {
        select_rocket_target: openapi_gen::PhaseActionSelectRocketTargetSelectRocketTarget {
            target: target.map(|t| t.into().get()),
        },
    })
}

pub fn decline_rocket_target() -> openapi_gen::PhaseAction {
    select_rocket_target(None::<TerritoryId>)
}

pub fn select_bombardment(selections: Vec<openapi_gen::BombardSelection>) -> openapi_gen::PhaseAction {
    phase_action_select_bombardment(selections)
}

pub fn bombard_selection(sea: impl Into<TerritoryId>, land: impl Into<TerritoryId>, stack: openapi_gen::UnitStack) -> openapi_gen::BombardSelection {
    openapi_gen::BombardSelection {
        sea: sea.into().0,
        land: land.into().0,
        stack: Box::new(stack),
    }
}

pub fn select_aaa_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_aaa_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_aaa_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_aaa_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_aaa_casualty(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    select_aaa_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_aaa_casualty_on(layer: BoardLayer, power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    select_aaa_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_attacker_submerge(territory: impl Into<TerritoryId>, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    let territory = territory.into();
    let moves = stacks.into_iter().map(|stack| wire_move_in_place(territory, *stack, openapi_gen::BoardLayer::Retreated)).collect();
    phase_action_move(moves)
}

pub fn select_attacker_submerge_stack(
    territory: impl Into<TerritoryId>,
    power: impl Into<PowerId>,
    unit: impl Into<UnitId>,
    count: u16,
) -> openapi_gen::PhaseAction {
    select_attacker_submerge(territory, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_defender_submerge(territory: impl Into<TerritoryId>, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    select_attacker_submerge(territory, stacks)
}

pub fn select_defender_submerge_stack(
    territory: impl Into<TerritoryId>,
    power: impl Into<PowerId>,
    unit: impl Into<UnitId>,
    count: u16,
) -> openapi_gen::PhaseAction {
    select_defender_submerge(territory, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_defender_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_defender_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_defender_casualty(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    select_defender_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_bombard_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_bombard_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_bombard_casualty(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    select_bombard_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_attacker_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_attacker_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_attacker_casualty(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::PhaseAction {
    select_attacker_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn press() -> openapi_gen::PhaseAction {
    phase_action_attacker_press()
}

pub fn retreat(territory: impl Into<TerritoryId>) -> openapi_gen::PhaseAction {
    phase_action_attacker_retreat(Some(territory.into()))
}

pub fn retreat_in_place() -> openapi_gen::PhaseAction {
    phase_action_attacker_retreat(None)
}

pub fn mobilization(placements: WireMobilizationPlacements) -> openapi_gen::PhaseAction {
    phase_action_mobilization(placements, BTreeMap::new())
}

/// Place `stacks` on `territory` from the industrial complex in that same territory.
pub fn mobilization_on(territory: impl Into<TerritoryId>, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    let territory = territory.into();
    mobilization_from(territory, territory, stacks)
}

/// Place `stacks` at `destination` produced by the industrial complex in `factory`.
pub fn mobilization_from(factory: impl Into<TerritoryId>, destination: impl Into<TerritoryId>, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    mobilization(BTreeMap::from([(factory.into(), BTreeMap::from([(destination.into(), stacks)]))]))
}

pub fn mobilization_with_structures(
    placements: WireMobilizationPlacements,
    structure_placements: BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
) -> openapi_gen::PhaseAction {
    phase_action_mobilization(placements, structure_placements)
}

pub fn empty_purchase() -> openapi_gen::PhaseAction {
    phase_action_purchase(empty_purchases())
}

pub fn research_buy(dice_count: u16) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResearchBuy(openapi_gen::PhaseActionResearchBuy { dice_count })
}

pub fn research_select_chart(chart: u16) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResearchSelectChart(openapi_gen::PhaseActionResearchSelectChart { chart })
}

pub fn resign() -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResign(openapi_gen::PhaseActionResign {})
}

pub fn empty_combat_move() -> openapi_gen::PhaseAction {
    combat_move(Vec::new())
}

pub fn empty_noncombat_move() -> openapi_gen::PhaseAction {
    noncombat_move(Vec::new())
}

pub fn empty_mobilization() -> openapi_gen::PhaseAction {
    mobilization(BTreeMap::new())
}
