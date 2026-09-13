use crate::domain::api::convert::{unit_stacks_single, wire_stack_aircraft};
use crate::domain::api::loaded::LoadedRuleset;
use crate::domain::api::openapi_gen::{
    CargoLayout, CargoSlot, CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter, UnitFilterInclude,
};
use crate::domain::catalog::{PowerId, TerritoryId};
use crate::domain::state::GameState;

use super::ids::{DESTROYER, FIGHTER, INFANTRY, RED, TRANSPORT};

pub fn cargo_layout_for_infantry() -> CargoLayout {
    CargoLayout {
        slots: vec![CargoSlot {
            min: 0,
            max: 2,
            filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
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
    Unit::new("Fighter", UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, [])
}

pub fn infantry_unit() -> Unit {
    Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])
}

pub fn destroyer_unit() -> Unit {
    Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, [])
}

pub fn battleship_unit() -> Unit {
    battleship_unit_with_bombard(4)
}

pub fn battleship_unit_with_bombard(bombard_attack: u16) -> Unit {
    Unit::new(
        "Battleship",
        UnitDomain::Sea,
        CombatStats::new(4, 4, 2, 20),
        HitConstraint::Any,
        [UnitAbility::bombard(bombard_attack)],
    )
}

pub fn bomber_unit() -> Unit {
    Unit::new(
        "Bomber",
        UnitDomain::Air,
        CombatStats::new(4, 1, 6, 12),
        HitConstraint::Air,
        [UnitAbilityTag::StrategicBomber.into()],
    )
}

/// Standard test catalog units keyed by id constants in [`super::ids`].
///
/// Note: [`super::ids::BOMBER`] shares the same id as [`FIGHTER`]; pass a [`Unit`] for bombers.
pub fn catalog_unit(id: u16) -> Unit {
    match id {
        INFANTRY => infantry_unit(),
        FIGHTER => fighter_unit(),
        TRANSPORT => transport(),
        DESTROYER => destroyer_unit(),
        other => panic!("unknown catalog unit id {other}"),
    }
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
                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![fighter_id] }),
            }],
        }])],
    )
}

pub fn carrier_unit() -> Unit {
    carrier_for_fighter(FIGHTER)
}

pub fn carrier_sea_setup_with_fighter_in_cargo(fuel: u16) -> LoadedRuleset {
    use super::ruleset_builder::red_land_sea;

    const AIR_FIGHTER: u16 = 0;
    const CARRIER: u16 = 1;
    red_land_sea()
        .name("carrier-fighter-cargo")
        .unit(fighter_unit())
        .unit(carrier_for_fighter(AIR_FIGHTER))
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
