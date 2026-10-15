use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::catalog::Resolve;
use crate::domain::catalog::test::RED;
use crate::domain::catalog::{Power, PowerId, TerritoryId, Unit};
use crate::domain::state::GameState;

use super::{MoveAction, UnitMove, UnitStack, UnitStacks};
use crate::domain::rules::Rules;

/// Combat-unload history entry: carrier at `sea` announces Unload into `land` with `cargo` aboard.
pub fn combat_unload_announce(rules: &Rules, sea: TerritoryId, land: TerritoryId, carrier_power: Power, carrier_unit: Unit, cargo: UnitStack) -> UnitMove {
    let carrier = UnitStack::with_cargo(rules, carrier_power, carrier_unit, 1, UnitStacks::from(vec![cargo]));
    UnitMove::new(sea, vec![MoveAction::Unload(land)], carrier, Default::default(), rules).expect("combat unload announce move")
}

pub fn red_fighter_fuel(state: &GameState, territory: u16) -> Option<u16> {
    state
        .board
        .stacks_in(TerritoryId::new(territory))
        .iter()
        .find(|s| s.power == PowerId::new(RED) && s.unit.resolve(&state.rules).domain == UnitDomain::Air)
        .and_then(|s| s.fuel(&state.rules))
}

pub fn air_fuel_in_carrier_cargo(state: &GameState, territory: u16) -> Option<u16> {
    state.board.stacks_in(TerritoryId::new(territory)).iter().find_map(|stack| {
        stack
            .cargo(&state.rules)
            .and_then(|cargo| cargo.iter().find(|unit| unit.unit.resolve(&state.rules).domain == UnitDomain::Air).and_then(|unit| unit.fuel(&state.rules)))
    })
}

pub fn air_fuel_on_map(state: &GameState, territory: u16) -> Option<u16> {
    state
        .board
        .stacks_in(TerritoryId::new(territory))
        .iter()
        .find(|stack| stack.unit.resolve(&state.rules).domain == UnitDomain::Air)
        .and_then(|s| s.fuel(&state.rules))
}

impl UnitStack {
    pub fn new(power: Power, unit: Unit, count: u16) -> Self {
        Self::seeded(power, unit, count)
    }

    pub fn with_cargo(rules: &Rules, power: Power, unit: Unit, count: u16, cargo: super::UnitStacks) -> Self {
        let mut stack = Self::seeded(power, unit, count);
        *stack.cargo_mut(rules).expect("cargo-capable unit") = cargo;
        stack
    }

    pub fn with_fuel(rules: &Rules, power: Power, unit: Unit, count: u16, fuel: u16) -> Self {
        let mut stack = Self::seeded(power, unit, count);
        *stack.fuel_mut(rules).expect("fuel-capable unit") = fuel;
        stack
    }
}
