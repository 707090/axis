use std::collections::BTreeSet;

use super::catalogs::Catalogs;
use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::api::openapi_gen::{
    CargoSlot, StructureAbility, Territory, UnitAbilityBase, UnitAbilityCargo, UnitFilter, UnitFilterExclude, UnitFilterInclude,
};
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
    errors.extend(support_ability_errors(catalogs));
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
    for unit in catalogs.iter_units() {
        if let Some(profile) = unit.cargo_profile() {
            errors.extend(validate_cargo_profile(unit.id, profile, unit_count));
        }
    }
    errors
}

fn support_ability_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    let unit_count = catalogs.units.len();
    for unit in catalogs.iter_units() {
        for entry in unit.abilities {
            let UnitAbilityBase::UnitAbilitySupport(support) = entry.base() else {
                continue;
            };
            if support.capacity_per_supporter == 0 {
                errors.push(ValidateError::InvalidSupportCapacity {
                    unit: unit.id,
                    capacity_per_supporter: 0,
                });
            }
            match &support.targets {
                UnitFilter::UnitFilterInclude(UnitFilterInclude { include }) => {
                    if include.is_empty() {
                        errors.push(ValidateError::EmptySupportIncludeFilter { unit: unit.id });
                    }
                    for id in include {
                        if (*id as usize) >= unit_count {
                            errors.push(ValidateError::UnknownSupportFilterUnit {
                                unit: unit.id,
                                filter_unit: UnitId::new(*id),
                            });
                        }
                    }
                }
                UnitFilter::UnitFilterExclude(UnitFilterExclude { exclude }) => {
                    for id in exclude {
                        if (*id as usize) >= unit_count {
                            errors.push(ValidateError::UnknownSupportFilterUnit {
                                unit: unit.id,
                                filter_unit: UnitId::new(*id),
                            });
                        }
                    }
                }
            }
        }
    }
    errors
}

fn validate_cargo_profile(owner: UnitId, profile: &UnitAbilityCargo, unit_count: usize) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    if profile.layouts.is_empty() {
        errors.push(ValidateError::EmptyCargoLayouts { unit: owner });
        return errors;
    }
    for (layout_idx, layout) in profile.layouts.iter().enumerate() {
        if layout.slots.is_empty() {
            errors.push(ValidateError::EmptyCargoLayout {
                unit: owner,
                layout: layout_idx,
            });
            continue;
        }
        for (slot_idx, slot) in layout.slots.iter().enumerate() {
            errors.extend(validate_cargo_slot(owner, layout_idx, slot_idx, slot, unit_count));
        }
    }
    errors
}

fn validate_cargo_slot(owner: UnitId, layout: usize, slot: usize, slot_def: &CargoSlot, unit_count: usize) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    if slot_def.max == 0 || slot_def.min > slot_def.max {
        errors.push(ValidateError::InvalidCargoSlotBounds {
            unit: owner,
            layout,
            slot,
            min: slot_def.min,
            max: slot_def.max,
        });
    }
    match &slot_def.filter {
        UnitFilter::UnitFilterInclude(UnitFilterInclude { include }) => {
            if include.is_empty() {
                errors.push(ValidateError::EmptyIncludeFilter { unit: owner, layout, slot });
            }
            for id in include {
                if (*id as usize) >= unit_count {
                    errors.push(ValidateError::UnknownCargoFilterUnit {
                        unit: owner,
                        filter_unit: UnitId::new(*id),
                    });
                }
            }
        }
        UnitFilter::UnitFilterExclude(UnitFilterExclude { exclude }) => {
            for id in exclude {
                if (*id as usize) >= unit_count {
                    errors.push(ValidateError::UnknownCargoFilterUnit {
                        unit: owner,
                        filter_unit: UnitId::new(*id),
                    });
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::{CargoLayout, CargoSlot, UnitAbilityCargo, UnitAbilityCargoAbility, UnitFilterInclude};

    #[test]
    fn rejects_empty_include_in_profile_validation() {
        let profile = UnitAbilityCargo {
            ability: UnitAbilityCargoAbility::Cargo,
            layouts: vec![CargoLayout {
                slots: vec![CargoSlot {
                    min: 0,
                    max: 1,
                    filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![] }),
                }],
            }],
        };
        let errors = validate_cargo_profile(UnitId::new(0), &profile, 5);
        assert!(errors.iter().any(|err| matches!(err, ValidateError::EmptyIncludeFilter { .. })));
    }
}
