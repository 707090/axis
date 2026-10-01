use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::catalog::test::RED;
use crate::domain::catalog::{PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef};
use crate::domain::state::GameState;

use super::{AbilityState, MoveAction, UnitMove, UnitStack, UnitStacks};

/// Combat-unload history entry: carrier at `sea` announces Unload into `land` with `cargo` aboard.
pub fn combat_unload_announce<'a>(
    sea: TerritoryDef<'a>,
    land: TerritoryDef<'a>,
    carrier_power: PowerDef<'a>,
    carrier_unit: UnitDef<'a>,
    cargo: UnitStack<'a>,
) -> UnitMove<'a> {
    let carrier = UnitStack::with_cargo(carrier_power, carrier_unit, 1, UnitStacks::from(vec![cargo]));
    UnitMove::new(sea, vec![MoveAction::Unload(land)], carrier, Default::default()).expect("combat unload announce move")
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

impl<'a> UnitStack<'a> {
    pub fn new(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16) -> Self {
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities: AbilityState::for_unit(unit),
        }
    }

    pub fn with_abilities(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, abilities: AbilityState<'a>) -> Self {
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities,
        }
    }

    pub fn with_cargo(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, cargo: UnitStacks<'a>) -> Self {
        let mut abilities = AbilityState::for_unit(unit);
        abilities.cargo = Some(cargo);
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities,
        }
    }

    pub fn with_fuel(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, fuel: u16) -> Self {
        let mut abilities = AbilityState::for_unit(unit);
        abilities.fuel = Some(fuel);
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities,
        }
    }
}
