use crate::domain::api::convert::{wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
use crate::domain::loaded::LoadedRuleset;

use super::ids::{BLUE, BOMBER, HOME_A, HOME_B, HOME_C, INFANTRY, RED};
use super::ruleset_builder::{RulesetBuilder, red_blue, red_blue_channel, red_solo};
use super::structures::industrial_complex;
use super::units::{bomber_unit, cargo_layout_for_infantry, carrier_for_fighter, fighter_unit, infantry_unit, transport};

pub fn two_land_loaded() -> LoadedRuleset {
    red_solo().name("two-land").stack(HOME_A, wire_stack_new(RED, INFANTRY, 3)).expect_build("two-land ruleset")
}

pub fn two_land_red_vs_blue_loaded() -> LoadedRuleset {
    red_blue().name("two-land-red-blue").stack(HOME_A, wire_stack_new(RED, INFANTRY, 3)).expect_build("two-land-red-blue ruleset")
}

pub fn air_fuel_red_vs_blue_loaded() -> LoadedRuleset {
    red_blue()
        .name("air-fuel-red-blue")
        .clear_units()
        .units([
            Unit::new("Fighter", UnitDomain::Air, CombatStats::new(6, 4, 4, 10), HitConstraint::NonSubmersible, []),
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 0, 1, 3), HitConstraint::Any, []),
        ])
        .stack(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))
        .stack(HOME_B, wire_stack_new(BLUE, 1u16, 1))
        .expect_build("air-fuel-red-blue ruleset")
}

pub fn air_fuel_empty_enemy_b_loaded() -> LoadedRuleset {
    red_blue()
        .name("air-fuel-empty-enemy-b")
        .clear_units()
        .unit(Unit::new(
            "Fighter",
            UnitDomain::Air,
            CombatStats::new(3, 4, 4, 10),
            HitConstraint::NonSubmersible,
            [],
        ))
        .stack(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))
        .expect_build("air-fuel-empty-enemy-b ruleset")
}

pub fn air_fuel_loaded() -> LoadedRuleset {
    red_solo()
        .name("air-fuel")
        .clear_units()
        .unit(Unit::new(
            "Fighter",
            UnitDomain::Air,
            CombatStats::new(3, 4, 4, 10),
            HitConstraint::NonSubmersible,
            [],
        ))
        .stack(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))
        .expect_build("air-fuel ruleset")
}

pub fn air_assault_linear_loaded(fuel: u16) -> LoadedRuleset {
    const AIR_FIGHTER: u16 = 0;
    const BLUE_INFANTRY: u16 = 1;
    red_blue_channel()
        .name("air-assault-linear")
        .units([fighter_unit(), infantry_unit()])
        .stack(HOME_A, wire_stack_aircraft(RED, AIR_FIGHTER, 1, fuel))
        .stack(HOME_C, wire_stack_new(BLUE, BLUE_INFANTRY, 1))
        .expect_build("air-assault-linear ruleset")
}

pub fn air_sea_landing_loaded() -> LoadedRuleset {
    const AIR_FIGHTER: u16 = 0;
    const CARRIER: u16 = 1;
    const HOSTILE_TRANSPORT: u16 = 2;
    const BLUE_INFANTRY: u16 = 3;
    red_blue_channel()
        .name("air-sea-landing")
        .units([fighter_unit(), carrier_for_fighter(0), transport(), infantry_unit()])
        .stacks([
            (HOME_A, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
            (1, wire_stack_carrier(RED, CARRIER, Vec::new())),
            (1, wire_stack_carrier(BLUE, HOSTILE_TRANSPORT, Vec::new())),
            (HOME_C, wire_stack_new(BLUE, BLUE_INFANTRY, 1)),
        ])
        .expect_build("air-sea-landing ruleset")
}

pub fn acc_range_landing_loaded() -> LoadedRuleset {
    const SEA_A: u16 = 0;
    const SEA_B: u16 = 1;
    const SEA_C: u16 = 2;
    const AIR_FIGHTER: u16 = 0;
    const CARRIER: u16 = 1;
    RulesetBuilder::new("acc-range-landing")
        .alliances_axis_only()
        .power_red_only()
        .seas(["Sea A", "Sea B", "Sea C"])
        .units([fighter_unit(), carrier_for_fighter(AIR_FIGHTER)])
        .edges([(SEA_A, SEA_B), (SEA_B, SEA_C)])
        .stack(SEA_A, wire_stack_carrier(RED, CARRIER, Vec::new()))
        .expect_build("acc-range-landing ruleset")
}

pub fn contested_land_loaded() -> LoadedRuleset {
    red_blue()
        .name("contested")
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 2)), (HOME_A, wire_stack_new(BLUE, INFANTRY, 1))])
        .expect_build("contested land ruleset")
}

fn red_blue_with_ic_ipc() -> RulesetBuilder {
    RulesetBuilder::new("red-blue-ic")
        .alliances_axis_allies()
        .powers_red_blue()
        .land("Home A", 3, RED)
        .land("Home B", 2, BLUE)
        .edge(HOME_A, HOME_B)
        .unit(infantry_unit())
        .structure(industrial_complex())
}

pub fn sbr_ruleset() -> LoadedRuleset {
    red_blue_with_ic_ipc().name("sbr").unit(bomber_unit()).stack(HOME_A, wire_stack_new(RED, BOMBER, 1)).structure_at(HOME_B, 0).expect_build("sbr ruleset")
}

pub fn split_bomber_ruleset() -> LoadedRuleset {
    red_blue_with_ic_ipc()
        .name("split-bomber")
        .unit(bomber_unit())
        .stacks([(HOME_A, wire_stack_new(RED, BOMBER, 2)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))])
        .structure_at(HOME_B, 0)
        .expect_build("split bomber ruleset")
}

pub fn transport_ruleset() -> LoadedRuleset {
    RulesetBuilder::new("transport-load")
        .alliances_axis_allies()
        .powers_red_blue()
        .land("Shore", 1, RED)
        .sea("Sea")
        .land("Beach", 1, RED)
        .units([
            infantry_unit(),
            Unit::new(
                "Transport",
                UnitDomain::Sea,
                CombatStats::new(0, 0, 2, 7),
                HitConstraint::Any,
                [
                    UnitAbility::named(UnitAbilityTag::LastCasualty),
                    UnitAbility::named(UnitAbilityTag::MoveLoading),
                    UnitAbility::named(UnitAbilityTag::Passive),
                    UnitAbility::cargo([cargo_layout_for_infantry()]),
                ],
            ),
        ])
        .edges([(HOME_A, 1), (1, HOME_C)])
        .stacks([(HOME_A, wire_stack_new(RED, 0u16, 1)), (1, wire_stack_carrier(RED, 1u16, Vec::new()))])
        .expect_build("transport ruleset")
}
