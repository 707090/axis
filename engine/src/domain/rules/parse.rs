//! Parse wire catalog maps into owned domain entries (used by [`super::Rules`]).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::domain::api::openapi_gen::{Structure as ApiStructure, Tech as ApiTech, Territory as ApiTerritory, Unit as ApiUnit};
use crate::domain::catalog::{Alliance, AllianceId, Power, PowerId, Structure, StructureId, Tech, TechId, Territory, TerritoryId, Unit, UnitId};
use crate::domain::rules::{CatalogKind, ValidateError};

/// OpenAPI string-keyed catalog maps used when assembling a [`GameConfig`](crate::domain::api::openapi_gen::GameConfig).
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Debug)]
pub(crate) struct CatalogWireMaps {
    pub alliances: crate::domain::api::openapi_gen::RulesOverlayAlliances,
    pub powers: crate::domain::api::openapi_gen::RulesOverlayPowers,
    pub units: crate::domain::api::openapi_gen::RulesOverlayUnits,
    pub structures: crate::domain::api::openapi_gen::RulesOverlayStructures,
    pub techs: crate::domain::api::openapi_gen::RulesOverlayTechs,
    pub territories: crate::domain::api::openapi_gen::BoardOverlayTerritories,
}

/// Parsed catalog maps before board graph construction.
pub(crate) struct ParsedCatalogMaps {
    pub alliances: BTreeMap<AllianceId, Alliance>,
    pub powers: BTreeMap<PowerId, Power>,
    pub units: BTreeMap<UnitId, Unit>,
    pub territories: BTreeMap<TerritoryId, Territory>,
    pub structures: BTreeMap<StructureId, Structure>,
    pub techs: BTreeMap<TechId, Tech>,
}

/// Shared empty tech map for test helpers that do not exercise research rules.
pub fn empty_techs() -> &'static BTreeMap<TechId, ApiTech> {
    static EMPTY: OnceLock<BTreeMap<TechId, ApiTech>> = OnceLock::new();
    EMPTY.get_or_init(BTreeMap::new)
}

pub(crate) fn parse_from_maps(
    alliances: &BTreeMap<AllianceId, crate::domain::api::openapi_gen::Alliance>,
    powers: &BTreeMap<PowerId, crate::domain::api::openapi_gen::Power>,
    units: &BTreeMap<UnitId, ApiUnit>,
    territories: &BTreeMap<TerritoryId, ApiTerritory>,
    structures: &BTreeMap<StructureId, ApiStructure>,
    techs: &BTreeMap<TechId, ApiTech>,
) -> Result<ParsedCatalogMaps, Vec<ValidateError>> {
    let powers_owned: BTreeMap<PowerId, Power> = powers.iter().map(|(id, entry)| (*id, Power::from_api(*id, entry))).collect();
    let mut errors = Vec::new();
    let mut territories_owned = BTreeMap::new();
    for (id, wire_territory) in territories {
        match Territory::from_api(*id, wire_territory, &powers_owned) {
            Ok(territory) => {
                territories_owned.insert(*id, territory);
            }
            Err(err) => errors.push(err),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(ParsedCatalogMaps {
        alliances: alliances.iter().map(|(id, entry)| (*id, Alliance::from_api(*id, entry))).collect(),
        powers: powers_owned,
        units: units.iter().map(|(id, entry)| (*id, Unit::from_api(*id, entry))).collect(),
        territories: territories_owned,
        structures: structures.iter().map(|(id, entry)| (*id, Structure::from_api(*id, entry))).collect(),
        techs: techs.iter().map(|(id, entry)| (*id, Tech::from_api(*id, entry))).collect(),
    })
}

pub(crate) fn parse_from_wire_rules(rules: &crate::domain::api::openapi_gen::Rules) -> Result<ParsedCatalogMaps, Vec<ValidateError>> {
    let mut errors = Vec::new();
    let alliances = parse_id_map_owned(
        CatalogKind::Alliance,
        &rules.alliances.additional_properties,
        AllianceId::new,
        Alliance::from_api,
        &mut errors,
    );
    let powers = parse_id_map_owned(
        CatalogKind::Power,
        &rules.powers.additional_properties,
        PowerId::new,
        Power::from_api,
        &mut errors,
    );
    let units = parse_id_map_owned(CatalogKind::Unit, &rules.units.additional_properties, UnitId::new, Unit::from_api, &mut errors);
    let territories = territories_from_api(&rules.board.territories.additional_properties, &powers, &mut errors);
    let structures = parse_id_map_owned(
        CatalogKind::Structure,
        &rules.structures.additional_properties,
        StructureId::new,
        Structure::from_api,
        &mut errors,
    );
    let techs = parse_id_map_owned(CatalogKind::Tech, &rules.techs.additional_properties, TechId::new, Tech::from_api, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(ParsedCatalogMaps {
        alliances,
        powers,
        units,
        territories,
        structures,
        techs,
    })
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

fn territories_from_api(
    wire: &BTreeMap<String, ApiTerritory>,
    powers: &BTreeMap<PowerId, Power>,
    errors: &mut Vec<ValidateError>,
) -> BTreeMap<TerritoryId, Territory> {
    let mut out = BTreeMap::new();
    for (key, value) in wire {
        match key.parse::<u16>() {
            Ok(raw) => {
                let id = TerritoryId::new(raw);
                match Territory::from_api(id, value, powers) {
                    Ok(territory) => {
                        out.insert(id, territory);
                    }
                    Err(err) => errors.push(err),
                }
            }
            Err(_) => {
                errors.push(ValidateError::InvalidCatalogKey {
                    kind: CatalogKind::Territory,
                    key: key.clone(),
                });
            }
        }
    }
    out
}
