//! Helpers for building OpenAPI [`PhaseAction`](crate::domain::api::openapi_gen::PhaseAction) values from wire stack/move models.

use std::collections::BTreeMap;

use super::{WireMobilizationPlacements, battle_kind_to_openapi, wire_stack_count};
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
use crate::domain::combat::BattleKind;
use crate::domain::stack::BoardLayer;

pub use wire_stack_new as wire_stack;

pub fn wire_stack_new(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack {
        power: power.into().get(),
        unit: unit.into().get(),
        count,
        moved: None,
        abilities: Box::new(openapi_gen::AbilityState::default()),
    }
}

pub fn wire_stack_carrier(power: impl Into<PowerId>, unit: impl Into<UnitId>, cargo: openapi_gen::UnitStacks) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack {
        power: power.into().get(),
        unit: unit.into().get(),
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
        power: power.into().get(),
        unit: unit.into().get(),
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
    openapi_gen::MoveAction::MoveActionTravel(openapi_gen::MoveActionTravel {
        territory: territory.into().get(),
    })
}

pub fn wire_load(territory: impl Into<TerritoryId>, cargo: openapi_gen::UnitStack) -> openapi_gen::MoveAction {
    openapi_gen::MoveAction::MoveActionLoad(openapi_gen::MoveActionLoad {
        territory: territory.into().get(),
        cargo: Box::new(cargo),
    })
}

pub fn wire_unload(territory: impl Into<TerritoryId>) -> openapi_gen::MoveAction {
    openapi_gen::MoveAction::MoveActionUnload(openapi_gen::MoveActionUnload {
        territory: territory.into().get(),
    })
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
        origin: origin.into().get(),
        path: path.into_iter().collect(),
        stack: Box::new(stack),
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

pub fn phase_action_combat_move(moves: Vec<openapi_gen::UnitMove>, strategic_bombing_moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_combat_move_disengaged(moves, strategic_bombing_moves, Vec::new())
}

pub fn phase_action_commit_interceptors(stacks: openapi_gen::TerritoryUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionCommitInterceptors(openapi_gen::PhaseActionCommitInterceptors { commit_interceptors: stacks })
}

pub fn phase_action_combat_move_disengaged(
    moves: Vec<openapi_gen::UnitMove>,
    strategic_bombing_moves: Vec<openapi_gen::UnitMove>,
    disengaged_territories: Vec<u16>,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionCombatMove(openapi_gen::PhaseActionCombatMove {
        moves,
        strategic_bombing_moves,
        disengaged_territories,
    })
}

pub fn phase_action_noncombat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionNoncombatMove(openapi_gen::PhaseActionNoncombatMove { moves })
}

pub fn phase_action_stranded_aircraft_landing(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionStrandedAircraftLanding(openapi_gen::PhaseActionStrandedAircraftLanding { moves })
}

pub fn phase_action_resolve_combat(territory: TerritoryId, kind: BattleKind) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResolveCombat(openapi_gen::PhaseActionResolveCombat {
        resolve_combat: openapi_gen::ResolveCombatTarget {
            territory: territory.get(),
            kind: battle_kind_to_openapi(kind),
        },
    })
}

pub fn phase_action_select_bombardment(selections: Vec<openapi_gen::BombardSelection>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectBombardment(openapi_gen::PhaseActionSelectBombardment {
        select_bombardment: selections,
    })
}

/// Wrap `stacks` under a single board-layer key for casualty / submerge wire payloads.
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

pub fn phase_action_select_bombard_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectBombardCasualties(openapi_gen::PhaseActionSelectBombardCasualties {
        select_bombard_casualties: stacks,
    })
}

pub fn phase_action_select_aaa_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(openapi_gen::PhaseActionSelectAaaCasualties { select_aaa_casualties: stacks })
}

pub fn phase_action_select_attacker_submerge(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(openapi_gen::PhaseActionSelectAttackerSubmerge {
        select_attacker_submerge: stacks,
    })
}

pub fn phase_action_select_defender_submerge(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(openapi_gen::PhaseActionSelectDefenderSubmerge {
        select_defender_submerge: stacks,
    })
}

pub fn phase_action_select_defender_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(openapi_gen::PhaseActionSelectDefenderCasualties {
        select_defender_casualties: stacks,
    })
}

pub fn phase_action_select_attacker_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAttackerCasualties(openapi_gen::PhaseActionSelectAttackerCasualties {
        select_attacker_casualties: stacks,
    })
}

pub fn phase_action_select_strategic_bombing_defender_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingDefenderCasualties(openapi_gen::PhaseActionSelectStrategicBombingDefenderCasualties {
        select_strategic_bombing_defender_casualties: stacks,
    })
}

pub fn phase_action_select_strategic_bombing_attacker_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingAttackerCasualties(openapi_gen::PhaseActionSelectStrategicBombingAttackerCasualties {
        select_strategic_bombing_attacker_casualties: stacks,
    })
}

pub fn phase_action_select_strategic_bombing_aaa_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingAaaCasualties(openapi_gen::PhaseActionSelectStrategicBombingAaaCasualties {
        select_strategic_bombing_aaa_casualties: stacks,
    })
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

pub fn purchase_stack(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    purchase(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn combat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_combat_move(moves, Vec::new())
}

pub fn combat_move_disengaged(moves: Vec<openapi_gen::UnitMove>, disengaged_territories: Vec<u16>) -> openapi_gen::PhaseAction {
    phase_action_combat_move_disengaged(moves, Vec::new(), disengaged_territories)
}

pub fn combat_move_with_sbr(moves: Vec<openapi_gen::UnitMove>, strategic_bombing_moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_combat_move(moves, strategic_bombing_moves)
}

pub fn commit_interceptors(stacks: openapi_gen::TerritoryUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_commit_interceptors(stacks)
}

pub fn commit_interceptors_empty() -> openapi_gen::PhaseAction {
    commit_interceptors(openapi_gen::TerritoryUnitStacks {
        additional_properties: BTreeMap::new(),
    })
}

pub fn commit_interceptor_at(territory: impl Into<TerritoryId>, stack: openapi_gen::UnitStack) -> openapi_gen::PhaseAction {
    let territory = territory.into().get().to_string();
    commit_interceptors(openapi_gen::TerritoryUnitStacks {
        additional_properties: BTreeMap::from([(territory, Box::new(unit_stacks_single(stack)))]),
    })
}

pub fn select_sbr_defender_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_defender_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_defender_casualty_on(layer: BoardLayer, power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_sbr_defender_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_sbr_attacker_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_attacker_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_attacker_casualty_on(layer: BoardLayer, power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_sbr_attacker_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_sbr_aaa_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_aaa_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_aaa_casualty_on(layer: BoardLayer, power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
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

pub fn select_bombardment(selections: Vec<openapi_gen::BombardSelection>) -> openapi_gen::PhaseAction {
    phase_action_select_bombardment(selections)
}

pub fn bombard_selection(sea: impl Into<TerritoryId>, land: impl Into<TerritoryId>, stack: openapi_gen::UnitStack) -> openapi_gen::BombardSelection {
    openapi_gen::BombardSelection {
        sea: sea.into().get(),
        land: land.into().get(),
        stack: Box::new(stack),
    }
}

pub fn select_aaa_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_aaa_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_aaa_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_aaa_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_aaa_casualty(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_aaa_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_aaa_casualty_on(layer: BoardLayer, power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_aaa_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_attacker_submerge(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_submerge(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_attacker_submerge_stack(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_attacker_submerge(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_defender_submerge(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_defender_submerge(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_defender_submerge_stack(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_defender_submerge(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_defender_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_defender_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_defender_casualty(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_defender_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_bombard_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_bombard_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_bombard_casualty(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_bombard_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_attacker_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_attacker_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_attacker_casualty(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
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

pub fn empty_combat_move() -> openapi_gen::PhaseAction {
    combat_move(Vec::new())
}

pub fn empty_noncombat_move() -> openapi_gen::PhaseAction {
    noncombat_move(Vec::new())
}

pub fn empty_mobilization() -> openapi_gen::PhaseAction {
    mobilization(BTreeMap::new())
}
