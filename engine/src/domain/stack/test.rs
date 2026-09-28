use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::catalog::ids::test::RED;
use crate::domain::catalog::{PowerId, TerritoryId};
use crate::domain::state::GameState;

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
