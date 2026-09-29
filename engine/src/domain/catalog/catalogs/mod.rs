use std::collections::BTreeMap;

use super::defs::{AllianceDef, PowerDef, StructureDef, TerritoryDef, UnitDef};
use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use super::resolved::CatalogResolved;
use super::validate;
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, Unit};
use crate::domain::ruleset::{CatalogKind, ValidateError};

/// Id-keyed index of references into an OpenAPI [`crate::domain::api::openapi_gen::Catalogs`] document.
#[derive(Clone, Debug, PartialEq)]
pub struct Catalogs<'a> {
    pub alliances: BTreeMap<AllianceId, &'a Alliance>,
    pub powers: BTreeMap<PowerId, &'a Power>,
    pub units: BTreeMap<UnitId, &'a Unit>,
    pub territories: BTreeMap<TerritoryId, &'a Territory>,
    pub structures: BTreeMap<StructureId, &'a Structure>,
}

impl<'a> Catalogs<'a> {
    /// Build an id-keyed view over owned catalog maps (test / builder staging).
    pub fn from_maps(
        alliances: &'a BTreeMap<AllianceId, Alliance>,
        powers: &'a BTreeMap<PowerId, Power>,
        units: &'a BTreeMap<UnitId, Unit>,
        territories: &'a BTreeMap<TerritoryId, Territory>,
        structures: &'a BTreeMap<StructureId, Structure>,
    ) -> Result<Self, Vec<ValidateError>> {
        let catalogs = Self {
            alliances: alliances.iter().map(|(id, entry)| (*id, entry)).collect(),
            powers: powers.iter().map(|(id, entry)| (*id, entry)).collect(),
            units: units.iter().map(|(id, entry)| (*id, entry)).collect(),
            territories: territories.iter().map(|(id, entry)| (*id, entry)).collect(),
            structures: structures.iter().map(|(id, entry)| (*id, entry)).collect(),
        };
        catalogs.validate()?;
        Ok(catalogs)
    }

    /// Parse OpenAPI wire catalog maps (decimal string keys → borrowed entries).
    pub fn from_openapi(wire: &'a crate::domain::api::openapi_gen::Catalogs) -> Result<Self, Vec<ValidateError>> {
        let mut errors = Vec::new();
        let alliances = parse_id_map_ref(CatalogKind::Alliance, &wire.alliances.additional_properties, AllianceId::new, &mut errors);
        let powers = parse_id_map_ref(CatalogKind::Power, &wire.powers.additional_properties, PowerId::new, &mut errors);
        let units = parse_id_map_ref(CatalogKind::Unit, &wire.units.additional_properties, UnitId::new, &mut errors);
        let territories = parse_id_map_ref(CatalogKind::Territory, &wire.territories.additional_properties, TerritoryId::new, &mut errors);
        let structures = parse_id_map_ref(CatalogKind::Structure, &wire.structures.additional_properties, StructureId::new, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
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

    /// Clone catalog values back into OpenAPI string-keyed maps (builders / assemble).
    pub fn to_openapi_maps(&self) -> crate::domain::api::openapi_gen::Catalogs {
        use crate::domain::api::openapi_gen::{CatalogsAlliances, CatalogsPowers, CatalogsStructures, CatalogsTerritories, CatalogsUnits};
        crate::domain::api::openapi_gen::Catalogs {
            alliances: CatalogsAlliances {
                additional_properties: self.alliances.iter().map(|(id, entry)| (id.get().to_string(), (*entry).clone())).collect(),
            },
            powers: CatalogsPowers {
                additional_properties: self.powers.iter().map(|(id, entry)| (id.get().to_string(), (*entry).clone())).collect(),
            },
            units: CatalogsUnits {
                additional_properties: self.units.iter().map(|(id, entry)| (id.get().to_string(), (*entry).clone())).collect(),
            },
            territories: CatalogsTerritories {
                additional_properties: self.territories.iter().map(|(id, entry)| (id.get().to_string(), (*entry).clone())).collect(),
            },
            structures: CatalogsStructures {
                additional_properties: self.structures.iter().map(|(id, entry)| (id.get().to_string(), (*entry).clone())).collect(),
            },
        }
    }

    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        validate::validate(self)
    }

    pub fn iter_alliances(&self) -> impl Iterator<Item = AllianceDef<'a>> + '_ {
        self.alliances.keys().map(|id| AllianceDef::expect_from_wire(self, id))
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = PowerDef<'a>> + '_ {
        self.powers.keys().map(|id| PowerDef::expect_from_wire(self, id))
    }

    pub fn iter_units(&self) -> impl Iterator<Item = UnitDef<'a>> + '_ {
        self.units.keys().map(|id| UnitDef::expect_from_wire(self, id))
    }

    pub fn iter_territories(&self) -> impl Iterator<Item = TerritoryDef<'a>> + '_ {
        self.territories.keys().map(|id| TerritoryDef::expect_from_wire(self, id))
    }

    pub fn iter_structures(&self) -> impl Iterator<Item = StructureDef<'a>> + '_ {
        self.structures.keys().map(|id| StructureDef::expect_from_wire(self, id))
    }

    /// The next power among present power ids sorted ascending, wrapping to the first.
    pub fn next_power_after(&self, power: PowerDef<'a>) -> PowerDef<'a> {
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

fn parse_id_map_ref<'a, Id, T>(
    kind: CatalogKind,
    wire: &'a BTreeMap<String, T>,
    make_id: impl Fn(u16) -> Id,
    errors: &mut Vec<ValidateError>,
) -> BTreeMap<Id, &'a T>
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
                errors.push(ValidateError::InvalidCatalogKey {
                    kind: kind.clone(),
                    key: key.clone(),
                });
            }
        }
    }
    out
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
