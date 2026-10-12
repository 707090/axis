use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::catalog::test::RED;
use crate::domain::catalog::{Power, PowerId, TerritoryId, Unit};
use crate::domain::state::GameState;

use super::UnitStack;

pub fn red_fighter_fuel(state: &GameState, territory: u16) -> Option<u16> {
    state
        .board
        .stacks_in(TerritoryId::new(territory))
        .iter()
        .find(|s| s.power.id == PowerId::new(RED) && s.unit.domain == UnitDomain::Air)
        .and_then(UnitStack::fuel)
}

pub fn air_fuel_in_carrier_cargo(state: &GameState, territory: u16) -> Option<u16> {
    state
        .board
        .stacks_in(TerritoryId::new(territory))
        .iter()
        .find_map(|stack| stack.cargo().and_then(|cargo| cargo.iter().find(|unit| unit.unit.domain == UnitDomain::Air).and_then(UnitStack::fuel)))
}

pub fn air_fuel_on_map(state: &GameState, territory: u16) -> Option<u16> {
    state.board.stacks_in(TerritoryId::new(territory)).iter().find(|stack| stack.unit.domain == UnitDomain::Air).and_then(UnitStack::fuel)
}

impl UnitStack {
    pub fn new(power: Power, unit: Unit, count: u16) -> Self {
        Self::seeded(power, unit, count)
    }

    pub fn with_cargo(power: Power, unit: Unit, count: u16, cargo: super::UnitStacks) -> Self {
        let mut stack = Self::seeded(power, unit, count);
        *stack.cargo_mut().expect("cargo-capable unit") = cargo;
        stack
    }

    pub fn with_fuel(power: Power, unit: Unit, count: u16, fuel: u16) -> Self {
        let mut stack = Self::seeded(power, unit, count);
        *stack.fuel_mut().expect("fuel-capable unit") = fuel;
        stack
    }
}
