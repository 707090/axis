mod error;

use std::collections::BTreeMap;

use crate::action::MovementError;
use crate::action::air_carrier;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{TerritoryDef, TerritoryId};
use crate::domain::purchases::{Purchases, StructureTakeError};
use crate::domain::stack::{PlacedUnitStacks, UnitStacks};
use crate::domain::state::GameState;
use crate::domain::structure::{PlacedStructures, StructurePlacement, has_mobilize_ability, mobilize_capacity, validate_new_ic_placement};

use super::error::NextPhaseError;

pub use error::MobilizationError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: PlacedUnitStacks<'a>,
    pub structure_placements: BTreeMap<TerritoryDef<'a>, StructurePlacement<'a>>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(placements: impl Into<PlacedUnitStacks<'a>>, structure_placements: BTreeMap<TerritoryDef<'a>, StructurePlacement<'a>>) -> Self {
        Self {
            placements: placements.into(),
            structure_placements,
        }
    }
}

fn map_placement_err(err: MovementError) -> MobilizationError {
    match err {
        MovementError::DomainMismatch { unit, territory } => MobilizationError::DomainMismatch { unit, territory },
        other => panic!("unexpected placement error: {other:?}"),
    }
}

fn map_merge_err(err: NextPhaseError) -> MobilizationError {
    match err {
        NextPhaseError::DomainMismatch { unit, territory } => MobilizationError::DomainMismatch { unit, territory },
        NextPhaseError::MovementError(MovementError::DomainMismatch { unit, territory }) => MobilizationError::DomainMismatch { unit, territory },
        other => panic!("unexpected placement error: {other:?}"),
    }
}

fn stack_count(stacks: &UnitStacks<'_>) -> Result<u16, MobilizationError> {
    stacks.iter().try_fold(0u16, |acc, stack| acc.checked_add(stack.count).ok_or(MobilizationError::UnitCountOverflow))
}

fn land_mobilize_placement<'a>(state: &GameState<'a>, territory: TerritoryDef<'a>) -> Result<StructurePlacement<'a>, MobilizationError> {
    let Some(placement) = state.structure_at(territory.id) else {
        return Err(MobilizationError::NoMobilizeStructure(territory.id));
    };
    if !has_mobilize_ability(placement.structure) {
        return Err(MobilizationError::NoMobilizeStructure(territory.id));
    }
    match state.owner(territory.id) {
        Some(owner) if owner.id == state.current_power().id => {}
        _ => return Err(MobilizationError::UnownedPlacement(territory.id)),
    }
    if !state.turn_history.controlled_at_turn_start(territory.id, state.current_power()) {
        return Err(MobilizationError::NotControlledSinceTurnStart(territory.id));
    }
    Ok(placement)
}

fn is_eligible_mobilize_ic(state: &GameState<'_>, territory: TerritoryDef<'_>, placement: StructurePlacement<'_>) -> bool {
    territory.kind == TerritoryKind::Land
        && has_mobilize_ability(placement.structure)
        && state.owner(territory.id).is_some_and(|owner| owner.id == state.current_power().id)
        && state.turn_history.controlled_at_turn_start(territory.id, state.current_power())
}

fn supporting_mobilize_ics<'a>(state: &GameState<'a>, board: &BoardTopology, sea: TerritoryDef<'a>) -> Vec<(TerritoryDef<'a>, StructurePlacement<'a>)> {
    let neighbors = board.neighbors(sea.id);
    state.structures.iter().filter(|(land, placement)| neighbors.contains(&land.id) && is_eligible_mobilize_ic(state, *land, *placement)).collect()
}

fn remaining_cap_after_land<'a>(land: TerritoryDef<'a>, placement: StructurePlacement<'a>, land_counts: &BTreeMap<TerritoryDef<'a>, u16>) -> u16 {
    mobilize_capacity(placement, land.ipc_value).saturating_sub(land_counts.get(&land).copied().unwrap_or(0))
}

/// Remaining IC production that can be assigned to `seas` without exceeding remaining caps.
fn production_flow(ic_remaining: &BTreeMap<TerritoryId, u16>, seas: &[(TerritoryId, u16, Vec<TerritoryId>)]) -> u16 {
    let ics: Vec<TerritoryId> = ic_remaining.keys().copied().collect();
    let n_ic = ics.len();
    let n_sea = seas.len();
    let source = 0;
    let sink = 1 + n_ic + n_sea;
    let n = sink + 1;
    let ic_node = |id: TerritoryId| ics.iter().position(|&ic| ic == id).map(|index| 1 + index);
    let sea_node = |index: usize| 1 + n_ic + index;

    let mut residual = vec![vec![0u16; n]; n];
    for (index, id) in ics.iter().enumerate() {
        residual[source][1 + index] = ic_remaining[id];
    }
    for (index, (_sea, demand, supporters)) in seas.iter().enumerate() {
        residual[sea_node(index)][sink] = *demand;
        for supporter in supporters {
            let Some(from) = ic_node(*supporter) else {
                continue;
            };
            residual[from][sea_node(index)] = *demand;
        }
    }

    let mut flow = 0u16;
    loop {
        let mut seen = vec![false; n];
        let pushed = dfs_augment(&mut residual, &mut seen, source, sink, u16::MAX);
        if pushed == 0 {
            break;
        }
        flow = flow.saturating_add(pushed);
    }
    flow
}

fn dfs_augment(residual: &mut [Vec<u16>], seen: &mut [bool], from: usize, sink: usize, incoming: u16) -> u16 {
    if from == sink {
        return incoming;
    }
    seen[from] = true;
    for to in 0..residual.len() {
        if seen[to] || residual[from][to] == 0 {
            continue;
        }
        let pushed = dfs_augment(residual, seen, to, sink, incoming.min(residual[from][to]));
        if pushed > 0 {
            residual[from][to] -= pushed;
            residual[to][from] = residual[to][from].saturating_add(pushed);
            return pushed;
        }
    }
    0
}

fn sea_units_fit_production(ic_remaining: &BTreeMap<TerritoryId, u16>, seas: &[(TerritoryId, u16, Vec<TerritoryId>)]) -> bool {
    let Some(demand) = seas.iter().try_fold(0u16, |acc, (_, count, _)| acc.checked_add(*count)) else {
        return false;
    };
    demand == 0 || production_flow(ic_remaining, seas) >= demand
}

fn validate_sea_air_landing<'a>(state: &GameState<'a>, territory: TerritoryDef<'a>, planned: &UnitStacks<'a>) -> Result<(), MobilizationError> {
    let mut air = Vec::new();
    let mut rest = UnitStacks::new();
    for stack in planned.iter().cloned() {
        if stack.unit.domain == UnitDomain::Air {
            air.push(stack);
        } else {
            rest.merge(stack);
        }
    }
    if air.is_empty() {
        return Ok(());
    }

    let mut scratch = state.stacks.get(&territory.id).cloned().unwrap_or_default();
    for stack in rest {
        scratch.merge(stack);
    }
    air_carrier::split_stacked_cargo_units(&mut scratch);
    for aircraft in air {
        if let Some(leftover) = air_carrier::stow_aircraft_stack(&mut scratch, aircraft) {
            return Err(MobilizationError::NoSeaLanding {
                territory: territory.id,
                unit: leftover.unit.wire().clone(),
            });
        }
    }
    Ok(())
}

fn plan_unit_placements<'a>(state: &GameState<'a>, board: &BoardTopology, action: &MobilizationAction<'a>) -> Result<PlacedUnitStacks<'a>, MobilizationError> {
    if state.pending_purchases.units.is_empty() && action.placements.is_empty() {
        return Ok(PlacedUnitStacks::new());
    }

    let mut land_counts: BTreeMap<TerritoryDef<'a>, u16> = BTreeMap::new();
    let mut sea_counts: BTreeMap<TerritoryDef<'a>, u16> = BTreeMap::new();
    let mut sea_supporters: BTreeMap<TerritoryDef<'a>, Vec<(TerritoryDef<'a>, StructurePlacement<'a>)>> = BTreeMap::new();

    for (territory, stacks) in action.placements.iter() {
        let unit_count = stack_count(stacks)?;
        match territory.kind {
            TerritoryKind::Land => {
                land_mobilize_placement(state, territory)?;
                let count = land_counts.entry(territory).or_insert(0);
                *count = count.checked_add(unit_count).ok_or(MobilizationError::UnitCountOverflow)?;
            }
            TerritoryKind::Sea => {
                let supporters = supporting_mobilize_ics(state, board, territory);
                if supporters.is_empty() {
                    return Err(MobilizationError::NoMobilizeStructure(territory.id));
                }
                sea_supporters.insert(territory, supporters);
                let count = sea_counts.entry(territory).or_insert(0);
                *count = count.checked_add(unit_count).ok_or(MobilizationError::UnitCountOverflow)?;
            }
        }
    }

    for (territory, count) in &land_counts {
        let placement = land_mobilize_placement(state, *territory)?;
        let cap = mobilize_capacity(placement, territory.ipc_value);
        if *count > cap {
            return Err(MobilizationError::ExceedsMobilizeCapacity {
                territory: territory.id,
                count: *count,
                cap,
            });
        }
    }

    let mut ic_remaining = BTreeMap::new();
    let mut seas = Vec::new();
    for (sea, count) in &sea_counts {
        let supporters = sea_supporters.get(sea).cloned().unwrap_or_default();
        let mut supporter_ids = Vec::new();
        let mut local_remaining = 0u16;
        for (land, placement) in supporters {
            let remaining = ic_remaining.entry(land.id).or_insert_with(|| remaining_cap_after_land(land, placement, &land_counts));
            local_remaining = local_remaining.saturating_add(*remaining);
            supporter_ids.push(land.id);
        }
        if *count > local_remaining {
            return Err(MobilizationError::ExceedsMobilizeCapacity {
                territory: sea.id,
                count: *count,
                cap: local_remaining,
            });
        }
        seas.push((sea.id, *count, supporter_ids));
    }
    if !sea_units_fit_production(&ic_remaining, &seas) {
        let total_remaining = ic_remaining.values().copied().fold(0u16, u16::saturating_add);
        let (territory, count) = seas.first().map(|(territory, count, _)| (*territory, *count)).unwrap_or((TerritoryId::new(0), 0));
        return Err(MobilizationError::ExceedsMobilizeCapacity {
            territory,
            count,
            cap: total_remaining,
        });
    }

    let mut remaining = state.pending_purchases.units.clone();
    let mut planned = PlacedUnitStacks::new();
    for (territory, stacks) in action.placements.iter() {
        for stack in stacks.iter() {
            let taken = remaining.take(stack).map_err(|_| MobilizationError::PurchaseMismatch)?;
            planned.merge(territory, taken).map_err(map_placement_err)?;
        }
    }
    if !remaining.is_empty() {
        return Err(MobilizationError::PurchaseMismatch);
    }

    for (territory, stacks) in planned.iter() {
        if territory.kind == TerritoryKind::Sea {
            validate_sea_air_landing(state, territory, stacks)?;
        }
    }
    Ok(planned)
}

fn plan_structure_placements<'a>(state: &GameState<'a>, action: &MobilizationAction<'a>) -> Result<PlacedStructures<'a>, MobilizationError> {
    if state.pending_purchases.structures.is_empty() && action.structure_placements.is_empty() {
        return Ok(PlacedStructures::new());
    }

    let mut remaining = state.pending_purchases.structures.clone();
    let mut planned = PlacedStructures::new();
    for (territory, placement) in action.structure_placements.iter() {
        remaining.take(placement.structure, 1).map_err(|StructureTakeError| MobilizationError::StructurePurchaseMismatch)?;
        validate_new_ic_placement(state, &state.structures, *territory)?;
        if state.structures.get(territory.id).is_some() || planned.get(territory.id).is_some() {
            return Err(MobilizationError::InvalidStructurePlacement {
                territory: territory.id,
                reason: "duplicate structure placement for territory".to_string(),
            });
        }
        planned.insert(
            *territory,
            StructurePlacement {
                structure: placement.structure,
                damage: 0,
            },
        );
    }
    if !remaining.is_empty() {
        return Err(MobilizationError::StructurePurchaseMismatch);
    }
    Ok(planned)
}

/// Spend pending purchases by placing units and structures on the board.
///
/// Mobilization is atomic: the action is fully validated against the current
/// state before any board mutation. Planning clones pending purchase orders and
/// resolves placements into scratch collections; commit merges those results
/// into [`GameState`] only when both unit and structure plans succeed.
///
/// Unit planning checks, per destination territory:
/// - land: an industrial complex with mobilize ability, controlled since turn start
/// - sea: at least one adjacent land IC owned by the active power since turn start
/// - total units placed at an IC (land plus adjacent sea, allocated across ICs)
///   do not exceed that IC's capacity (IPC minus bombing damage)
/// - sea-zone aircraft have allied carrier deck space (existing or newly placed)
/// - every placed stack can be taken from pending unit purchases (exact match, no leftovers)
/// - domain and ownership rules for each stack
///
/// Structure planning checks, per placement:
/// - the structure exists in pending structure purchases (exact match, no leftovers)
/// - the territory is eligible for a new IC (land, IPC, control, no existing IC)
/// - at most one new structure per territory in this action
pub fn apply<'a>(state: &mut GameState<'a>, board: &BoardTopology, action: MobilizationAction<'a>) -> Result<(), MobilizationError> {
    let unit_placements = plan_unit_placements(state, board, &action)?;
    let structure_placements = plan_structure_placements(state, &action)?;

    for (territory, stacks) in unit_placements {
        let mut air = Vec::new();
        for stack in stacks {
            if territory.kind == TerritoryKind::Sea && stack.unit.domain == UnitDomain::Air {
                air.push(stack);
            } else {
                state.add_stack(territory, stack).map_err(map_merge_err)?;
            }
        }
        if air.is_empty() {
            continue;
        }
        let dest = state.stacks.or_default_stacks(territory);
        air_carrier::split_stacked_cargo_units(dest);
        for aircraft in air {
            if air_carrier::stow_aircraft_stack(dest, aircraft).is_some() {
                panic!("sea-zone air landing was validated during planning");
            }
        }
    }
    for (territory, placement) in structure_placements.iter() {
        state.structures.insert(territory, placement);
    }

    state.pending_purchases = Purchases::new();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::MobilizationError;
    use crate::action::NextPhaseError;
    use crate::domain::api::convert::{unit_stacks_from_wire, unit_stacks_single, wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::UnitDomain;
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{
        carrier_for_fighter, empty_combat_move, empty_noncombat_move, fighter_unit, industrial_complex, mobilization, purchase_stack, purchase_stacks,
        red_land_sea,
    };

    #[test]
    fn mobilization_rejects_stacks_not_in_pending() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 1)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(BLUE, INFANTRY, 1)),
                )])),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Mobilization(MobilizationError::PurchaseMismatch));
    }

    #[test]
    fn mobilization_rejects_exceeding_production_cap() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 4)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 4)),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::ExceedsMobilizeCapacity {
                territory: TerritoryId::new(EASTLAND),
                count: 4,
                cap: 3,
            })
        );
    }

    #[test]
    fn mobilization_respects_damage_reduced_unit_cap() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        state.structures.get_mut(eastland.id).expect("IC on Eastland").damage = 2;

        state.play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 2)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 2)),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::ExceedsMobilizeCapacity {
                territory: TerritoryId::new(EASTLAND),
                count: 2,
                cap: 1,
            })
        );
    }

    #[test]
    fn mobilizes_sea_unit_into_adjacent_sea_zone() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, DESTROYER, 1)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(NARROW_SEA),
                    unit_stacks_single(wire_stack_new(RED, DESTROYER, 1)),
                )])),
            )
            .unwrap();

        let sea = state.stacks_in(TerritoryId::new(NARROW_SEA));
        let destroyer = sea.iter().find(|s| s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(DESTROYER)).expect("red destroyer in Narrow Sea");
        assert_eq!(destroyer.count, 1);
    }

    #[test]
    fn sea_and_land_placements_share_ic_production_cap() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state
            .play_wire(
                catalogs,
                ruleset,
                &purchase_stacks([wire_stack_new(RED, INFANTRY, 3), wire_stack_new(RED, DESTROYER, 1)]),
            )
            .unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([
                    (TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 3))),
                    (TerritoryId::new(NARROW_SEA), unit_stacks_single(wire_stack_new(RED, DESTROYER, 1))),
                ])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::ExceedsMobilizeCapacity {
                territory: TerritoryId::new(NARROW_SEA),
                count: 1,
                cap: 0,
            })
        );
    }

    fn sea_mobilize_loaded() -> LoadedRuleset {
        const FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        red_land_sea()
            .name("sea-mobilize-carrier")
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .units([fighter_unit(), carrier_for_fighter(FIGHTER)])
            .stack(1, wire_stack_carrier(RED, CARRIER, Vec::new()))
            .expect_build("sea-mobilize-carrier ruleset")
    }

    #[test]
    fn mobilizes_fighter_onto_existing_carrier() {
        let loaded = sea_mobilize_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, 0u16, 1)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                )])),
            )
            .unwrap();

        let cargo = state.stacks_in(TerritoryId::new(1)).iter().find_map(|stack| stack.abilities.cargo.as_ref()).expect("carrier cargo");
        assert!(cargo.iter().any(|unit| unit.unit.domain == UnitDomain::Air && unit.count == 1));
        assert!(!state.stacks_in(TerritoryId::new(1)).iter().any(|stack| stack.unit.domain == UnitDomain::Air));
    }

    #[test]
    fn rejects_fighter_mobilized_without_carrier_space() {
        let loaded = red_land_sea()
            .name("sea-mobilize-no-carrier")
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .unit(fighter_unit())
            .expect_build("sea-mobilize-no-carrier ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, 0u16, 1)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                )])),
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::Mobilization(MobilizationError::NoSeaLanding { .. })));
    }

    #[test]
    fn mobilizes_fighter_onto_newly_placed_carrier() {
        let loaded = red_land_sea()
            .name("sea-mobilize-new-carrier")
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .units([fighter_unit(), carrier_for_fighter(0)])
            .expect_build("sea-mobilize-new-carrier ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.ipc[0] = 40;
        state
            .play_wire(
                catalogs,
                ruleset,
                &purchase_stacks([wire_stack_aircraft(RED, 0u16, 1, 4), wire_stack_carrier(RED, 1u16, Vec::new())]),
            )
            .unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(1),
                    unit_stacks_from_wire([wire_stack_carrier(RED, 1u16, Vec::new()), wire_stack_aircraft(RED, 0u16, 1, 4)]),
                )])),
            )
            .unwrap();

        let cargo = state.stacks_in(TerritoryId::new(1)).iter().find_map(|stack| stack.abilities.cargo.as_ref()).expect("carrier cargo");
        assert!(cargo.iter().any(|unit| unit.unit.domain == UnitDomain::Air && unit.count == 1));
    }
}
