use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
use crate::domain::api::openapi_gen::GameConfig;
use crate::domain::catalog::test::{
    BLUE, BOMBER, HOME_A, HOME_B, HOME_C, INFANTRY, RED, UNIT_AAA, UNIT_BOMBER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis,
    alliances_axis_allies, carrier_for_fighter, powers_red, powers_red_blue,
};
use crate::domain::catalog::{TerritoryId, UnitId};
use crate::domain::structure::test::industrial_complex;

use super::{GameConfigBuilder, red_blue, red_blue_channel, red_land_sea, red_solo};

pub fn two_land_config() -> GameConfig {
    red_solo().name("two-land").stack(HOME_A, wire_stack_new(RED, INFANTRY, 3)).expect_build("two-land ruleset")
}

pub fn two_land_red_vs_blue_config() -> GameConfig {
    red_blue().name("two-land-red-blue").stack(HOME_A, wire_stack_new(RED, INFANTRY, 3)).expect_build("two-land-red-blue ruleset")
}

pub fn air_fuel_red_vs_blue_config() -> GameConfig {
    red_blue()
        .name("air-fuel-red-blue")
        .clear_units()
        .units([&UNIT_FIGHTER, &UNIT_INFANTRY])
        .stack(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))
        .stack(HOME_B, wire_stack_new(BLUE, 1u16, 1))
        .expect_build("air-fuel-red-blue ruleset")
}

pub fn air_fuel_empty_enemy_b_config() -> GameConfig {
    red_blue()
        .name("air-fuel-empty-enemy-b")
        .clear_units()
        .unit(&UNIT_FIGHTER)
        .stack(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))
        .expect_build("air-fuel-empty-enemy-b ruleset")
}

pub fn air_fuel_config() -> GameConfig {
    red_solo().name("air-fuel").clear_units().unit(&UNIT_FIGHTER).stack(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4)).expect_build("air-fuel ruleset")
}

pub fn air_assault_linear_config(fuel: u16) -> GameConfig {
    const AIR_FIGHTER: UnitId = UnitId(0);
    const BLUE_INFANTRY: UnitId = UnitId(1);
    red_blue_channel()
        .name("air-assault-linear")
        .units([&UNIT_FIGHTER, &UNIT_INFANTRY])
        .stack(HOME_A, wire_stack_aircraft(RED, AIR_FIGHTER, 1, fuel))
        .stack(HOME_C, wire_stack_new(BLUE, BLUE_INFANTRY, 1))
        .expect_build("air-assault-linear ruleset")
}

pub fn air_sea_landing_config() -> GameConfig {
    const AIR_FIGHTER: UnitId = UnitId(0);
    const CARRIER: UnitId = UnitId(1);
    const HOSTILE_TRANSPORT: u16 = 2;
    const BLUE_INFANTRY: UnitId = UnitId(3);
    red_blue_channel()
        .name("air-sea-landing")
        .unit(&UNIT_FIGHTER)
        .unit(carrier_for_fighter(0u16))
        .unit(&UNIT_TRANSPORT)
        .unit(&UNIT_INFANTRY)
        .stacks([
            (HOME_A, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
            (TerritoryId(1), wire_stack_carrier(RED, CARRIER, Vec::new())),
            (TerritoryId(1), wire_stack_carrier(BLUE, HOSTILE_TRANSPORT, Vec::new())),
            (HOME_C, wire_stack_new(BLUE, BLUE_INFANTRY, 1)),
        ])
        .expect_build("air-sea-landing ruleset")
}

pub fn acc_range_landing_config() -> GameConfig {
    const SEA_A: u16 = 0;
    const SEA_B: u16 = 1;
    const SEA_C: u16 = 2;
    const AIR_FIGHTER: UnitId = UnitId(0);
    const CARRIER: UnitId = UnitId(1);
    GameConfigBuilder::new("acc-range-landing")
        .alliances(alliances_axis())
        .powers(powers_red())
        .seas(3)
        .unit(&UNIT_FIGHTER)
        .unit(carrier_for_fighter(AIR_FIGHTER))
        .edges([(SEA_A, SEA_B), (SEA_B, SEA_C)])
        .stack(SEA_A, wire_stack_carrier(RED, CARRIER, Vec::new()))
        .expect_build("acc-range-landing ruleset")
}

pub fn contested_land_config() -> GameConfig {
    red_blue()
        .name("contested")
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 2)), (HOME_A, wire_stack_new(BLUE, INFANTRY, 1))])
        .expect_build("contested land ruleset")
}

fn red_blue_with_ic_ipc() -> GameConfigBuilder {
    GameConfigBuilder::new("red-blue-ic")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .land(3, RED)
        .land(2, BLUE)
        .edge(HOME_A, HOME_B)
        .unit(&UNIT_INFANTRY)
        .structure(industrial_complex())
}

pub fn sbr_config() -> GameConfig {
    // AAA catalog entry supplies facility AA `aaa_fire` (not placed on the board).
    red_blue_with_ic_ipc()
        .name("sbr")
        .units([&UNIT_BOMBER, &UNIT_AAA])
        .stack(HOME_A, wire_stack_new(RED, BOMBER, 1))
        .structure_at(HOME_B, 0u16)
        .expect_build("sbr ruleset")
}

/// Bomber (id 1) + fighter escort/interceptor (id 2) on adjacent homes with an IC on B.
/// AAA (id 3) is catalog-only for facility AA threshold.
pub fn sbr_escorts_config() -> GameConfig {
    const SBR_BOMBER: u16 = 1;
    const SBR_FIGHTER: UnitId = UnitId(2);
    red_blue_with_ic_ipc()
        .name("sbr-escorts")
        .units([UNIT_BOMBER.clone(), UNIT_FIGHTER.clone(), UNIT_AAA.clone()])
        .stacks([
            (HOME_A, wire_stack_new(RED, SBR_BOMBER, 1)),
            (HOME_A, wire_stack_new(RED, SBR_FIGHTER, 1)),
            (HOME_B, wire_stack_new(BLUE, SBR_FIGHTER, 2)),
        ])
        .structure_at(HOME_B, 0u16)
        .expect_build("sbr escorts ruleset")
}

pub fn split_bomber_config() -> GameConfig {
    red_blue_with_ic_ipc()
        .name("split-bomber")
        .units([&UNIT_BOMBER, &UNIT_AAA])
        .stacks([(HOME_A, wire_stack_new(RED, BOMBER, 2)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))])
        .structure_at(HOME_B, 0u16)
        .expect_build("split bomber ruleset")
}

pub fn transport_config() -> GameConfig {
    GameConfigBuilder::new("transport-load")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .land(1, RED)
        .sea()
        .land(1, RED)
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .edges([(HOME_A, TerritoryId(1)), (TerritoryId(1), HOME_C)])
        .stacks([
            (HOME_A, wire_stack_new(RED, 0u16, 1)),
            (TerritoryId(1), wire_stack_carrier(RED, 1u16, Vec::new())),
        ])
        .expect_build("transport ruleset")
}

pub fn carrier_sea_setup_with_fighter_in_cargo(fuel: u16) -> GameConfig {
    const AIR_FIGHTER: UnitId = UnitId(0);
    const CARRIER: UnitId = UnitId(1);
    red_land_sea()
        .name("carrier-fighter-cargo")
        .unit(&UNIT_FIGHTER)
        .unit(carrier_for_fighter(AIR_FIGHTER))
        .stack(
            1u16,
            wire_stack_carrier(RED, CARRIER, unit_stacks_single(wire_stack_aircraft(RED, AIR_FIGHTER, 1, fuel))),
        )
        .expect_build("carrier-fighter-cargo ruleset")
}
