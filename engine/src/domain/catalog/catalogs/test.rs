//! Shared 1942 2e catalog values for tests.
//!
//! Combat stats and abilities match `config/components/1942/base.json`. Cargo / support filters that
//! point at other unit ids assume the usual test ordering (infantry is id 0 unless a helper
//! takes an explicit id).
//!
//! Catalog wire types are [`LazyLock`] [`NamedUnit`] / alliance / power values — pass
//! `&UNIT_INFANTRY` into [`crate::domain::ruleset::test::IntoRulesetUnit`].

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Structure, Territory, TerritoryKind, Unit, UnitAbility, UnitAbilitySupportStat,
    UnitAbilityTag, UnitDomain, UnitFilter, UnitFilterInclude,
};
use crate::domain::catalog::ids::test::{ALLIES, AXIS, DESTROYER, FIGHTER, INFANTRY, TRANSPORT};
use crate::domain::catalog::{TerritoryDef, TerritoryId};
use crate::domain::ruleset::ValidateError;

use super::Catalogs;

/// Forced d6 that hits any unit with attack or defense ≥ 1.
pub const HIT: u8 = 1;
/// Forced d6 that misses every unit (above any catalog threshold).
pub const MISS: u8 = 6;

pub static ALLIANCE_AXIS: LazyLock<Alliance> = LazyLock::new(|| Alliance::new());
pub static ALLIANCE_ALLIES: LazyLock<Alliance> = LazyLock::new(|| Alliance::new());

pub static POWER_RED: LazyLock<Power> = LazyLock::new(|| power_red(20));
pub static POWER_BLUE: LazyLock<Power> = LazyLock::new(|| power_blue(20));

pub fn power_red(starting_ipc: u16) -> Power {
    Power::new(AXIS, starting_ipc)
}

pub fn power_blue(starting_ipc: u16) -> Power {
    Power::new(ALLIES, starting_ipc)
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

pub fn named_alliances_axis() -> Vec<(&'static str, Alliance)> {
    vec![("Axis", ALLIANCE_AXIS.clone())]
}

pub fn named_alliances_axis_allies() -> Vec<(&'static str, Alliance)> {
    vec![("Axis", ALLIANCE_AXIS.clone()), ("Allies", ALLIANCE_ALLIES.clone())]
}

pub fn named_powers_red() -> Vec<(&'static str, Power)> {
    vec![("Red", POWER_RED.clone())]
}

pub fn named_powers_red_blue() -> Vec<(&'static str, Power)> {
    vec![("Red", POWER_RED.clone()), ("Blue", POWER_BLUE.clone())]
}

pub static UNIT_INFANTRY: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Infantry",
    unit: Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
});

pub static UNIT_ARTILLERY: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Artillery",
    unit: Unit::new(
        UnitDomain::Land,
        CombatStats::new(2, 2, 1, 4),
        HitConstraint::Any,
        [UnitAbility::support(
            UnitAbilitySupportStat::Attack,
            1,
            1,
            UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
        )],
    ),
});

pub static UNIT_TANK: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Tank",
    unit: Unit::new(
        UnitDomain::Land,
        CombatStats::new(3, 3, 2, 6),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::Blitz)],
    ),
});

pub static UNIT_AAA: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Antiaircraft Artillery",
    unit: Unit::new(
        UnitDomain::Land,
        CombatStats::new(0, 0, 1, 5),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
    ),
});

pub static UNIT_FIGHTER: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Fighter",
    unit: Unit::new(UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, []),
});

pub static UNIT_BOMBER: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Bomber",
    unit: Unit::new(
        UnitDomain::Air,
        CombatStats::new(4, 1, 6, 12),
        HitConstraint::Any,
        [UnitAbilityTag::StrategicBomber.into()],
    ),
});

pub static UNIT_TRANSPORT: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Transport",
    unit: transport_unit(),
});

pub static UNIT_SUBMARINE: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Submarine",
    unit: Unit::new(
        UnitDomain::Sea,
        CombatStats::new(2, 1, 2, 6),
        HitConstraint::Sea,
        [
            UnitAbility::named(UnitAbilityTag::Submersible).suppressed(UnitAbilityTag::AntiSubmarine),
            UnitAbility::named(UnitAbilityTag::FirstStrike).suppressed(UnitAbilityTag::AntiSubmarine),
            UnitAbility::named(UnitAbilityTag::Passive),
            UnitAbility::named(UnitAbilityTag::SubnauticalMovement).suppressed(UnitAbilityTag::AntiSubmarine),
        ],
    ),
});

pub static UNIT_DESTROYER: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Destroyer",
    unit: Unit::new(
        UnitDomain::Sea,
        CombatStats::new(2, 2, 2, 8),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::AntiSubmarine)],
    ),
});

pub static UNIT_CRUISER: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Cruiser",
    unit: Unit::new(UnitDomain::Sea, CombatStats::new(3, 3, 2, 12), HitConstraint::Any, [UnitAbility::bombard(3)]),
});

pub static UNIT_CARRIER: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Aircraft Carrier",
    unit: carrier_for_fighter(FIGHTER),
});

pub static UNIT_BATTLESHIP: LazyLock<NamedUnit> = LazyLock::new(|| NamedUnit {
    name: "Battleship",
    unit: battleship_with_bombard(4),
});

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

fn battleship_with_bombard(bombard_attack: u16) -> Unit {
    Unit::new(
        UnitDomain::Sea,
        CombatStats::new(4, 4, 2, 20),
        HitConstraint::Any,
        [UnitAbility::bombard(bombard_attack), UnitAbility::named(UnitAbilityTag::SustainDamage)],
    )
}

/// Wire unit plus display name for test catalogs.
#[derive(Clone, Debug)]
pub struct NamedUnit {
    pub name: &'static str,
    pub unit: Unit,
}

/// Standard test catalog units keyed by id constants in [`crate::domain::catalog::ids::test`].
///
/// Note: [`crate::domain::catalog::ids::test::BOMBER`] shares the same id as [`FIGHTER`]; pass a [`NamedUnit`] for bombers.
pub fn catalog_unit(id: u16) -> NamedUnit {
    match id {
        INFANTRY => UNIT_INFANTRY.clone(),
        FIGHTER => UNIT_FIGHTER.clone(),
        TRANSPORT => UNIT_TRANSPORT.clone(),
        DESTROYER => UNIT_DESTROYER.clone(),
        other => panic!("unknown catalog unit id {other}"),
    }
}

/// Static land territory stub for unit tests that have no catalogs (battle-order tables, etc.).
pub fn stub_land_territory(id: u16) -> TerritoryDef<'static> {
    let wire = Box::leak(Box::new(Territory::land(0, 0u16)));
    TerritoryDef::from_parts(TerritoryId::new(id), TerritoryKind::Land, None, 0, &[], wire)
}

impl Catalogs {
    /// Build catalogs from dense insertion-order vectors (ids `0..n-1`).
    pub fn from_parts(
        alliances: Vec<Alliance>,
        powers: Vec<Power>,
        units: Vec<Unit>,
        territories: Vec<Territory>,
        structures: Vec<Structure>,
    ) -> Result<Self, Vec<ValidateError>> {
        Self::from_maps(
            indexed_map(alliances),
            indexed_map(powers),
            indexed_map(units),
            indexed_map(territories),
            indexed_map(structures),
        )
    }
}

fn indexed_map<Id, T>(items: Vec<T>) -> BTreeMap<Id, T>
where
    Id: From<u16> + Ord,
{
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let id = u16::try_from(index).expect("catalog exceeds u16::MAX");
            (Id::from(id), item)
        })
        .collect()
}
