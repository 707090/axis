use std::collections::{BTreeSet, HashSet};
use std::mem::{Discriminant, discriminant};

use super::catalogs::Catalogs;
use super::ids::UnitId;
use super::{AllianceDef, CatalogResolved, PowerDef};
use crate::domain::api::openapi_gen::{CargoSlot, StructureAbility, UnitAbilityBase, UnitAbilityCargo, UnitFilter, UnitFilterExclude, UnitFilterInclude};
use crate::domain::ruleset::{CatalogKind, ValidateError};

pub(super) fn validate(catalogs: &Catalogs) -> Result<(), Vec<ValidateError>> {
    let mut errors = Vec::new();
    errors.extend(nonempty_catalog_errors(catalogs));
    check_unique_catalog_names(catalogs, &mut errors);
    errors.extend(reference_errors(catalogs));
    errors.extend(cargo_profile_errors(catalogs));
    errors.extend(support_ability_errors(catalogs));
    errors.extend(structure_ability_errors(catalogs));
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

// ---------------------------------------------------------------------------
// Catalog shape: non-empty collections and unique names
// ---------------------------------------------------------------------------

fn nonempty_catalog_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    for (kind, is_empty) in [
        (CatalogKind::Alliance, catalogs.alliances.is_empty()),
        (CatalogKind::Power, catalogs.powers.is_empty()),
        (CatalogKind::Unit, catalogs.units.is_empty()),
        (CatalogKind::Territory, catalogs.territories.is_empty()),
    ] {
        if is_empty {
            errors.push(ValidateError::NoValues { kind });
        }
    }
    errors
}

fn check_unique_catalog_names(catalogs: &Catalogs, errors: &mut Vec<ValidateError>) {
    check_unique_names(
        CatalogKind::Alliance,
        catalogs.alliances.values().map(|alliance| alliance.name.as_str()),
        errors,
    );
    check_unique_names(CatalogKind::Power, catalogs.powers.values().map(|power| power.name.as_str()), errors);
    check_unique_names(CatalogKind::Unit, catalogs.units.values().map(|unit| unit.name.as_str()), errors);
    check_unique_names(CatalogKind::Territory, catalogs.territories.values().map(|territory| territory.name()), errors);
    check_unique_names(
        CatalogKind::Structure,
        catalogs.structures.values().map(|structure| structure.name.as_str()),
        errors,
    );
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

// ---------------------------------------------------------------------------
// Cross-catalog references
// ---------------------------------------------------------------------------

fn reference_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();

    for power in catalogs.iter_powers() {
        if AllianceDef::from_wire(&catalogs, &(power.alliance)).is_err() {
            errors.push(ValidateError::UnknownAlliance {
                power: power.id,
                alliance: power.alliance,
            });
        }
    }

    for (id, territory) in &catalogs.territories {
        if let Some(power) = territory.original_owner() {
            if PowerDef::from_wire(&catalogs, &(power)).is_err() {
                errors.push(ValidateError::UnknownOriginalOwner { territory: *id, power });
            }
        }
    }

    errors
}

// ---------------------------------------------------------------------------
// Unit abilities: cargo + support
// ---------------------------------------------------------------------------

fn cargo_profile_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    for unit in catalogs.iter_units() {
        if let Some(profile) = unit.cargo_profile() {
            errors.extend(validate_cargo_profile(unit.id, profile, catalogs));
        }
    }
    errors
}

fn validate_cargo_profile(owner: UnitId, profile: &UnitAbilityCargo, catalogs: &Catalogs) -> Vec<ValidateError> {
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
            errors.extend(validate_cargo_slot(owner, layout_idx, slot_idx, slot, catalogs));
        }
    }
    errors
}

fn validate_cargo_slot(owner: UnitId, layout: usize, slot: usize, slot_def: &CargoSlot, catalogs: &Catalogs) -> Vec<ValidateError> {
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
    if let UnitFilter::UnitFilterInclude(UnitFilterInclude { include }) = &slot_def.filter {
        if include.is_empty() {
            errors.push(ValidateError::EmptyIncludeFilter { unit: owner, layout, slot });
        }
    }
    errors.extend(
        unknown_unit_ids(
            match &slot_def.filter {
                UnitFilter::UnitFilterInclude(UnitFilterInclude { include }) => include.as_slice(),
                UnitFilter::UnitFilterExclude(UnitFilterExclude { exclude }) => exclude.as_slice(),
            },
            catalogs,
        )
        .map(|filter_unit| ValidateError::UnknownCargoFilterUnit { unit: owner, filter_unit }),
    );
    errors
}

fn support_ability_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();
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
            if let UnitFilter::UnitFilterInclude(UnitFilterInclude { include }) = &support.targets
                && include.is_empty()
            {
                errors.push(ValidateError::EmptySupportIncludeFilter { unit: unit.id });
            }
            errors.extend(
                unknown_unit_ids(
                    match &support.targets {
                        UnitFilter::UnitFilterInclude(UnitFilterInclude { include }) => include.as_slice(),
                        UnitFilter::UnitFilterExclude(UnitFilterExclude { exclude }) => exclude.as_slice(),
                    },
                    catalogs,
                )
                .map(|filter_unit| ValidateError::UnknownSupportFilterUnit { unit: unit.id, filter_unit }),
            );
        }
    }
    errors
}

// ---------------------------------------------------------------------------
// Structure abilities
// ---------------------------------------------------------------------------

fn structure_ability_errors(catalogs: &Catalogs) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    for (structure_id, structure) in &catalogs.structures {
        for ability in duplicate_discriminants(&structure.abilities) {
            errors.push(ValidateError::DuplicateStructureAbility {
                structure: *structure_id,
                ability: structure_ability_label(ability),
            });
        }
    }
    errors
}

fn structure_ability_label(ability: &StructureAbility) -> &'static str {
    match ability {
        StructureAbility::StructureAbilityMobilize(_) => "Mobilize",
        StructureAbility::StructureAbilityBombingTarget(_) => "BombingTarget",
    }
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Catalog unit ids in `ids` that are not present in `catalogs.units`.
fn unknown_unit_ids<'a>(ids: &'a [u16], catalogs: &'a Catalogs) -> impl Iterator<Item = UnitId> + 'a {
    ids.iter().copied().filter_map(move |id| {
        let unit = UnitId::new(id);
        (!catalogs.units.contains_key(&unit)).then_some(unit)
    })
}

/// Enum variants (by discriminant) that appear more than once in `items`.
///
/// Yields one representative item per duplicated variant — useful for catalog
/// lists that must not repeat the same ability/kind with different payloads.
fn duplicate_discriminants<'a, T>(items: impl IntoIterator<Item = &'a T>) -> Vec<&'a T> {
    let mut seen: HashSet<Discriminant<T>> = HashSet::new();
    let mut reported: HashSet<Discriminant<T>> = HashSet::new();
    let mut duplicates = Vec::new();
    for item in items {
        let kind = discriminant(item);
        if !seen.insert(kind) && reported.insert(kind) {
            duplicates.push(item);
        }
    }
    duplicates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::{
        CargoLayout, CargoSlot, StructureAbilityBombingTarget, StructureAbilityBombingTargetAbility, StructureAbilityMobilize, StructureAbilityMobilizeAbility,
        StructureCap, UnitAbilityCargo, UnitAbilityCargoAbility, UnitFilterInclude,
    };
    use crate::domain::catalog::ids::StructureId;
    use std::collections::BTreeMap;

    #[test]
    fn unknown_unit_ids_skips_present() {
        let catalogs = Catalogs {
            alliances: BTreeMap::new(),
            powers: BTreeMap::new(),
            units: (0..4u16)
                .map(|id| {
                    (
                        UnitId::new(id),
                        crate::domain::api::openapi_gen::Unit::new(
                            format!("U{id}"),
                            crate::domain::api::openapi_gen::UnitDomain::Land,
                            crate::domain::api::openapi_gen::CombatStats::new(1, 1, 1, 1),
                            crate::domain::api::openapi_gen::HitConstraint::Any,
                            [],
                        ),
                    )
                })
                .collect(),
            territories: BTreeMap::new(),
            structures: BTreeMap::new(),
        };
        let bad: Vec<_> = unknown_unit_ids(&[0, 4, 2, 5], &catalogs).collect();
        assert_eq!(bad, vec![UnitId::new(4), UnitId::new(5)]);
    }

    #[test]
    fn rejects_empty_include_in_profile_validation() {
        let catalogs = Catalogs {
            alliances: BTreeMap::new(),
            powers: BTreeMap::new(),
            units: BTreeMap::from([(
                UnitId::new(0),
                crate::domain::api::openapi_gen::Unit::new(
                    "U0",
                    crate::domain::api::openapi_gen::UnitDomain::Land,
                    crate::domain::api::openapi_gen::CombatStats::new(1, 1, 1, 1),
                    crate::domain::api::openapi_gen::HitConstraint::Any,
                    [],
                ),
            )]),
            territories: BTreeMap::new(),
            structures: BTreeMap::new(),
        };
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
        let errors = validate_cargo_profile(UnitId::new(0), &profile, &catalogs);
        assert!(errors.iter().any(|err| matches!(err, ValidateError::EmptyIncludeFilter { .. })));
    }

    #[test]
    fn duplicate_discriminants_reports_each_repeated_variant_once() {
        #[derive(Debug)]
        enum Sample {
            A(u8),
            B(u8),
        }
        let items = [Sample::A(1), Sample::B(2), Sample::A(3), Sample::A(4), Sample::B(5)];
        let dupes = duplicate_discriminants(&items);
        assert_eq!(dupes.len(), 2);
        assert!(matches!(dupes[0], Sample::A(3)));
        assert!(matches!(dupes[1], Sample::B(5)));
    }

    #[test]
    fn structure_ability_errors_rejects_duplicate_kinds() {
        let structure = crate::domain::api::openapi_gen::Structure::new(
            "Factory",
            15,
            [
                StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                    ability: StructureAbilityMobilizeAbility::Mobilize,
                    cap: StructureCap::TerritoryIpc,
                }),
                StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                    ability: StructureAbilityMobilizeAbility::Mobilize,
                    cap: StructureCap::DoubleTerritoryIpc,
                }),
                StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
                    ability: StructureAbilityBombingTargetAbility::BombingTarget,
                    max_damage: StructureCap::DoubleTerritoryIpc,
                }),
            ],
        );
        let catalogs = Catalogs {
            alliances: BTreeMap::new(),
            powers: BTreeMap::new(),
            units: BTreeMap::new(),
            territories: BTreeMap::new(),
            structures: BTreeMap::from([(StructureId::from_index(0), structure)]),
        };
        let errors = structure_ability_errors(&catalogs);
        assert_eq!(errors.len(), 1);
        assert!(matches!(
            &errors[0],
            ValidateError::DuplicateStructureAbility {
                structure,
                ability: "Mobilize"
            } if *structure == StructureId::from_index(0)
        ));
    }
}
