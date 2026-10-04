//! Locale display strings for catalog entities (names, optional abbreviations).
//!
//! Wire shape is the OpenAPI [`CatalogStrings`](crate::domain::api::openapi_gen::CatalogStrings)
//! document (`openapi/schemas/game_config/strings/`). Helpers for load/lookup/validate live here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Catalogs;
use super::ids::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};
use crate::domain::api::openapi_gen::{
    CatalogStringMapsAlliances, CatalogStringMapsPowers, CatalogStringMapsStructures, CatalogStringMapsTechs, CatalogStringMapsTerritories,
    CatalogStringMapsUnits,
};
use crate::domain::ruleset::{CatalogKind, ValidateError};

pub use crate::domain::api::openapi_gen::{CatalogStringMaps, CatalogStrings, GameConfigStrings, NamedEntry};

impl GameConfigStrings {
    /// Look up one locale's catalog display-string pack (no fallback).
    pub fn locale(&self, locale: &str) -> Option<&CatalogStrings> {
        self.additional_properties.get(locale)
    }
}

impl Default for CatalogStrings {
    fn default() -> Self {
        Self {
            catalogs: CatalogStringMaps::default(),
        }
    }
}

impl Default for CatalogStringMaps {
    fn default() -> Self {
        Self {
            alliances: CatalogStringMapsAlliances::default(),
            powers: CatalogStringMapsPowers::default(),
            structures: CatalogStringMapsStructures::default(),
            territories: CatalogStringMapsTerritories::default(),
            units: CatalogStringMapsUnits::default(),
            techs: CatalogStringMapsTechs::default(),
        }
    }
}

impl PartialEq for CatalogStrings {
    fn eq(&self, other: &Self) -> bool {
        self.catalogs == other.catalogs
    }
}

impl Eq for CatalogStrings {}

impl PartialEq for CatalogStringMaps {
    fn eq(&self, other: &Self) -> bool {
        self.alliances.additional_properties == other.alliances.additional_properties
            && self.powers.additional_properties == other.powers.additional_properties
            && self.units.additional_properties == other.units.additional_properties
            && self.territories.additional_properties == other.territories.additional_properties
            && self.structures.additional_properties == other.structures.additional_properties
            && self.techs.additional_properties == other.techs.additional_properties
    }
}

impl Eq for CatalogStringMaps {}

impl PartialEq for NamedEntry {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.abbrev == other.abbrev
    }
}

impl Eq for NamedEntry {}

impl CatalogStrings {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    pub fn from_json_path(path: impl AsRef<Path>) -> Result<Self, GameConfigStringsLoadError> {
        let json = std::fs::read_to_string(path.as_ref()).map_err(GameConfigStringsLoadError::Io)?;
        Self::from_json(&json).map_err(GameConfigStringsLoadError::Json)
    }

    /// `{dirname(ruleset)}/strings/{stem}.en.json`
    pub fn path_for_game_config(ruleset_path: impl AsRef<Path>) -> PathBuf {
        let ruleset_path = ruleset_path.as_ref();
        let parent = ruleset_path.parent().unwrap_or_else(|| Path::new("."));
        let stem = ruleset_path.file_stem().and_then(|s| s.to_str()).unwrap_or("ruleset");
        parent.join("strings").join(format!("{stem}.en.json"))
    }

    pub fn alliance_name(&self, id: AllianceId) -> String {
        self.lookup(&self.catalogs.alliances.additional_properties, id.get(), "alliance")
    }

    pub fn power_name(&self, id: PowerId) -> String {
        self.lookup(&self.catalogs.powers.additional_properties, id.get(), "power")
    }

    pub fn unit_name(&self, id: UnitId) -> String {
        self.lookup(&self.catalogs.units.additional_properties, id.get(), "unit")
    }

    pub fn territory_name(&self, id: TerritoryId) -> String {
        self.lookup(&self.catalogs.territories.additional_properties, id.get(), "territory")
    }

    pub fn structure_name(&self, id: StructureId) -> String {
        self.lookup(&self.catalogs.structures.additional_properties, id.get(), "structure")
    }

    pub fn tech_name(&self, id: TechId) -> String {
        self.lookup(&self.catalogs.techs.additional_properties, id.get(), "tech")
    }

    fn lookup(&self, map: &BTreeMap<String, NamedEntry>, id: u16, kind: &str) -> String {
        map.get(&id.to_string()).map(|entry| entry.name.clone()).unwrap_or_else(|| format!("{kind} {id}"))
    }

    /// Drop string entries whose ids are not present in `catalogs` (shared packs may cover a
    /// larger catalog than a given composition).
    pub fn retain_for_catalogs(&mut self, catalogs: &Catalogs<'_>) {
        let retain = |map: &mut BTreeMap<String, NamedEntry>, keys: std::collections::BTreeSet<String>| {
            map.retain(|k, _| keys.contains(k));
        };
        retain(
            &mut self.catalogs.alliances.additional_properties,
            catalogs.alliances.keys().map(|id| id.get().to_string()).collect(),
        );
        retain(
            &mut self.catalogs.powers.additional_properties,
            catalogs.powers.keys().map(|id| id.get().to_string()).collect(),
        );
        retain(
            &mut self.catalogs.units.additional_properties,
            catalogs.units.keys().map(|id| id.get().to_string()).collect(),
        );
        retain(
            &mut self.catalogs.territories.additional_properties,
            catalogs.territories.keys().map(|id| id.get().to_string()).collect(),
        );
        retain(
            &mut self.catalogs.structures.additional_properties,
            catalogs.structures.keys().map(|id| id.get().to_string()).collect(),
        );
        retain(
            &mut self.catalogs.techs.additional_properties,
            catalogs.techs.keys().map(|id| id.get().to_string()).collect(),
        );
    }

    /// Ensure every catalog id has a unique non-empty name entry (and no orphan string ids).
    pub fn validate_against(&self, catalogs: &Catalogs<'_>) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        validate_kind(
            CatalogKind::Alliance,
            catalogs.alliances.keys().map(|id| id.get()),
            &self.catalogs.alliances.additional_properties,
            &mut errors,
        );
        validate_kind(
            CatalogKind::Power,
            catalogs.powers.keys().map(|id| id.get()),
            &self.catalogs.powers.additional_properties,
            &mut errors,
        );
        validate_kind(
            CatalogKind::Unit,
            catalogs.units.keys().map(|id| id.get()),
            &self.catalogs.units.additional_properties,
            &mut errors,
        );
        validate_kind(
            CatalogKind::Territory,
            catalogs.territories.keys().map(|id| id.get()),
            &self.catalogs.territories.additional_properties,
            &mut errors,
        );
        validate_kind(
            CatalogKind::Structure,
            catalogs.structures.keys().map(|id| id.get()),
            &self.catalogs.structures.additional_properties,
            &mut errors,
        );
        validate_kind(
            CatalogKind::Tech,
            catalogs.techs.keys().map(|id| id.get()),
            &self.catalogs.techs.additional_properties,
            &mut errors,
        );
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }
}

fn validate_kind(kind: CatalogKind, catalog_ids: impl Iterator<Item = u16>, strings: &BTreeMap<String, NamedEntry>, errors: &mut Vec<ValidateError>) {
    let mut seen_names = std::collections::BTreeSet::new();
    let mut catalog_id_set = std::collections::BTreeSet::new();
    for id in catalog_ids {
        catalog_id_set.insert(id);
        let key = id.to_string();
        match strings.get(&key) {
            None => errors.push(ValidateError::MissingStringName { kind: kind.clone(), id }),
            Some(entry) if entry.name.is_empty() => errors.push(ValidateError::MissingStringName { kind: kind.clone(), id }),
            Some(entry) => {
                if !seen_names.insert(entry.name.as_str()) {
                    errors.push(ValidateError::DuplicateName {
                        kind: kind.clone(),
                        name: entry.name.clone(),
                    });
                }
            }
        }
    }
    for key in strings.keys() {
        let Ok(id) = key.parse::<u16>() else {
            errors.push(ValidateError::OrphanStringName {
                kind: kind.clone(),
                id_key: key.clone(),
            });
            continue;
        };
        if !catalog_id_set.contains(&id) {
            errors.push(ValidateError::OrphanStringName {
                kind: kind.clone(),
                id_key: key.clone(),
            });
        }
    }
}

#[derive(Debug)]
pub enum GameConfigStringsLoadError {
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for GameConfigStringsLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "failed to read strings file: {err}"),
            Self::Json(err) => write!(f, "failed to parse strings JSON: {err}"),
        }
    }
}

impl std::error::Error for GameConfigStringsLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
        }
    }
}
