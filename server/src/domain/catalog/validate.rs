use std::collections::BTreeSet;

use super::catalogs::Catalogs;
use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::api::openapi_gen::{StructureAbility, Territory};
use crate::domain::ruleset::{CatalogKind, ValidateError};

pub(super) fn validate(catalogs: &Catalogs) -> Result<(), Vec<ValidateError>> {
    let mut errors = Vec::new();
    if catalogs.alliances.is_empty() {
        errors.push(ValidateError::NoValues { kind: CatalogKind::Alliance });
    }
    if catalogs.powers.is_empty() {
        errors.push(ValidateError::NoValues { kind: CatalogKind::Power });
    }
    if catalogs.units.is_empty() {
        errors.push(ValidateError::NoValues { kind: CatalogKind::Unit });
    }
    if catalogs.territories.is_empty() {
        errors.push(ValidateError::NoValues { kind: CatalogKind::Territory });
    }
    check_unique_names(
        CatalogKind::Alliance,
        catalogs.alliances.iter().map(|alliance| alliance.name.as_str()),
        &mut errors,
    );
    check_unique_names(CatalogKind::Power, catalogs.powers.iter().map(|power| power.name.as_str()), &mut errors);
    check_unique_names(CatalogKind::Unit, catalogs.units.iter().map(|unit| unit.name.as_str()), &mut errors);
    check_unique_names(CatalogKind::Territory, catalogs.territories.iter().map(Territory::name), &mut errors);
    check_unique_names(
        CatalogKind::Structure,
        catalogs.structures.iter().map(|structure| structure.name.as_str()),
        &mut errors,
    );
    errors.extend(reference_errors(catalogs));
    errors.extend(cargo_profile_errors(catalogs));
    errors.extend(structure_ability_errors(catalogs));
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

fn check_unique_names<'a>(kind: CatalogKind, names: impl Iterator<Item = &'a str>, errors: &mut Vec<ValidateError>) {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            errors.push(ValidateError::DuplicateName {
                kind: kind.clone(),
                name: name.to_string(),
            });
        }
    }
}

fn reference_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();

    for power in catalogs.iter_powers() {
        if !has_alliance(catalogs, power.alliance) {
            errors.push(ValidateError::UnknownAlliance {
                power: power.id,
                alliance: power.alliance,
            });
        }
    }

    for (index, territory) in catalogs.territories.iter().enumerate() {
        let territory_id = TerritoryId::from_index(index);
        if let Some(owner) = territory.original_owner() {
            if !has_power(catalogs, owner) {
                errors.push(ValidateError::UnknownOriginalOwner {
                    territory: territory_id,
                    power: owner,
                });
            }
        }
    }

    errors
}

fn cargo_profile_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    let unit_count = catalogs.units.len();
    for (index, unit) in catalogs.units.iter().enumerate() {
        let owner = UnitId::from_index(index);
        if let Some(profile) = crate::domain::cargo::cargo_profile(&unit.abilities) {
            errors.extend(crate::domain::cargo::validate_cargo_profile(owner, profile, unit_count));
        }
    }
    errors
}

fn structure_ability_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    for (index, structure) in catalogs.structures.iter().enumerate() {
        let structure_id = StructureId::from_index(index);
        let mut mobilize = 0u8;
        let mut bombing_target = 0u8;
        for ability in &structure.abilities {
            match ability {
                StructureAbility::StructureAbilityMobilize(_) => {
                    mobilize += 1;
                }
                StructureAbility::StructureAbilityBombingTarget(_) => {
                    bombing_target += 1;
                }
            }
        }
        if mobilize > 1 {
            errors.push(ValidateError::DuplicateStructureAbility {
                structure: structure_id,
                ability: "Mobilize",
            });
        }
        if bombing_target > 1 {
            errors.push(ValidateError::DuplicateStructureAbility {
                structure: structure_id,
                ability: "BombingTarget",
            });
        }
    }
    errors
}

fn has_alliance(catalogs: &Catalogs, id: AllianceId) -> bool {
    catalogs.alliance(id).is_ok()
}

fn has_power(catalogs: &Catalogs, id: PowerId) -> bool {
    catalogs.power(id).is_ok()
}

#[allow(dead_code)]
fn has_structure(catalogs: &Catalogs, id: StructureId) -> bool {
    catalogs.structure(id).is_ok()
}
