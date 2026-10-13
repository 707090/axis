use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::catalog::test::RED;
use crate::domain::catalog::{Catalogs, Power, PowerId, TerritoryId, Unit};
use crate::domain::state::GameState;
use crate::domain::catalog::Resolve;

use super::UnitStack;

pub fn red_fighter_fuel(state: &GameState, territory: u16) -> Option<u16> {
    state
        .board
        .stacks_in(TerritoryId::new(territory))
        .iter()
        .find(|s| s.power == PowerId::new(RED) && s.unit.resolve(&state.catalogs).domain == UnitDomain::Air)
        .and_then(|s| s.abilities(&state.catalogs).fuel())
}

pub fn air_fuel_in_carrier_cargo(state: &GameState, territory: u16) -> Option<u16> {
    state.board.stacks_in(TerritoryId::new(territory)).iter().find_map(|stack| {
        stack.abilities(&state.catalogs).cargo().and_then(|cargo| {
            cargo.iter().find(|unit| unit.unit.resolve(&state.catalogs).domain == UnitDomain::Air).and_then(|unit| unit.abilities(&state.catalogs).fuel())
        })
    })
}

pub fn air_fuel_on_map(state: &GameState, territory: u16) -> Option<u16> {
    state
        .board
        .stacks_in(TerritoryId::new(territory))
        .iter()
        .find(|stack| stack.unit.resolve(&state.catalogs).domain == UnitDomain::Air)
        .and_then(|s| s.abilities(&state.catalogs).fuel())
}

impl UnitStack {
    pub fn new(power: Power, unit: Unit, count: u16) -> Self {
        Self::seeded(power, unit, count)
    }

    pub fn with_cargo(catalogs: &Catalogs, power: Power, unit: Unit, count: u16, cargo: super::UnitStacks) -> Self {
        let mut stack = Self::seeded(power, unit, count);
        *stack.abilities_mut(catalogs).cargo_mut().expect("cargo-capable unit") = cargo;
        stack
    }

    pub fn with_fuel(catalogs: &Catalogs, power: Power, unit: Unit, count: u16, fuel: u16) -> Self {
        let mut stack = Self::seeded(power, unit, count);
        *stack.abilities_mut(catalogs).fuel_mut().expect("fuel-capable unit") = fuel;
        stack
    }
}
