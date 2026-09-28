use std::collections::BTreeMap;

use super::defs::{AllianceDef, PowerDef, StructureDef, TerritoryDef, UnitDef};
use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use super::resolved::CatalogResolved;
use super::validate;
use crate::domain::api::openapi_gen::{
    Alliance, CatalogsAlliances, CatalogsPowers, CatalogsStructures, CatalogsTerritories, CatalogsUnits, Power, Structure, Territory, Unit,
};
use crate::domain::ruleset::{CatalogKind, ValidateError};

#[derive(Clone, Debug, PartialEq)]
pub struct Catalogs {
    pub alliances: BTreeMap<AllianceId, Alliance>,
    pub powers: BTreeMap<PowerId, Power>,
    pub units: BTreeMap<UnitId, Unit>,
    pub territories: BTreeMap<TerritoryId, Territory>,
    pub structures: BTreeMap<StructureId, Structure>,
}

impl Catalogs {
    pub fn from_maps(
        alliances: BTreeMap<AllianceId, Alliance>,
        powers: BTreeMap<PowerId, Power>,
        units: BTreeMap<UnitId, Unit>,
        territories: BTreeMap<TerritoryId, Territory>,
        structures: BTreeMap<StructureId, Structure>,
    ) -> Result<Self, Vec<ValidateError>> {
        let catalogs = Self {
            alliances,
            powers,
            units,
            territories,
            structures,
        };
        catalogs.validate()?;
        Ok(catalogs)
    }

    /// Parse OpenAPI wire catalog maps (decimal string keys → entries).
    pub fn from_openapi_maps(
        alliances: CatalogsAlliances,
        powers: CatalogsPowers,
        units: CatalogsUnits,
        territories: CatalogsTerritories,
        structures: CatalogsStructures,
    ) -> Result<Self, Vec<ValidateError>> {
        let mut errors = Vec::new();
        let alliances = parse_id_map(CatalogKind::Alliance, alliances.additional_properties, AllianceId::new, &mut errors);
        let powers = parse_id_map(CatalogKind::Power, powers.additional_properties, PowerId::new, &mut errors);
        let units = parse_id_map(CatalogKind::Unit, units.additional_properties, UnitId::new, &mut errors);
        let territories = parse_id_map(CatalogKind::Territory, territories.additional_properties, TerritoryId::new, &mut errors);
        let structures = parse_id_map(CatalogKind::Structure, structures.additional_properties, StructureId::new, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        Self::from_maps(alliances, powers, units, territories, structures)
    }

    pub fn to_openapi_maps(&self) -> crate::domain::api::openapi_gen::Catalogs {
        crate::domain::api::openapi_gen::Catalogs {
            alliances: CatalogsAlliances {
                additional_properties: self.alliances.iter().map(|(id, entry)| (id.get().to_string(), entry.clone())).collect(),
            },
            powers: CatalogsPowers {
                additional_properties: self.powers.iter().map(|(id, entry)| (id.get().to_string(), entry.clone())).collect(),
            },
            units: CatalogsUnits {
                additional_properties: self.units.iter().map(|(id, entry)| (id.get().to_string(), entry.clone())).collect(),
            },
            territories: CatalogsTerritories {
                additional_properties: self.territories.iter().map(|(id, entry)| (id.get().to_string(), entry.clone())).collect(),
            },
            structures: CatalogsStructures {
                additional_properties: self.structures.iter().map(|(id, entry)| (id.get().to_string(), entry.clone())).collect(),
            },
        }
    }

    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        validate::validate(self)
    }

    pub fn iter_alliances(&self) -> impl Iterator<Item = AllianceDef<'_>> {
        self.alliances.keys().map(|id| AllianceDef::expect_from_wire(self, id))
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = PowerDef<'_>> {
        self.powers.keys().map(|id| PowerDef::expect_from_wire(self, id))
    }

    pub fn iter_units(&self) -> impl Iterator<Item = UnitDef<'_>> {
        self.units.keys().map(|id| UnitDef::expect_from_wire(self, id))
    }

    pub fn iter_territories(&self) -> impl Iterator<Item = TerritoryDef<'_>> {
        self.territories.keys().map(|id| TerritoryDef::expect_from_wire(self, id))
    }

    pub fn iter_structures(&self) -> impl Iterator<Item = StructureDef<'_>> {
        self.structures.keys().map(|id| StructureDef::expect_from_wire(self, id))
    }

    /// The next power among present power ids sorted ascending, wrapping to the first.
    pub fn next_power_after(&self, power: PowerDef<'_>) -> PowerDef<'_> {
        let ids: Vec<PowerId> = self.powers.keys().copied().collect();
        let Some(pos) = ids.iter().position(|id| *id == power.id) else {
            panic!("unknown power `{}` in next_power_after", power.id);
        };
        let next = ids[(pos + 1) % ids.len()];
        PowerDef::expect_from_wire(self, &next)
    }

    /// Highest territory id plus one, or `0` when empty — used to size dense adjacency tables.
    pub fn territory_index_span(&self) -> usize {
        self.territories.keys().next_back().map(|id| id.as_usize() + 1).unwrap_or(0)
    }

    /// Highest power id plus one, or `0` when empty — used to size dense IPC wallets.
    pub fn power_index_span(&self) -> usize {
        self.powers.keys().next_back().map(|id| id.as_usize() + 1).unwrap_or(0)
    }
}

#[cfg(any(test, feature = "test-support"))]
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

#[cfg(any(test, feature = "test-support"))]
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

fn parse_id_map<Id, T>(kind: CatalogKind, wire: BTreeMap<String, T>, make_id: impl Fn(u16) -> Id, errors: &mut Vec<ValidateError>) -> BTreeMap<Id, T>
where
    Id: Ord,
{
    let mut out = BTreeMap::new();
    for (key, value) in wire {
        match key.parse::<u16>() {
            Ok(raw) => {
                out.insert(make_id(raw), value);
            }
            Err(_) => {
                errors.push(ValidateError::InvalidCatalogKey { kind: kind.clone(), key });
            }
        }
    }
    out
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
