//! Locale display strings for catalog entities (names only for now).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Catalogs;
use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::ruleset::{CatalogKind, ValidateError};

/// One named catalog entry in a strings pack.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct NamedEntry {
    pub name: String,
}

/// Display strings for catalog entities, keyed like ruleset catalogs (decimal id strings on the wire).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct CatalogStrings {
    pub catalogs: CatalogStringMaps,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct CatalogStringMaps {
    #[serde(default)]
    pub alliances: BTreeMap<String, NamedEntry>,
    #[serde(default)]
    pub powers: BTreeMap<String, NamedEntry>,
    #[serde(default)]
    pub units: BTreeMap<String, NamedEntry>,
    #[serde(default)]
    pub territories: BTreeMap<String, NamedEntry>,
    #[serde(default)]
    pub structures: BTreeMap<String, NamedEntry>,
}

impl CatalogStrings {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    pub fn from_json_path(path: impl AsRef<Path>) -> Result<Self, RulesetStringsLoadError> {
        let json = std::fs::read_to_string(path.as_ref()).map_err(RulesetStringsLoadError::Io)?;
        Self::from_json(&json).map_err(RulesetStringsLoadError::Json)
    }

    /// `{dirname(ruleset)}/strings/{stem}.en.json`
    pub fn path_for_ruleset(ruleset_path: impl AsRef<Path>) -> PathBuf {
        let ruleset_path = ruleset_path.as_ref();
        let parent = ruleset_path.parent().unwrap_or_else(|| Path::new("."));
        let stem = ruleset_path.file_stem().and_then(|s| s.to_str()).unwrap_or("ruleset");
        parent.join("strings").join(format!("{stem}.en.json"))
    }

    pub fn alliance_name(&self, id: AllianceId) -> String {
        self.lookup(&self.catalogs.alliances, id.get(), "alliance")
    }

    pub fn power_name(&self, id: PowerId) -> String {
        self.lookup(&self.catalogs.powers, id.get(), "power")
    }

    pub fn unit_name(&self, id: UnitId) -> String {
        self.lookup(&self.catalogs.units, id.get(), "unit")
    }

    pub fn territory_name(&self, id: TerritoryId) -> String {
        self.lookup(&self.catalogs.territories, id.get(), "territory")
    }

    pub fn structure_name(&self, id: StructureId) -> String {
        self.lookup(&self.catalogs.structures, id.get(), "structure")
    }

    fn lookup(&self, map: &BTreeMap<String, NamedEntry>, id: u16, kind: &str) -> String {
        map.get(&id.to_string()).map(|entry| entry.name.clone()).unwrap_or_else(|| format!("{kind} {id}"))
    }

    /// Ensure every catalog id has a unique non-empty name entry (and no orphan string ids).
    pub fn validate_against(&self, catalogs: &Catalogs) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        check_kind(
            CatalogKind::Alliance,
            catalogs.alliances.keys().map(|id| id.get()),
            &self.catalogs.alliances,
            &mut errors,
        );
        check_kind(
            CatalogKind::Power,
            catalogs.powers.keys().map(|id| id.get()),
            &self.catalogs.powers,
            &mut errors,
        );
        check_kind(CatalogKind::Unit, catalogs.units.keys().map(|id| id.get()), &self.catalogs.units, &mut errors);
        check_kind(
            CatalogKind::Territory,
            catalogs.territories.keys().map(|id| id.get()),
            &self.catalogs.territories,
            &mut errors,
        );
        check_kind(
            CatalogKind::Structure,
            catalogs.structures.keys().map(|id| id.get()),
            &self.catalogs.structures,
            &mut errors,
        );
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    pub fn insert_alliance(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.alliances.insert(id.to_string(), NamedEntry { name: name.into() });
    }

    pub fn insert_power(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.powers.insert(id.to_string(), NamedEntry { name: name.into() });
    }

    pub fn insert_unit(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.units.insert(id.to_string(), NamedEntry { name: name.into() });
    }

    pub fn insert_territory(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.territories.insert(id.to_string(), NamedEntry { name: name.into() });
    }

    pub fn insert_structure(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.structures.insert(id.to_string(), NamedEntry { name: name.into() });
    }
}

fn check_kind(kind: CatalogKind, catalog_ids: impl Iterator<Item = u16>, strings: &BTreeMap<String, NamedEntry>, errors: &mut Vec<ValidateError>) {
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
pub enum RulesetStringsLoadError {
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for RulesetStringsLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "failed to read strings file: {err}"),
            Self::Json(err) => write!(f, "failed to parse strings JSON: {err}"),
        }
    }
}

impl std::error::Error for RulesetStringsLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
        }
    }
}
