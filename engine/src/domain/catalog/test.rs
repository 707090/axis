//! Shared 1942 2e catalog values for tests.
//!
//! Combat stats and abilities match `config/components/1942/base.json`. Cargo / support filters that
//! point at other unit ids assume the usual test ordering (infantry is id 0 unless a helper
//! takes an explicit id).
//!
//! Catalog wire types are [`LazyLock`] [`ApiUnit`] / alliance / power values — pass `&UNIT_INFANTRY`
//! into [`crate::domain::rules::test::IntoRulesetUnit`].

// --- id constants ---

use super::{AllianceId, CatalogStrings, NamedEntry, PowerId, Territory, TerritoryId, UnitId};

pub const AXIS: AllianceId = AllianceId(0);
pub const ALLIES: AllianceId = AllianceId(1);
pub const RED: PowerId = PowerId(0);
pub const BLUE: PowerId = PowerId(1);
pub const INFANTRY: UnitId = UnitId(0);
pub const FIGHTER: UnitId = UnitId(1);
pub const TRANSPORT: UnitId = UnitId(2);
pub const DESTROYER: UnitId = UnitId(3);
pub const BOMBER: UnitId = UnitId(1);
pub const CARGO_SHIP: UnitId = UnitId(1);
pub const EASTLAND: TerritoryId = TerritoryId(0);
pub const WESTLAND: TerritoryId = TerritoryId(1);
pub const NARROW_SEA: TerritoryId = TerritoryId(2);
pub const HOME_A: TerritoryId = TerritoryId(0);
pub const HOME_B: TerritoryId = TerritoryId(1);
pub const HOME_C: TerritoryId = TerritoryId(2);

// --- catalog fixtures ---

use crate::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, TerritoryKind, Unit as ApiUnit, UnitAbility, UnitAbilitySupportStat, UnitAbilityTag,
    UnitDomain, UnitFilter, UnitFilterInclude,
};
use std::collections::BTreeMap;
use std::sync::LazyLock;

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

pub fn alliances_axis() -> BTreeMap<AllianceId, Alliance> {
    BTreeMap::from([(AXIS, ALLIANCE_AXIS.clone())])
}

pub fn alliances_axis_allies() -> BTreeMap<AllianceId, Alliance> {
    BTreeMap::from([(AXIS, ALLIANCE_AXIS.clone()), (ALLIES, ALLIANCE_ALLIES.clone())])
}

pub fn powers_red() -> BTreeMap<PowerId, Power> {
    BTreeMap::from([(RED, POWER_RED.clone())])
}

pub fn powers_red_blue() -> BTreeMap<PowerId, Power> {
    BTreeMap::from([(RED, POWER_RED.clone()), (BLUE, POWER_BLUE.clone())])
}

pub static UNIT_INFANTRY: LazyLock<ApiUnit> = LazyLock::new(|| ApiUnit::new(UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []));

pub static UNIT_ARTILLERY: LazyLock<ApiUnit> = LazyLock::new(|| {
    ApiUnit::new(
        UnitDomain::Land,
        CombatStats::new(2, 2, 1, 4),
        HitConstraint::Any,
        [UnitAbility::support(
            UnitAbilitySupportStat::Attack,
            1,
            1,
            UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY.0] }),
        )],
    )
});

pub static UNIT_TANK: LazyLock<ApiUnit> = LazyLock::new(|| {
    ApiUnit::new(
        UnitDomain::Land,
        CombatStats::new(3, 3, 2, 6),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::Blitz)],
    )
});

pub static UNIT_AAA: LazyLock<ApiUnit> = LazyLock::new(|| {
    ApiUnit::new(
        UnitDomain::Land,
        CombatStats::new(0, 0, 1, 5),
        HitConstraint::Any,
        [
            UnitAbility::named(UnitAbilityTag::AntiAircraft),
            UnitAbility::named(UnitAbilityTag::NoCombatMovement),
        ],
    )
});

pub static UNIT_FIGHTER: LazyLock<ApiUnit> = LazyLock::new(|| {
    use crate::domain::api::openapi_gen::UnitAbilityStatAdjustmentStats;
    use crate::domain::tech::ids;
    ApiUnit::new(
        UnitDomain::Air,
        CombatStats::new(3, 4, 4, 10),
        HitConstraint::Any,
        [
            UnitAbility::named(UnitAbilityTag::BomberEscort),
            UnitAbility::named(UnitAbilityTag::BomberInterceptor),
            UnitAbility::stat_adjustment(UnitAbilityStatAdjustmentStats {
                attack: Some(1),
                defense: None,
                movement: None,
                cost: None,
            })
            .requiring_tech(ids::JET_FIGHTERS.get()),
            UnitAbility::stat_adjustment(UnitAbilityStatAdjustmentStats {
                attack: None,
                defense: None,
                movement: Some(1),
                cost: None,
            })
            .requiring_tech(ids::LONG_RANGE_AIRCRAFT.get()),
        ],
    )
});

pub static UNIT_BOMBER: LazyLock<ApiUnit> = LazyLock::new(|| {
    use crate::domain::api::openapi_gen::UnitAbilityStatAdjustmentStats;
    use crate::domain::tech::ids;
    ApiUnit::new(
        UnitDomain::Air,
        CombatStats::new(4, 1, 6, 12),
        HitConstraint::Any,
        [
            UnitAbilityTag::StrategicBomber.into(),
            UnitAbility::stat_adjustment(UnitAbilityStatAdjustmentStats {
                attack: None,
                defense: None,
                movement: Some(1),
                cost: None,
            })
            .requiring_tech(ids::LONG_RANGE_AIRCRAFT.get()),
        ],
    )
});

pub static UNIT_TRANSPORT: LazyLock<ApiUnit> = LazyLock::new(transport_unit);

pub static UNIT_SUBMARINE: LazyLock<ApiUnit> = LazyLock::new(|| {
    use crate::domain::api::openapi_gen::UnitAbilityStatAdjustmentStats;
    use crate::domain::tech::ids;
    ApiUnit::new(
        UnitDomain::Sea,
        CombatStats::new(2, 1, 2, 6),
        HitConstraint::Sea,
        [
            UnitAbility::named(UnitAbilityTag::Submersible).suppressed(UnitAbilityTag::AntiSubmarine),
            UnitAbility::named(UnitAbilityTag::FirstStrike).suppressed(UnitAbilityTag::AntiSubmarine),
            UnitAbility::named(UnitAbilityTag::Passive),
            UnitAbility::named(UnitAbilityTag::SubnauticalMovement).suppressed(UnitAbilityTag::AntiSubmarine),
            UnitAbility::stat_adjustment(UnitAbilityStatAdjustmentStats {
                attack: Some(1),
                defense: None,
                movement: None,
                cost: None,
            })
            .requiring_tech(ids::SUPER_SUBMARINES.get()),
        ],
    )
});

pub static UNIT_DESTROYER: LazyLock<ApiUnit> = LazyLock::new(|| {
    ApiUnit::new(
        UnitDomain::Sea,
        CombatStats::new(2, 2, 2, 8),
        HitConstraint::Any,
        [UnitAbility::named(UnitAbilityTag::AntiSubmarine)],
    )
});

pub static UNIT_CRUISER: LazyLock<ApiUnit> =
    LazyLock::new(|| ApiUnit::new(UnitDomain::Sea, CombatStats::new(3, 3, 2, 12), HitConstraint::Any, [UnitAbility::bombard(3)]));

pub static UNIT_CARRIER: LazyLock<ApiUnit> = LazyLock::new(|| carrier_for_fighter(FIGHTER));

pub static UNIT_BATTLESHIP: LazyLock<ApiUnit> = LazyLock::new(|| battleship_with_bombard(4));

fn transport_cargo_for_infantry() -> CargoLayout {
    CargoLayout {
        slots: vec![
            CargoSlot {
                min: 0,
                max: 1,
                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY.0] }),
            },
            CargoSlot {
                min: 0,
                max: 1,
                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY.0] }),
            },
        ],
    }
}

fn transport_unit() -> ApiUnit {
    ApiUnit::new(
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

pub fn carrier_for_fighter(fighter_id: impl Into<UnitId>) -> ApiUnit {
    let fighter_id = fighter_id.into().0;
    ApiUnit::new(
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

fn battleship_with_bombard(bombard_attack: u16) -> ApiUnit {
    ApiUnit::new(
        UnitDomain::Sea,
        CombatStats::new(4, 4, 2, 20),
        HitConstraint::Any,
        [UnitAbility::bombard(bombard_attack), UnitAbility::named(UnitAbilityTag::SustainDamage)],
    )
}

/// Standard test catalog units keyed by id constants in [`crate::domain::catalog::test`].
///
/// Note: [`crate::domain::catalog::test::BOMBER`] shares the same id as [`FIGHTER`]; pass
/// [`UNIT_BOMBER`] for bombers.
pub fn catalog_unit(id: impl Into<UnitId>) -> ApiUnit {
    match id.into() {
        INFANTRY => UNIT_INFANTRY.clone(),
        FIGHTER => UNIT_FIGHTER.clone(),
        TRANSPORT => UNIT_TRANSPORT.clone(),
        DESTROYER => UNIT_DESTROYER.clone(),
        other => panic!("unknown catalog unit id {}", other.0),
    }
}

/// Static land territory stub for unit tests that have no rules (battle-order tables, etc.).
pub fn stub_land_territory(id: impl Into<TerritoryId>) -> Territory {
    Territory {
        id: id.into(),
        kind: TerritoryKind::Land,
        original_owner: None,
        ipc_value: 0,
        traits: Default::default(),
    }
}

// --- string helpers ---

impl NamedEntry {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            abbrev: None,
        }
    }
}

impl CatalogStrings {
    pub fn insert_alliance(&mut self, id: impl Into<AllianceId>, name: impl Into<String>) {
        self.catalogs.alliances.additional_properties.insert(id.into().0.to_string(), NamedEntry::named(name));
    }

    pub fn insert_power(&mut self, id: impl Into<PowerId>, name: impl Into<String>) {
        self.catalogs.powers.additional_properties.insert(id.into().0.to_string(), NamedEntry::named(name));
    }

    pub fn insert_unit(&mut self, id: impl Into<UnitId>, name: impl Into<String>) {
        self.catalogs.units.additional_properties.insert(id.into().0.to_string(), NamedEntry::named(name));
    }

    pub fn insert_territory(&mut self, id: impl Into<TerritoryId>, name: impl Into<String>) {
        self.catalogs.territories.additional_properties.insert(id.into().0.to_string(), NamedEntry::named(name));
    }

    pub fn insert_structure(&mut self, id: impl Into<super::StructureId>, name: impl Into<String>) {
        self.catalogs.structures.additional_properties.insert(id.into().0.to_string(), NamedEntry::named(name));
    }

    pub fn insert_tech(&mut self, id: impl Into<super::TechId>, name: impl Into<String>) {
        self.catalogs.techs.additional_properties.insert(id.into().0.to_string(), NamedEntry::named(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::Territory as ApiTerritory;
    use crate::domain::catalog::{StructureId, UnitId};
    use crate::domain::rules::{Rules, ValidateError};
    use std::collections::BTreeMap;

    #[test]
    fn validate_rejects_duplicate_power_names() {
        let alliances = alliances_axis_allies();
        let powers = powers_red_blue();
        let units = BTreeMap::from([(UnitId::new(0), UNIT_INFANTRY.clone())]);
        let territories = BTreeMap::from([(TerritoryId::new(0), ApiTerritory::land(1, RED))]);
        let structures = BTreeMap::<StructureId, crate::domain::api::openapi_gen::Structure>::new();
        let rules = Rules::from_maps(
            &alliances,
            &powers,
            &units,
            &territories,
            &structures,
            crate::domain::rules::empty_techs(),
            [] as [(crate::domain::catalog::TerritoryId, crate::domain::catalog::TerritoryId); 0],
            &[],
            crate::domain::rules::Victory::default(),
            None,
        )
        .expect("catalogs");
        let mut strings = CatalogStrings::default();
        strings.insert_alliance(0u16, "Axis");
        strings.insert_alliance(1u16, "Allies");
        strings.insert_power(0u16, "Red");
        strings.insert_power(1u16, "Red");
        strings.insert_unit(0u16, "Infantry");
        strings.insert_territory(0u16, "Home");
        let errors = strings.validate_against(&rules).unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DuplicateName { .. })));
    }

    #[test]
    fn retain_for_catalogs_drops_orphan_entries() {
        let alliances = alliances_axis_allies();
        let powers = powers_red_blue();
        let units = BTreeMap::from([(UnitId::new(0), UNIT_INFANTRY.clone())]);
        let territories = BTreeMap::from([(TerritoryId::new(0), ApiTerritory::land(1, RED))]);
        let structures = BTreeMap::<StructureId, crate::domain::api::openapi_gen::Structure>::new();
        let rules = Rules::from_maps(
            &alliances,
            &powers,
            &units,
            &territories,
            &structures,
            crate::domain::rules::empty_techs(),
            [] as [(crate::domain::catalog::TerritoryId, crate::domain::catalog::TerritoryId); 0],
            &[],
            crate::domain::rules::Victory::default(),
            None,
        )
        .expect("catalogs");
        let mut strings = CatalogStrings::default();
        strings.insert_alliance(0u16, "Axis");
        strings.insert_alliance(1u16, "Allies");
        strings.insert_alliance(9u16, "Orphan Alliance");
        strings.insert_power(0u16, "Red");
        strings.insert_power(1u16, "Blue");
        strings.insert_unit(0u16, "Infantry");
        strings.insert_territory(0u16, "Home");
        strings.insert_territory(99u16, "Ghost");
        strings.retain_for_catalogs(&rules);
        strings.validate_against(&rules).expect("orphans dropped");
        assert!(!strings.catalogs.alliances.additional_properties.contains_key("9"));
        assert!(!strings.catalogs.territories.additional_properties.contains_key("99"));
    }
}
