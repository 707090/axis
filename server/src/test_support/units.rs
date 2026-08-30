use crate::domain::api::convert::{unit_stacks_single, wire_stack_aircraft, wire_stack_new};
use crate::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CargoUnitFilter, CargoUnitFilterInclude, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag,
    UnitDomain,
};
use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
use crate::domain::loaded::LoadedRuleset;
use crate::domain::state::GameState;

use super::ids::{ALLIES, AXIS, BLUE, FIGHTER, INFANTRY, RED};

pub fn cargo_layout_for_infantry() -> CargoLayout {
    CargoLayout {
        slots: vec![CargoSlot {
            min: 0,
            max: 2,
            filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include: vec![INFANTRY] }),
        }],
    }
}

pub fn transport() -> Unit {
    Unit::new(
        "Transport",
        UnitDomain::Sea,
        CombatStats::new(0, 0, 2, 7),
        HitConstraint::Any,
        [
            UnitAbility::named(UnitAbilityTag::LastCasualty),
            UnitAbility::named(UnitAbilityTag::Passive),
            UnitAbility::cargo(vec![cargo_layout_for_infantry()]),
        ],
    )
}

pub fn fighter_unit() -> Unit {
    Unit::new("Fighter", UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::NonSubmersible, [])
}

pub fn infantry_unit() -> Unit {
    Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])
}

pub fn carrier_for_fighter(fighter_id: u16) -> Unit {
    Unit::new(
        "Carrier",
        UnitDomain::Sea,
        CombatStats::new(1, 2, 2, 14),
        HitConstraint::Any,
        [UnitAbility::cargo([CargoLayout {
            slots: vec![CargoSlot {
                min: 0,
                max: 2,
                filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include: vec![fighter_id] }),
            }],
        }])],
    )
}

pub fn carrier_unit() -> Unit {
    carrier_for_fighter(FIGHTER)
}

pub fn carrier_sea_setup_with_fighter_in_cargo(fuel: u16) -> LoadedRuleset {
    const RED_HOME: u16 = 0;
    const CHANNEL: u16 = 1;
    const AIR_FIGHTER: u16 = 0;
    const CARRIER: u16 = 1;
    LoadedRuleset::from_parts(
        "carrier-fighter-cargo",
        vec![Alliance::new("Axis")],
        vec![Power::new("Red", AXIS, 20)],
        vec![fighter_unit(), carrier_for_fighter(AIR_FIGHTER)],
        vec![Territory::land("Red Home", 2, RED), Territory::sea("Channel")],
        vec![],
        vec![(RED_HOME, CHANNEL)],
        vec![(
            CHANNEL,
            crate::domain::api::convert::wire_stack_carrier(RED, CARRIER, unit_stacks_single(wire_stack_aircraft(RED, AIR_FIGHTER, 1, fuel))),
        )],
        Vec::<(u16, u16)>::new(),
    )
    .expect("carrier-fighter-cargo ruleset")
}

pub fn red_fighter_fuel(state: &GameState<'_>, territory: u16) -> Option<u16> {
    state
        .stacks_in(TerritoryId::new(territory))
        .iter()
        .find(|s| s.power.id == PowerId::new(RED) && s.unit.domain == UnitDomain::Air)
        .and_then(|s| s.abilities.fuel)
}

pub fn air_fuel_in_carrier_cargo(state: &GameState<'_>, territory: u16) -> Option<u16> {
    state.stacks_in(TerritoryId::new(territory)).iter().find_map(|stack| {
        stack.abilities.cargo.as_ref().and_then(|cargo| cargo.iter().find(|unit| unit.unit.domain == UnitDomain::Air).and_then(|unit| unit.abilities.fuel))
    })
}

pub fn air_fuel_on_map(state: &GameState<'_>, territory: u16) -> Option<u16> {
    state.stacks_in(TerritoryId::new(territory)).iter().find(|stack| stack.unit.domain == UnitDomain::Air).and_then(|stack| stack.abilities.fuel)
}
