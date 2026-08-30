use crate::domain::api::convert::{unit_stacks_single, wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
use crate::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
use crate::domain::loaded::LoadedRuleset;

use super::ids::{ALLIES, AXIS, BLUE, BOMBER, HOME_A, HOME_B, INFANTRY, RED};
use super::structures::industrial_complex;
use super::units::{carrier_for_fighter, fighter_unit, infantry_unit, transport};

pub fn two_land_loaded() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "two-land",
        vec![Alliance::new("Axis")],
        vec![Power::new("Red", AXIS, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, RED)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("two-land ruleset")
}

pub fn two_land_red_vs_blue_loaded() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "two-land-red-blue",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("two-land-red-blue ruleset")
}

pub fn air_fuel_red_vs_blue_loaded() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "air-fuel-red-blue",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Fighter", UnitDomain::Air, CombatStats::new(6, 4, 4, 10), HitConstraint::NonSubmersible, []),
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 0, 1, 3), HitConstraint::Any, []),
        ],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4)), (HOME_B, wire_stack_new(BLUE, 1u16, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("air-fuel-red-blue ruleset")
}

pub fn air_fuel_empty_enemy_b_loaded() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "air-fuel-empty-enemy-b",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new(
            "Fighter",
            UnitDomain::Air,
            CombatStats::new(3, 4, 4, 10),
            HitConstraint::NonSubmersible,
            [],
        )],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("air-fuel-empty-enemy-b ruleset")
}

pub fn air_fuel_loaded() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "air-fuel",
        vec![Alliance::new("Axis")],
        vec![Power::new("Red", AXIS, 20)],
        vec![Unit::new(
            "Fighter",
            UnitDomain::Air,
            CombatStats::new(3, 4, 4, 10),
            HitConstraint::NonSubmersible,
            [],
        )],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, RED)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("air-fuel ruleset")
}

pub fn air_assault_linear_loaded(fuel: u16) -> LoadedRuleset {
    const RED_HOME: u16 = 0;
    const CHANNEL: u16 = 1;
    const BLUE_HOME: u16 = 2;
    const AIR_FIGHTER: u16 = 0;
    const BLUE_INFANTRY: u16 = 1;
    LoadedRuleset::from_parts(
        "air-assault-linear",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![fighter_unit(), infantry_unit()],
        vec![
            Territory::land("Red Home", 2, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Home", 2, BLUE),
        ],
        vec![],
        vec![(RED_HOME, CHANNEL), (CHANNEL, BLUE_HOME)],
        vec![
            (RED_HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, fuel)),
            (BLUE_HOME, wire_stack_new(BLUE, BLUE_INFANTRY, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("air-assault-linear ruleset")
}

pub fn air_sea_landing_loaded() -> LoadedRuleset {
    const RED_HOME: u16 = 0;
    const CHANNEL: u16 = 1;
    const BLUE_HOME: u16 = 2;
    const AIR_FIGHTER: u16 = 0;
    const CARRIER: u16 = 1;
    const HOSTILE_TRANSPORT: u16 = 2;
    const BLUE_INFANTRY: u16 = 3;
    LoadedRuleset::from_parts(
        "air-sea-landing",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![fighter_unit(), carrier_for_fighter(0), transport(), infantry_unit()],
        vec![
            Territory::land("Red Home", 2, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Home", 2, BLUE),
        ],
        vec![],
        vec![(RED_HOME, CHANNEL), (CHANNEL, BLUE_HOME)],
        vec![
            (RED_HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
            (CHANNEL, wire_stack_carrier(RED, CARRIER, Vec::new())),
            (CHANNEL, wire_stack_carrier(BLUE, HOSTILE_TRANSPORT, Vec::new())),
            (BLUE_HOME, wire_stack_new(BLUE, BLUE_INFANTRY, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("air-sea-landing ruleset")
}

pub fn acc_range_landing_loaded() -> LoadedRuleset {
    const SEA_A: u16 = 0;
    const SEA_B: u16 = 1;
    const SEA_C: u16 = 2;
    const AIR_FIGHTER: u16 = 0;
    const CARRIER: u16 = 1;
    LoadedRuleset::from_parts(
        "acc-range-landing",
        vec![Alliance::new("Axis")],
        vec![Power::new("Red", AXIS, 20)],
        vec![fighter_unit(), carrier_for_fighter(AIR_FIGHTER)],
        vec![Territory::sea("Sea A"), Territory::sea("Sea B"), Territory::sea("Sea C")],
        vec![],
        vec![(SEA_A, SEA_B), (SEA_B, SEA_C)],
        vec![(SEA_A, wire_stack_carrier(RED, CARRIER, Vec::new()))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("acc-range-landing ruleset")
}

pub fn contested_land_loaded() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "contested",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 2)), (HOME_A, wire_stack_new(BLUE, INFANTRY, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("contested land ruleset")
}

pub fn sbr_ruleset() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "sbr",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new(
                "Bomber",
                UnitDomain::Air,
                CombatStats::new(4, 1, 6, 12),
                HitConstraint::Air,
                [UnitAbilityTag::StrategicBomber.into()],
            ),
        ],
        vec![Territory::land("Home A", 3, RED), Territory::land("Home B", 2, BLUE)],
        vec![industrial_complex()],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, BOMBER, 1))],
        vec![(HOME_B, 0u16)],
    )
    .expect("sbr ruleset")
}

pub fn split_bomber_ruleset() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "split-bomber",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new(
                "Bomber",
                UnitDomain::Air,
                CombatStats::new(4, 1, 6, 12),
                HitConstraint::Air,
                [UnitAbilityTag::StrategicBomber.into()],
            ),
        ],
        vec![Territory::land("Home A", 3, RED), Territory::land("Home B", 2, BLUE)],
        vec![industrial_complex()],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, BOMBER, 2)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))],
        vec![(HOME_B, 0u16)],
    )
    .expect("split bomber ruleset")
}

pub fn transport_ruleset() -> LoadedRuleset {
    LoadedRuleset::from_parts(
        "transport-load",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new(
                "Transport",
                UnitDomain::Sea,
                CombatStats::new(0, 0, 2, 7),
                HitConstraint::Any,
                [
                    UnitAbility::named(UnitAbilityTag::LastCasualty),
                    UnitAbility::named(UnitAbilityTag::MoveLoading),
                    UnitAbility::named(UnitAbilityTag::Passive),
                    UnitAbility::cargo([super::units::cargo_layout_for_infantry()]),
                ],
            ),
        ],
        vec![Territory::land("Shore", 1, RED), Territory::sea("Sea"), Territory::land("Beach", 1, RED)],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16)],
        vec![(0u16, wire_stack_new(RED, 0u16, 1)), (1u16, wire_stack_carrier(RED, 1u16, Vec::new()))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("transport ruleset")
}
