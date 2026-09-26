//! Shared 1942 2e catalog values for tests.
//!
//! Combat stats and abilities match `engine/config/aa_1942.json`. Cargo / support filters that
//! point at other unit ids assume the usual test ordering (infantry is id 0 unless a helper
//! takes an explicit id).
//!
//! [`Unit`], [`Alliance`], and [`Power`] are not `const`-constructible (they own `String`s), so
//! these are [`LazyLock`] values — clone them into a ruleset (or pass `&UNIT_INFANTRY` into
//! [`super::IntoRulesetUnit`]).

use std::sync::LazyLock;

use crate::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Unit, UnitAbility, UnitAbilitySupportStat, UnitAbilityTag, UnitDomain, UnitFilter,
    UnitFilterInclude,
};

use super::ids::{ALLIES, AXIS, FIGHTER, INFANTRY};

/// Forced d6 that hits any unit with attack or defense ≥ 1.
pub const HIT: u8 = 1;
/// Forced d6 that misses every unit (above any catalog threshold).
pub const MISS: u8 = 6;

pub static ALLIANCE_AXIS: LazyLock<Alliance> = LazyLock::new(|| Alliance::new("Axis"));
pub static ALLIANCE_ALLIES: LazyLock<Alliance> = LazyLock::new(|| Alliance::new("Allies"));

pub static POWER_RED: LazyLock<Power> = LazyLock::new(|| power_red(20));
pub static POWER_BLUE: LazyLock<Power> = LazyLock::new(|| power_blue(20));

pub fn power_red(starting_ipc: u16) -> Power {
    Power::new("Red", AXIS, starting_ipc)
}

pub fn power_blue(starting_ipc: u16) -> Power {
    Power::new("Blue", ALLIES, starting_ipc)
}

pub fn alliances_axis() -> Vec<Alliance> {
    vec![ALLIANCE_AXIS.clone()]
}

pub fn alliances_axis_allies() -> Vec<Alliance> {
    vec![ALLIANCE_AXIS.clone(), ALLIANCE_ALLIES.clone()]
}

pub fn powers_red() -> Vec<Power> {
    vec![POWER_RED.clone()]
}

pub fn powers_red_blue() -> Vec<Power> {
    vec![POWER_RED.clone(), POWER_BLUE.clone()]
}

pub static UNIT_INFANTRY: LazyLock<Unit> = LazyLock::new(|| Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []));

pub static UNIT_ARTILLERY: LazyLock<Unit> = LazyLock::new(|| {
    Unit::new(
        "Artillery",
        UnitDomain::Land,
        CombatStats::new(2, 2, 1, 4),
        HitConstraint::Any,
        [UnitAbility::support(
            UnitAbilitySupportStat::Attack,
            1,
            1,
            UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
        )],
    )
});

pub static UNIT_TANK: LazyLock<Unit> = LazyLock::new(|| {
    Unit::new(
        "Tank",
        UnitDomain::Land,
        CombatStats::new(3, 3, 2, 6),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::Blitz)],
    )
});

pub static UNIT_AAA: LazyLock<Unit> = LazyLock::new(|| {
    Unit::new(
        "Antiaircraft Artillery",
        UnitDomain::Land,
        CombatStats::new(0, 0, 1, 5),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
    )
});

pub static UNIT_FIGHTER: LazyLock<Unit> = LazyLock::new(|| {
    Unit::new(
        "Fighter",
        UnitDomain::Air,
        CombatStats::new(3, 4, 4, 10),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::BomberEscort)],
    )
});

pub static UNIT_BOMBER: LazyLock<Unit> = LazyLock::new(|| {
    Unit::new(
        "Bomber",
        UnitDomain::Air,
        CombatStats::new(4, 1, 6, 12),
        HitConstraint::Any,
        [UnitAbilityTag::StrategicBomber.into()],
    )
});

pub static UNIT_TRANSPORT: LazyLock<Unit> = LazyLock::new(transport_unit);

pub static UNIT_SUBMARINE: LazyLock<Unit> = LazyLock::new(|| {
    Unit::new(
        "Submarine",
        UnitDomain::Sea,
        CombatStats::new(2, 1, 2, 6),
        HitConstraint::Sea,
        [
            UnitAbility::named(UnitAbilityTag::Submersible).suppressed(UnitAbilityTag::AntiSubmarine),
            UnitAbility::named(UnitAbilityTag::FirstStrike).suppressed(UnitAbilityTag::AntiSubmarine),
            UnitAbility::named(UnitAbilityTag::Passive),
            UnitAbility::named(UnitAbilityTag::SubnauticalMovement).suppressed(UnitAbilityTag::AntiSubmarine),
        ],
    )
});

pub static UNIT_DESTROYER: LazyLock<Unit> = LazyLock::new(|| {
    Unit::new(
        "Destroyer",
        UnitDomain::Sea,
        CombatStats::new(2, 2, 2, 8),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::AntiSubmarine)],
    )
});

pub static UNIT_CRUISER: LazyLock<Unit> = LazyLock::new(|| {
    Unit::new(
        "Cruiser",
        UnitDomain::Sea,
        CombatStats::new(3, 3, 2, 12),
        HitConstraint::Any,
        [UnitAbility::bombard(3)],
    )
});

pub static UNIT_CARRIER: LazyLock<Unit> = LazyLock::new(|| carrier_for_fighter(FIGHTER));

pub static UNIT_BATTLESHIP: LazyLock<Unit> = LazyLock::new(|| battleship_with_bombard(4));

fn transport_cargo_for_infantry() -> CargoLayout {
    CargoLayout {
        slots: vec![
            CargoSlot {
                min: 0,
                max: 1,
                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
            },
            CargoSlot {
                min: 0,
                max: 1,
                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
            },
        ],
    }
}

fn transport_unit() -> Unit {
    Unit::new(
        "Transport",
        UnitDomain::Sea,
        CombatStats::new(0, 0, 2, 7),
        HitConstraint::Any,
        [
            UnitAbility::named(UnitAbilityTag::LastCasualty),
            UnitAbility::named(UnitAbilityTag::MoveLoading),
            UnitAbility::named(UnitAbilityTag::Passive),
            UnitAbility::cargo(vec![transport_cargo_for_infantry()]),
        ],
    )
}

pub fn carrier_for_fighter(fighter_id: u16) -> Unit {
    Unit::new(
        "Aircraft Carrier",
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

pub(super) fn battleship_with_bombard(bombard_attack: u16) -> Unit {
    Unit::new(
        "Battleship",
        UnitDomain::Sea,
        CombatStats::new(4, 4, 2, 20),
        HitConstraint::Any,
        [UnitAbility::bombard(bombard_attack), UnitAbility::named(UnitAbilityTag::SustainDamage)],
    )
}
