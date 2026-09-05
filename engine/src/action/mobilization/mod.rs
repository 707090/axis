mod error;

use std::collections::BTreeMap;

use crate::action::MovementError;
use crate::action::air_carrier;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::TerritoryDef;
use crate::domain::purchases::{Purchases, StructureTakeError};
use crate::domain::stack::{PlacedUnitStacks, StackError, UnitStacks};
use crate::domain::state::GameState;
use crate::domain::structure::{PlacedStructures, StructurePlacement, has_mobilize_ability, mobilize_capacity, validate_new_ic_placement};

use super::error::NextPhaseError;

pub use error::MobilizationError;

/// Units to mobilize, keyed by the industrial complex that produces them.
///
/// Each value is destination territory → stacks. Land units go on the complex
/// territory; sea and carrier-based air go in an adjacent sea zone.
pub type MobilizationPlacements<'a> = BTreeMap<TerritoryDef<'a>, PlacedUnitStacks<'a>>;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: MobilizationPlacements<'a>,
    pub structure_placements: BTreeMap<TerritoryDef<'a>, StructurePlacement<'a>>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(placements: MobilizationPlacements<'a>, structure_placements: BTreeMap<TerritoryDef<'a>, StructurePlacement<'a>>) -> Self {
        Self {
            placements,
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

fn map_stack_err(err: StackError) -> MobilizationError {
    match err {
        StackError::CountOverflow => MobilizationError::UnitCountOverflow,
        other => panic!("unexpected stack error: {other:?}"),
    }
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

fn valid_mobilize_destination(board: &BoardTopology, factory: TerritoryDef<'_>, destination: TerritoryDef<'_>) -> bool {
    destination.id == factory.id || (destination.kind == TerritoryKind::Sea && board.neighbors(factory.id).contains(&destination.id))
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

    let mut remaining = state.pending_purchases.units.clone();
    let mut planned = PlacedUnitStacks::new();
    for (factory, destinations) in &action.placements {
        let placement = land_mobilize_placement(state, *factory)?;
        let cap = mobilize_capacity(placement, factory.ipc_value);
        let mut count = 0u16;
        for (destination, stacks) in destinations.iter() {
            if !valid_mobilize_destination(board, *factory, destination) {
                return Err(MobilizationError::InvalidMobilizeDestination {
                    factory: factory.id,
                    destination: destination.id,
                });
            }
            let unit_count = stacks.total_stacks_count().map_err(map_stack_err)?;
            count = count.checked_add(unit_count).ok_or(MobilizationError::UnitCountOverflow)?;
            for stack in stacks.iter() {
                let taken = remaining.take(stack).map_err(|_| MobilizationError::PurchaseMismatch)?;
                planned.merge(destination, taken).map_err(map_placement_err)?;
            }
        }
        if count > cap {
            return Err(MobilizationError::ExceedsMobilizeCapacity {
                territory: factory.id,
                count,
                cap,
            });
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
/// Unit planning checks, per industrial complex (outer placement key):
/// - the factory is a land industrial complex with mobilize ability, controlled since turn start
/// - each destination is the factory territory itself, or an adjacent sea zone
/// - total units produced by that factory (all destinations) do not exceed its capacity
///   (IPC minus bombing damage)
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
        carrier_for_fighter, destroyer_unit, empty_combat_move, empty_noncombat_move, fighter_unit, industrial_complex, mobilization, mobilization_from,
        mobilization_on, purchase_stack, purchase_stacks, red_land_sea,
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
                &mobilization_on(TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(BLUE, INFANTRY, 1))),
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
                &mobilization_on(TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 4))),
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
                &mobilization_on(TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 2))),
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
                &mobilization_from(
                    TerritoryId::new(EASTLAND),
                    TerritoryId::new(NARROW_SEA),
                    unit_stacks_single(wire_stack_new(RED, DESTROYER, 1)),
                ),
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
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    BTreeMap::from([
                        (TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 3))),
                        (TerritoryId::new(NARROW_SEA), unit_stacks_single(wire_stack_new(RED, DESTROYER, 1))),
                    ]),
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
                &mobilization_from(
                    TerritoryId::new(0),
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                ),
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
                &mobilization_from(
                    TerritoryId::new(0),
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                ),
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
                &mobilization_from(
                    TerritoryId::new(HOME_A),
                    TerritoryId::new(1),
                    unit_stacks_from_wire([wire_stack_carrier(RED, 1u16, Vec::new()), wire_stack_aircraft(RED, 0u16, 1, 4)]),
                ),
            )
            .unwrap();

        let cargo = state.stacks_in(TerritoryId::new(1)).iter().find_map(|stack| stack.abilities.cargo.as_ref()).expect("carrier cargo");
        assert!(cargo.iter().any(|unit| unit.unit.domain == UnitDomain::Air && unit.count == 1));
    }

    #[test]
    fn rejects_land_placement_away_from_producing_ic() {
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
                &mobilization_from(
                    TerritoryId::new(EASTLAND),
                    TerritoryId::new(WESTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 1)),
                ),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::InvalidMobilizeDestination {
                factory: TerritoryId::new(EASTLAND),
                destination: TerritoryId::new(WESTLAND),
            })
        );
    }

    #[test]
    fn rejects_sea_placement_not_adjacent_to_producing_ic() {
        let loaded = red_land_sea()
            .name("far-sea-mobilize")
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .sea("Far Sea")
            .unit(destroyer_unit())
            .expect_build("far-sea-mobilize ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, 0u16, 1)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        let far_sea = TerritoryId::new(2);
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization_from(TerritoryId::new(HOME_A), far_sea, unit_stacks_single(wire_stack_new(RED, 0u16, 1))),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::InvalidMobilizeDestination {
                factory: TerritoryId::new(HOME_A),
                destination: far_sea,
            })
        );
    }
}
