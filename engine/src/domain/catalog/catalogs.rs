use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::defs::{Alliance, Power, StructureDef, TechDef, TerritoryDef, UnitDef};
use super::ids::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};
use super::resolved::CatalogResolved;
use crate::domain::api::openapi_gen::{Structure, Tech, Territory, Unit};
use crate::domain::ruleset::{CatalogKind, ValidateError};

/// Id-keyed index into an OpenAPI [`crate::domain::api::openapi_gen::Catalogs`] document.
///
/// Alliances and powers are converted once into owned domain entries ([`Alliance`], [`Power`]);
/// the remaining catalog kinds are still borrowed wire references pending their own migration.
#[derive(Clone, Debug, PartialEq)]
pub struct Catalogs<'a> {
    pub alliances: BTreeMap<AllianceId, Alliance>,
    pub powers: BTreeMap<PowerId, Power>,
    pub units: BTreeMap<UnitId, &'a Unit>,
    pub territories: BTreeMap<TerritoryId, &'a Territory>,
    pub structures: BTreeMap<StructureId, &'a Structure>,
    pub techs: BTreeMap<TechId, &'a Tech>,
}

impl<'a> Catalogs<'a> {
    /// Shared empty tech map for test helpers that do not exercise research catalogs.
    pub fn empty_techs() -> &'static BTreeMap<TechId, Tech> {
        static EMPTY: OnceLock<BTreeMap<TechId, Tech>> = OnceLock::new();
        EMPTY.get_or_init(BTreeMap::new)
    }

    /// Build an id-keyed view over owned catalog maps (test / builder staging).
    pub fn from_maps(
        alliances: &BTreeMap<AllianceId, crate::domain::api::openapi_gen::Alliance>,
        powers: &BTreeMap<PowerId, crate::domain::api::openapi_gen::Power>,
        units: &'a BTreeMap<UnitId, Unit>,
        territories: &'a BTreeMap<TerritoryId, Territory>,
        structures: &'a BTreeMap<StructureId, Structure>,
        techs: &'a BTreeMap<TechId, Tech>,
    ) -> Result<Self, Vec<ValidateError>> {
        let catalogs = Self {
            alliances: alliances.iter().map(|(id, entry)| (*id, Alliance::from_api(*id, entry))).collect(),
            powers: powers.iter().map(|(id, entry)| (*id, Power::from_api(*id, entry))).collect(),
            units: units.iter().map(|(id, entry)| (*id, entry)).collect(),
            territories: territories.iter().map(|(id, entry)| (*id, entry)).collect(),
            structures: structures.iter().map(|(id, entry)| (*id, entry)).collect(),
            techs: techs.iter().map(|(id, entry)| (*id, entry)).collect(),
        };
        catalogs.to_openapi_maps().validate()?;
        Ok(catalogs)
    }

    /// Parse OpenAPI wire catalog maps (decimal string keys → entries; alliances/powers convert
    /// to owned domain entries, the rest stay borrowed wire references).
    pub fn from_openapi(wire: &'a crate::domain::api::openapi_gen::Catalogs) -> Result<Self, Vec<ValidateError>> {
        wire.validate()?;
        Self::parse_openapi_refs(wire)
    }

    /// Decimal string keys → entries (no semantic catalog checks).
    pub(crate) fn parse_openapi_refs(wire: &'a crate::domain::api::openapi_gen::Catalogs) -> Result<Self, Vec<ValidateError>> {
        let mut errors = Vec::new();
        let alliances = parse_id_map_owned(
            CatalogKind::Alliance,
            &wire.alliances.additional_properties,
            AllianceId::new,
            Alliance::from_api,
            &mut errors,
        );
        let powers = parse_id_map_owned(
            CatalogKind::Power,
            &wire.powers.additional_properties,
            PowerId::new,
            Power::from_api,
            &mut errors,
        );
        let units = parse_id_map_ref(CatalogKind::Unit, &wire.units.additional_properties, UnitId::new, &mut errors);
        let territories = parse_id_map_ref(CatalogKind::Territory, &wire.territories.additional_properties, TerritoryId::new, &mut errors);
        let structures = parse_id_map_ref(CatalogKind::Structure, &wire.structures.additional_properties, StructureId::new, &mut errors);
        let techs = parse_id_map_ref(CatalogKind::Tech, &wire.techs.additional_properties, TechId::new, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Self {
            alliances,
            powers,
            units,
            territories,
            structures,
            techs,
        })
    }

    /// Clone catalog values back into OpenAPI string-keyed maps (builders / assemble).
    pub fn to_openapi_maps(&self) -> crate::domain::api::openapi_gen::Catalogs {
        use crate::domain::api::openapi_gen::{CatalogsAlliances, CatalogsPowers, CatalogsStructures, CatalogsTechs, CatalogsTerritories, CatalogsUnits};
        crate::domain::api::openapi_gen::Catalogs {
            alliances: CatalogsAlliances {
                additional_properties: self.alliances.iter().map(|(id, entry)| (id.get().to_string(), entry.to_api())).collect(),
            },
            powers: CatalogsPowers {
                additional_properties: self.powers.iter().map(|(id, entry)| (id.get().to_string(), entry.to_api())).collect(),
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
            techs: CatalogsTechs {
                additional_properties: self.techs.iter().map(|(id, entry)| (id.get().to_string(), (*entry).clone())).collect(),
            },
        }
    }

    /// Look up an alliance's owned domain entry, or `None` if the id is not in the catalog.
    pub fn alliance(&self, id: AllianceId) -> Option<&Alliance> {
        self.alliances.get(&id)
    }

    /// Like [`Self::alliance`], but panics if the id is not present.
    pub fn expect_alliance(&self, id: AllianceId) -> &Alliance {
        self.alliance(id).unwrap_or_else(|| panic!("unknown alliance `{id}`"))
    }

    /// Like [`Self::alliance`], but returns a [`ValidateError`] for untrusted (wire) ids.
    pub fn try_alliance(&self, id: AllianceId) -> Result<&Alliance, ValidateError> {
        self.alliance(id).ok_or(ValidateError::UnknownAllianceId(id))
    }

    /// Look up a power's owned domain entry, or `None` if the id is not in the catalog.
    pub fn power(&self, id: PowerId) -> Option<&Power> {
        self.powers.get(&id)
    }

    /// Like [`Self::power`], but panics if the id is not present.
    pub fn expect_power(&self, id: PowerId) -> &Power {
        self.power(id).unwrap_or_else(|| panic!("unknown power `{id}`"))
    }

    /// Like [`Self::power`], but returns a [`ValidateError`] for untrusted (wire) ids.
    pub fn try_power(&self, id: PowerId) -> Result<&Power, ValidateError> {
        self.power(id).ok_or(ValidateError::UnknownPower(id))
    }

    pub fn iter_alliances(&self) -> impl Iterator<Item = AllianceId> + '_ {
        self.alliances.keys().copied()
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = PowerId> + '_ {
        self.powers.keys().copied()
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

    pub fn iter_techs(&self) -> impl Iterator<Item = TechDef<'a>> + '_ {
        self.techs.keys().map(|id| TechDef::expect_from_wire(self, id))
    }

    /// The next power among present power ids sorted ascending, wrapping to the first.
    pub fn next_power_after(&self, power: PowerId) -> PowerId {
        let ids: Vec<PowerId> = self.powers.keys().copied().collect();
        let Some(pos) = ids.iter().position(|id| *id == power) else {
            panic!("unknown power `{power}` in next_power_after");
        };
        ids[(pos + 1) % ids.len()]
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

fn parse_id_map_owned<Id, Wire, Domain>(
    kind: CatalogKind,
    wire: &BTreeMap<String, Wire>,
    make_id: impl Fn(u16) -> Id,
    convert: impl Fn(Id, &Wire) -> Domain,
    errors: &mut Vec<ValidateError>,
) -> BTreeMap<Id, Domain>
where
    Id: Ord + Copy,
{
    let mut out = BTreeMap::new();
    for (key, value) in wire {
        match key.parse::<u16>() {
            Ok(raw) => {
                let id = make_id(raw);
                out.insert(id, convert(id, value));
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
