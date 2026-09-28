use crate::domain::api::convert::{unit_stacks_single, wire_stack_aircraft};
use crate::domain::api::loaded::EngineGameConfig;
use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::catalog::{PowerId, TerritoryId};
use crate::domain::state::GameState;

use super::catalog::{UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TRANSPORT, carrier_for_fighter};
use super::ids::{DESTROYER, FIGHTER, INFANTRY, RED, TRANSPORT};
use super::ruleset_builder::{NamedUnit, red_land_sea};

/// Standard test catalog units keyed by id constants in [`super::ids`].
///
/// Note: [`super::ids::BOMBER`] shares the same id as [`FIGHTER`]; pass a [`NamedUnit`] for bombers.
pub fn catalog_unit(id: u16) -> NamedUnit {
    match id {
        INFANTRY => UNIT_INFANTRY.clone(),
        FIGHTER => UNIT_FIGHTER.clone(),
        TRANSPORT => UNIT_TRANSPORT.clone(),
        DESTROYER => UNIT_DESTROYER.clone(),
        other => panic!("unknown catalog unit id {other}"),
    }
}

pub fn carrier_sea_setup_with_fighter_in_cargo(fuel: u16) -> EngineGameConfig {
    const AIR_FIGHTER: u16 = 0;
    const CARRIER: u16 = 1;
    red_land_sea()
        .name("carrier-fighter-cargo")
        .unit(&UNIT_FIGHTER)
        .unit(("Aircraft Carrier", carrier_for_fighter(AIR_FIGHTER)))
        .stack(
            1,
            crate::domain::api::convert::wire_stack_carrier(RED, CARRIER, unit_stacks_single(wire_stack_aircraft(RED, AIR_FIGHTER, 1, fuel))),
        )
        .expect_build("carrier-fighter-cargo ruleset")
}

pub fn red_fighter_fuel(state: &GameState<'_>, territory: u16) -> Option<u16> {
    state
        .board
        .stacks_in(TerritoryId::new(territory))
        .iter()
        .find(|s| s.power.id == PowerId::new(RED) && s.unit.domain == UnitDomain::Air)
        .and_then(|s| s.abilities.fuel)
}

pub fn air_fuel_in_carrier_cargo(state: &GameState<'_>, territory: u16) -> Option<u16> {
    state.board.stacks_in(TerritoryId::new(territory)).iter().find_map(|stack| {
        stack.abilities.cargo.as_ref().and_then(|cargo| cargo.iter().find(|unit| unit.unit.domain == UnitDomain::Air).and_then(|unit| unit.abilities.fuel))
    })
}

pub fn air_fuel_on_map(state: &GameState<'_>, territory: u16) -> Option<u16> {
    state.board.stacks_in(TerritoryId::new(territory)).iter().find(|stack| stack.unit.domain == UnitDomain::Air).and_then(|stack| stack.abilities.fuel)
}
