mod error;

use std::collections::BTreeMap;

use crate::action::MovementError;
use crate::action::movement::air_carrier;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::TerritoryDef;
use crate::domain::purchases::{Purchases, StructureTakeError};
use crate::domain::stack::{BoardPlacements, PlacedUnitStacks, UnitStacks};
use crate::domain::state::GameState;
use crate::domain::structure::{PlacedStructures, StructureStack, MobilizationSite, validate_new_ic_placement};

pub use error::MobilizationError;

/// Units to mobilize, keyed by the industrial complex that produces them.
///
/// Each value is destination territory → stacks. Land units go on the complex
/// territory; sea and carrier-based air go in an adjacent sea zone.
pub type MobilizationPlacements<'a> = BTreeMap<TerritoryDef<'a>, PlacedUnitStacks<'a>>;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: MobilizationPlacements<'a>,
    pub structure_placements: BTreeMap<TerritoryDef<'a>, StructureStack<'a>>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(placements: MobilizationPlacements<'a>, structure_placements: BTreeMap<TerritoryDef<'a>, StructureStack<'a>>) -> Self {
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

fn valid_mobilize_destination(board: &BoardTopology<'_>, factory: TerritoryDef<'_>, destination: TerritoryDef<'_>) -> bool {
    destination.id == factory.id || (destination.kind == TerritoryKind::Sea && board.is_adjacent(factory.id, destination.id))
}

fn validate_sea_air_landing<'a>(board: &BoardPlacements<'a>, territory: TerritoryDef<'a>, planned: &UnitStacks<'a>) -> Result<(), MobilizationError> {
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

    let mut scratch = board.stacks().get(&territory.id).cloned().unwrap_or_default();
    for stack in rest {
        scratch.merge(stack);
    }
    air_carrier::split_stacked_cargo_units(&mut scratch);
    for aircraft in air {
        if let Some(leftover) = air_carrier::stow_aircraft_stack(&mut scratch, aircraft, air_carrier::CarrierStowPolicy::OwnPower) {
            return Err(MobilizationError::NoSeaLanding {
                territory: territory.id,
                unit: leftover.unit.id,
            });
        }
    }
    Ok(())
}

fn plan_unit_placements<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    action: &MobilizationAction<'a>,
) -> Result<PlacedUnitStacks<'a>, MobilizationError> {
    if state.pending_purchases.units.is_empty() && action.placements.is_empty() {
        return Ok(PlacedUnitStacks::new());
    }

    let mut remaining = state.pending_purchases.units.clone();
    let mut planned = PlacedUnitStacks::new();
    for (factory, destinations) in &action.placements {
        let site = MobilizationSite::at_location(state, board, *factory)?;
        let mut count = 0u16;
        for (destination, stacks) in destinations.iter() {
            if !valid_mobilize_destination(board, *factory, *destination) {
                return Err(MobilizationError::InvalidMobilizeDestination {
                    factory: factory.id,
                    destination: destination.id,
                });
            }
            let unit_count = stacks.total_stacks_count().ok_or(MobilizationError::UnitCountOverflow)?;
            count = count.checked_add(unit_count).ok_or(MobilizationError::UnitCountOverflow)?;
            for stack in stacks.iter() {
                let taken = remaining.take(stack).map_err(|_| MobilizationError::PurchaseMismatch)?;
                planned.merge(*destination, taken).map_err(map_placement_err)?;
            }
        }
        if count > site.capacity {
            return Err(MobilizationError::ExceedsMobilizeCapacity {
                territory: factory.id,
                count,
                cap: site.capacity,
            });
        }
    }
    if !remaining.is_empty() {
        return Err(MobilizationError::PurchaseMismatch);
    }

    for (territory, stacks) in planned.iter() {
        if territory.kind == TerritoryKind::Sea {
            validate_sea_air_landing(&state.board, *territory, stacks)?;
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
        if state.structures.get(&territory.id).is_some() || planned.get(&territory.id).is_some() {
            return Err(MobilizationError::InvalidStructurePlacement {
                territory: territory.id,
                reason: "duplicate structure placement for territory".to_string(),
            });
        }
        planned.insert(
            *territory,
            StructureStack {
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
/// - the factory is a [`mobilization_site`](crate::domain::structure::mobilization_site) for the current power
/// - each destination is the factory territory itself, or an adjacent sea zone
/// - total units produced by that factory (all destinations) do not exceed its capacity
///   (IPC minus bombing damage)
/// - sea-zone aircraft have deck space on a carrier owned by the mobilizing power
///   (existing or newly placed; not a friendly power's carrier)
/// - every placed stack can be taken from pending unit purchases (exact match, no leftovers)
/// - domain and ownership rules for each stack
///
/// Structure planning checks, per placement:
/// - the structure exists in pending structure purchases (exact match, no leftovers)
/// - the territory is eligible for a new IC (land, IPC, control, no existing IC)
/// - at most one new structure per territory in this action
pub fn apply<'a>(state: &mut GameState<'a>, board: &BoardTopology<'_>, action: MobilizationAction<'a>) -> Result<(), MobilizationError> {
    let unit_placements = plan_unit_placements(state, board, &action)?;
    let structure_placements = plan_structure_placements(state, &action)?;

    for (territory, stacks) in unit_placements {
        let mut air = Vec::new();
        for stack in stacks {
            if territory.kind == TerritoryKind::Sea && stack.unit.domain == UnitDomain::Air {
                air.push(stack);
            } else {
                state.board.add_stack(territory, stack).map_err(map_placement_err)?;
            }
        }
        if air.is_empty() {
            continue;
        }
        let dest = state.board.stacks_mut().or_default_stacks(territory);
        air_carrier::split_stacked_cargo_units(dest);
        for aircraft in air {
            if air_carrier::stow_aircraft_stack(dest, aircraft, air_carrier::CarrierStowPolicy::OwnPower).is_some() {
                panic!("sea-zone air landing was validated during planning");
            }
        }
    }
    for (territory, placement) in structure_placements.iter() {
        state.structures.insert(*territory, *placement);
    }

    state.pending_purchases = Purchases::new();
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use std::collections::BTreeMap;

    use super::MobilizationError;
    use crate::action::NextPhaseError;
    use crate::domain::api::convert::test::{
        empty_combat_move, empty_noncombat_move, mobilization, mobilization_from, mobilization_on, purchase_stack, purchase_stacks,
    };
    use crate::domain::api::convert::test::{unit_stacks_from_wire, unit_stacks_single, wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::UnitDomain;
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{CatalogResolved, PowerId, TerritoryDef, TerritoryId, UnitId};
    use crate::domain::ruleset::test::red_land_sea;
    use crate::domain::state::GameState;
    use crate::domain::structure::test::industrial_complex;
    use crate::random::test::TestGameRng;

    #[test]
    fn mobilization_rejects_stacks_not_in_pending() {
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
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_on(TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(BLUE, INFANTRY, 1))),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Mobilization(MobilizationError::PurchaseMismatch));
    }

    #[test]
    fn mobilization_rejects_exceeding_production_cap() {
        use crate::domain::api::convert::test::empty_purchase;
        use crate::domain::catalog::{PowerDef, UnitDef};
        use crate::domain::purchases::Purchases;
        use crate::domain::stack::{UnitStack, UnitStacks};

        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_purchase(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        // Inject over-cap pending units (purchase validation would reject this order).
        state.pending_purchases = Purchases {
            units: UnitStacks::single(UnitStack::new(
                PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED))),
                UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY))),
                4,
            )),
            structures: Default::default(),
            repairs: Default::default(),
        };
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_on(TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 4))),
                &mut rng,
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
        use crate::domain::api::convert::test::empty_purchase;
        use crate::domain::catalog::{PowerDef, UnitDef};
        use crate::domain::purchases::Purchases;
        use crate::domain::stack::{UnitStack, UnitStacks};

        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let eastland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 2;

        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_purchase(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        state.pending_purchases = Purchases {
            units: UnitStacks::single(UnitStack::new(
                PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED))),
                UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY))),
                2,
            )),
            structures: Default::default(),
            repairs: Default::default(),
        };
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_on(TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 2))),
                &mut rng,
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
                &purchase_stack(RED, DESTROYER, 1),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(
                    TerritoryId::new(EASTLAND),
                    TerritoryId::new(NARROW_SEA),
                    unit_stacks_single(wire_stack_new(RED, DESTROYER, 1)),
                ),
                &mut rng,
            )
            .unwrap();

        let sea = state.board.stacks_in(TerritoryId::new(NARROW_SEA));
        let destroyer = sea.iter().find(|s| s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(DESTROYER)).expect("red destroyer in Narrow Sea");
        assert_eq!(destroyer.count, 1);
    }

    #[test]
    fn sea_and_land_placements_share_ic_production_cap() {
        use crate::domain::api::convert::test::empty_purchase;
        use crate::domain::catalog::{PowerDef, UnitDef};
        use crate::domain::purchases::Purchases;
        use crate::domain::stack::{UnitStack, UnitStacks};

        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_purchase(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let mut pending = UnitStacks::single(UnitStack::new(red, UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY))), 3));
        pending.merge(UnitStack::new(red, UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER))), 1));
        state.pending_purchases = Purchases {
            units: pending,
            structures: Default::default(),
            repairs: Default::default(),
        };
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    BTreeMap::from([
                        (TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 3))),
                        (TerritoryId::new(NARROW_SEA), unit_stacks_single(wire_stack_new(RED, DESTROYER, 1))),
                    ]),
                )])),
                &mut rng,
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

    fn sea_mobilize_config() -> GameConfig {
        const FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        red_land_sea()
            .name("sea-mobilize-carrier")
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .unit(&UNIT_FIGHTER)
            .unit(carrier_for_fighter(FIGHTER))
            .stack(1, wire_stack_carrier(RED, CARRIER, Vec::new()))
            .expect_build("sea-mobilize-carrier ruleset")
    }

    #[test]
    fn mobilizes_fighter_onto_existing_carrier() {
        let mut rng = TestGameRng::new();
        let game_config = sea_mobilize_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, 0u16, 1),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(
                    TerritoryId::new(0),
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                ),
                &mut rng,
            )
            .unwrap();

        let cargo = state.board.stacks_in(TerritoryId::new(1)).iter().find_map(|stack| stack.abilities.cargo.as_ref()).expect("carrier cargo");
        assert!(cargo.iter().any(|unit| unit.unit.domain == UnitDomain::Air && unit.count == 1));
        assert!(!state.board.stacks_in(TerritoryId::new(1)).iter().any(|stack| stack.unit.domain == UnitDomain::Air));
    }

    #[test]
    fn rejects_fighter_mobilized_without_carrier_space() {
        let mut rng = TestGameRng::new();
        let game_config = red_land_sea()
            .name("sea-mobilize-no-carrier")
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .unit(&UNIT_FIGHTER)
            .expect_build("sea-mobilize-no-carrier ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, 0u16, 1),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(
                    TerritoryId::new(0),
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                ),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::Mobilization(MobilizationError::NoSeaLanding { .. })));
    }

    #[test]
    fn mobilizes_fighter_onto_newly_placed_carrier() {
        let mut rng = TestGameRng::new();
        let game_config = red_land_sea()
            .name("sea-mobilize-new-carrier")
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .unit(&UNIT_FIGHTER)
            .unit(carrier_for_fighter(0))
            .expect_build("sea-mobilize-new-carrier ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.ipc.insert(crate::domain::catalog::PowerId::new(0), 40);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stacks([wire_stack_aircraft(RED, 0u16, 1, 4), wire_stack_carrier(RED, 1u16, Vec::new())]),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(
                    TerritoryId::new(HOME_A),
                    TerritoryId::new(1),
                    unit_stacks_from_wire([wire_stack_carrier(RED, 1u16, Vec::new()), wire_stack_aircraft(RED, 0u16, 1, 4)]),
                ),
                &mut rng,
            )
            .unwrap();

        let cargo = state.board.stacks_in(TerritoryId::new(1)).iter().find_map(|stack| stack.abilities.cargo.as_ref()).expect("carrier cargo");
        assert!(cargo.iter().any(|unit| unit.unit.domain == UnitDomain::Air && unit.count == 1));
    }

    fn sea_mobilize_ally_setup(name: &str, red_carrier: Option<crate::domain::api::openapi_gen::UnitStacks>) -> GameConfig {
        const FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        const GREEN: u16 = 1;
        let mut stacks = Vec::new();
        if let Some(cargo) = red_carrier {
            stacks.push((1u16, wire_stack_carrier(RED, CARRIER, cargo)));
        }
        stacks.push((1u16, wire_stack_carrier(GREEN, CARRIER, Vec::new())));
        red_land_sea()
            .name(name)
            .power(AXIS, 20)
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .unit(&UNIT_FIGHTER)
            .unit(carrier_for_fighter(FIGHTER))
            .stacks(stacks)
            .expect_build(name)
    }

    #[test]
    fn rejects_fighter_mobilized_onto_ally_carrier_only() {
        let mut rng = TestGameRng::new();
        let game_config = sea_mobilize_ally_setup("sea-mobilize-ally-only", None);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, 0u16, 1),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(
                    TerritoryId::new(HOME_A),
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                ),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::Mobilization(MobilizationError::NoSeaLanding { .. })));
    }

    #[test]
    fn rejects_fighter_when_own_carrier_full_even_if_ally_has_room() {
        use crate::domain::api::convert::test::empty_purchase;
        use crate::domain::catalog::{PowerDef, UnitDef};
        use crate::domain::phase::TurnPhase;
        use crate::domain::purchases::Purchases;
        use crate::domain::stack::{UnitStack, UnitStacks};

        let mut rng = TestGameRng::new();
        // Empty own + ally carriers: combat takeoff would otherwise clear cargo set in setup.
        let game_config = sea_mobilize_ally_setup("sea-mobilize-own-full-ally-free", Some(Vec::new()));
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_purchase(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        assert_eq!(state.phase, TurnPhase::Mobilization);

        // Fill Red's carrier to capacity; Green still has free slots.
        let sea = TerritoryId::new(1);
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let carrier = state
            .board
            .stacks_mut()
            .get_mut(&sea)
            .expect("sea stacks")
            .iter_mut()
            .find(|s| s.power.id == PowerId::new(RED) && s.unit.cargo_profile().is_some())
            .expect("red carrier");
        *carrier.abilities.cargo.as_mut().expect("cargo") = UnitStacks::single(UnitStack::new(red, fighter, 2));

        state.pending_purchases = Purchases {
            units: UnitStacks::single(UnitStack::new(red, fighter, 1)),
            structures: Default::default(),
            repairs: Default::default(),
        };
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(
                    TerritoryId::new(HOME_A),
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                ),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::Mobilization(MobilizationError::NoSeaLanding { .. })));
    }

    #[test]
    fn mobilizes_fighter_onto_own_carrier_not_ally() {
        let mut rng = TestGameRng::new();
        let game_config = sea_mobilize_ally_setup("sea-mobilize-own-over-ally", Some(Vec::new()));
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, 0u16, 1),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(
                    TerritoryId::new(HOME_A),
                    TerritoryId::new(1),
                    unit_stacks_single(wire_stack_aircraft(RED, 0u16, 1, 4)),
                ),
                &mut rng,
            )
            .unwrap();

        let sea = state.board.stacks_in(TerritoryId::new(1));
        let red_carrier = sea.iter().find(|s| s.power.id == PowerId::new(RED) && s.unit.cargo_profile().is_some()).expect("red carrier");
        let green_carrier = sea.iter().find(|s| s.power.id == PowerId::new(1) && s.unit.cargo_profile().is_some()).expect("green carrier");
        let red_cargo = red_carrier.abilities.cargo.as_ref().expect("red cargo");
        assert!(red_cargo.iter().any(|unit| unit.unit.domain == UnitDomain::Air && unit.count == 1));
        let green_cargo = green_carrier.abilities.cargo.as_ref().expect("green cargo");
        assert!(!green_cargo.iter().any(|unit| unit.unit.domain == UnitDomain::Air));
    }

    #[test]
    fn rejects_land_placement_away_from_producing_ic() {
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
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(
                    TerritoryId::new(EASTLAND),
                    TerritoryId::new(WESTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 1)),
                ),
                &mut rng,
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
        let mut rng = TestGameRng::new();
        let game_config = red_land_sea()
            .name("far-sea-mobilize")
            .structure(industrial_complex())
            .structure_at(HOME_A, 0)
            .sea()
            .unit(&UNIT_DESTROYER)
            .expect_build("far-sea-mobilize ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, 0u16, 1),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
        let far_sea = TerritoryId::new(2);
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &mobilization_from(TerritoryId::new(HOME_A), far_sea, unit_stacks_single(wire_stack_new(RED, 0u16, 1))),
                &mut rng,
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
