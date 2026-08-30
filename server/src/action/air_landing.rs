use std::collections::{HashSet, VecDeque};

use super::error::MovementError;
use super::passability::has_hostile_surface_warships;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::cargo::{cargo_accepts_unit, cargo_has_capacity_for_unit, cargo_profile};
use crate::domain::catalog::{Catalogs, PowerDef, TerritoryDef, UnitDef};
use crate::domain::stack::{UnitMove, UnitStacks};
use crate::domain::state::GameState;

/// Ally-controlled land where the active power may land.
///
/// TODO(docs/backlog/game-history-for-logic.md): require control since turn start.
pub fn is_ally_land_landing_zone(state: &GameState<'_>, power: PowerDef<'_>, territory: TerritoryDef<'_>) -> bool {
    territory.kind == TerritoryKind::Land && state.owner(territory.id).is_some_and(|owner| owner.alliance == power.alliance)
}

/// Friendly carrier in a sea zone with capacity for `unit`.
pub fn is_acc_landing_zone(
    state: &GameState<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    territory: TerritoryDef<'_>,
    count: u16,
    optimistic_sea_battles: bool,
) -> bool {
    if territory.kind != TerritoryKind::Sea {
        return false;
    }
    if !optimistic_sea_battles && has_hostile_surface_warships(state, territory.id, power) {
        return false;
    }
    state.stacks_in(territory.id).iter().any(|stack| {
        if stack.power.alliance != power.alliance {
            return false;
        }
        let Some(profile) = cargo_profile(stack.unit.abilities) else {
            return false;
        };
        if !cargo_accepts_unit(profile, unit.id) {
            return false;
        }
        let cargo = stack.abilities.cargo.as_ref().map_or_else(UnitStacks::new, |cargo| cargo.clone());
        cargo_has_capacity_for_unit(profile, &cargo, unit.id, count)
    })
}

fn is_air_landing_zone(
    state: &GameState<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    territory: TerritoryDef<'_>,
    count: u16,
    optimistic_sea_battles: bool,
) -> bool {
    is_ally_land_landing_zone(state, power, territory) || is_acc_landing_zone(state, power, unit, territory, count, optimistic_sea_battles)
}

pub fn landing_reachable_from(
    state: &GameState<'_>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    origin: TerritoryDef<'_>,
    remaining: u16,
    count: u16,
    optimistic_sea_battles: bool,
) -> bool {
    if is_air_landing_zone(state, power, unit, origin, count, optimistic_sea_battles) {
        return true;
    }
    if remaining == 0 {
        return false;
    }

    let mut visited = HashSet::from([origin.id]);
    let mut queue = VecDeque::from([(origin.id, 0u16)]);

    while let Some((current_id, distance)) = queue.pop_front() {
        if distance >= remaining {
            continue;
        }
        for &neighbor_id in board.neighbors(current_id) {
            if !visited.insert(neighbor_id) {
                continue;
            }
            let neighbor = catalogs.territory_at(neighbor_id);
            let next_distance = distance + 1;
            if is_air_landing_zone(state, power, unit, neighbor, count, optimistic_sea_battles) {
                return true;
            }
            if next_distance >= remaining {
                continue;
            }
            if unit.domain == UnitDomain::Air || !state.is_territory_hostile(neighbor, power) {
                queue.push_back((neighbor_id, next_distance));
            }
        }
    }
    false
}

pub fn check_air_combat_landing_reachable(
    state: &GameState<'_>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    let fuel = unit_move.stack.abilities.fuel.expect("air combat landing check requires fuel");
    let hops = unit_move.hops();
    let remaining = fuel - hops;
    if !unit_move.traveled() {
        return Err(MovementError::InvalidPath);
    }
    let dest = unit_move.destination();
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;
    let count = unit_move.stack.count;

    if landing_reachable_from(state, catalogs, board, power, unit, dest, remaining, count, true) {
        Ok(())
    } else {
        Err(MovementError::NoLandingReachable {
            unit: unit.id,
            destination: dest.id,
            remaining,
        })
    }
}

pub fn check_air_noncombat_destination(state: &GameState<'_>, unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    if !unit_move.traveled() {
        return Err(MovementError::InvalidPath);
    }
    let dest = unit_move.destination();
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;
    let count = unit_move.stack.count;

    if is_air_landing_zone(state, power, unit, dest, count, false) {
        Ok(())
    } else {
        Err(MovementError::InvalidAirLandingDestination(dest.id))
    }
}

/// Reject when the active power still has aircraft on the map in a sea zone.
///
/// Stowed carrier cargo is not checked here — [`super::air_carrier::stow_aircraft_on_carriers`]
/// runs immediately before this audit.
pub fn check_active_power_aircraft_landed(state: &GameState<'_>) -> Result<(), MovementError> {
    let power = state.current_power();

    for (territory, stacks) in state.stacks.iter() {
        if territory.kind != TerritoryKind::Sea {
            continue;
        }
        for stack in stacks.iter() {
            if stack.abilities.fuel.is_some() && stack.power.id == power.id {
                return Err(MovementError::AirNotLanded {
                    unit: stack.unit.id,
                    territory: territory.id,
                });
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::action::{MovementError, NextPhaseError, TurnPhase};
    use crate::domain::api::convert::{empty_purchases, wire_move_new, wire_stack_aircraft};
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{
        air_fuel_loaded, combat_move, empty_combat_move, empty_mobilization, empty_noncombat_move, noncombat_move, purchase_orders, red_fighter_fuel,
    };

    #[test]
    fn combat_aircraft_move_spends_fuel() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
            )
            .unwrap();

        assert_eq!(red_fighter_fuel(&state, WESTLAND), Some(2));
        let fighter = state.stacks_in(TerritoryId::new(WESTLAND)).iter().find(|s| s.unit.id == UnitId::new(FIGHTER)).expect("fighter at assault destination");
        assert!(!fighter.moved);
    }

    #[test]
    fn rejects_aircraft_move_when_fuel_less_than_hops() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 1))]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InsufficientFuel {
                unit: UnitId::new(FIGHTER),
                need: 2,
                have: 1,
            })
        );
    }

    #[test]
    fn aircraft_fuel_refreshed_on_turn_start() {
        let loaded = air_fuel_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        const FIGHTER: u16 = 0;

        state.play_wire(catalogs, ruleset, &purchase_orders(empty_purchases())).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
            )
            .unwrap();
        assert_eq!(red_fighter_fuel(&state, HOME_B), Some(3));

        state.play_wire(catalogs, ruleset, &empty_mobilization()).unwrap();

        assert_eq!(state.current_power().id, PowerId::new(RED));
        assert_eq!(red_fighter_fuel(&state, HOME_B), Some(4));
    }
}
