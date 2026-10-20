//! Validation for domain [`Rules`] built from `GameConfig.rules` catalog maps.

use crate::domain::catalog::Resolve;
use std::collections::HashSet;
use std::mem::{Discriminant, discriminant};

use super::super::openapi_gen::{CargoSlot, StructureAbility, UnitAbilityBase, UnitAbilityCargo, UnitFilter, UnitFilterExclude, UnitFilterInclude};
use crate::domain::catalog::UnitId;
use crate::domain::rules::Rules;
use crate::domain::rules::{CatalogKind, ValidateError};

/// Validate catalog shape, cross-refs, and ability definitions.
pub(crate) fn validate_catalogs(rules: &Rules) -> Result<(), Vec<ValidateError>> {
    let mut errors = Vec::new();
    errors.extend(nonempty_catalog_errors(rules));
    errors.extend(reference_errors(rules));
    errors.extend(cargo_profile_errors(rules));
    errors.extend(support_ability_errors(rules));
    errors.extend(structure_ability_errors(rules));
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

fn nonempty_catalog_errors(rules: &Rules) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    for (kind, is_empty) in [
        (CatalogKind::Alliance, rules.alliances.is_empty()),
        (CatalogKind::Power, rules.powers.is_empty()),
        (CatalogKind::Unit, rules.units.is_empty()),
        (CatalogKind::Territory, rules.board.territories.is_empty()),
    ] {
        if is_empty {
            errors.push(ValidateError::NoValues { kind });
        }
    }
    errors
}

fn reference_errors(rules: &Rules) -> Vec<ValidateError> {
    let mut errors = Vec::new();

    for power_id in rules.iter_powers() {
        let power = power_id.resolve(&rules);
        if rules.try_alliance(power.alliance).is_err() {
            errors.push(ValidateError::UnknownAlliance {
                power: power_id,
                alliance: power.alliance,
            });
        }
    }

    // Territory::from_api already rejects an unknown original_owner while parsing rules.board.territories
    // (see Rules::territories_from_api), so there is nothing left to check here.

    errors
}

fn cargo_profile_errors(rules: &Rules) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    for unit in rules.iter_units() {
        if let Some(profile) = unit.cargo_profile() {
            errors.extend(validate_cargo_profile(unit.id, profile, &rules));
        }
    }
    errors
}

fn validate_cargo_profile(owner: UnitId, profile: &UnitAbilityCargo, rules: &Rules) -> Vec<ValidateError> {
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
            errors.extend(validate_cargo_slot(owner, layout_idx, slot_idx, slot, &rules));
        }
    }
    errors
}

fn validate_cargo_slot(owner: UnitId, layout: usize, slot: usize, slot_def: &CargoSlot, rules: &Rules) -> Vec<ValidateError> {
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
            rules,
        )
        .map(|filter_unit| ValidateError::UnknownCargoFilterUnit { unit: owner, filter_unit }),
    );
    errors
}

fn support_ability_errors(rules: &Rules) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    for unit in rules.iter_units() {
        for entry in &unit.abilities {
            if let Some(tech) = entry.requires_tech {
                let tech_id = crate::domain::catalog::TechId::new(tech);
                if rules.try_tech(tech_id).is_err() {
                    errors.push(ValidateError::UnknownTech(tech_id));
                }
            }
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
                    rules,
                )
                .map(|filter_unit| ValidateError::UnknownSupportFilterUnit { unit: unit.id, filter_unit }),
            );
        }
    }
    errors
}

fn structure_ability_errors(rules: &Rules) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    for (structure_id, structure) in &rules.structures {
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
        StructureAbility::StructureAbilityRocketLaunch(_) => "RocketLaunch",
    }
}

fn unknown_unit_ids<'a>(ids: &'a [u16], rules: &Rules) -> impl Iterator<Item = UnitId> + 'a {
    let unknown: Vec<UnitId> = ids
        .iter()
        .copied()
        .filter_map(|id| {
            let unit = UnitId::new(id);
            (!rules.units.contains_key(&unit)).then_some(unit)
        })
        .collect();
    unknown.into_iter()
}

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
    use crate::domain::structure::test::strategic_bombing_source;
    use std::collections::BTreeMap;

    fn test_unit(id: u16) -> crate::domain::catalog::Unit {
        crate::domain::catalog::Unit {
            id: UnitId::new(id),
            domain: crate::domain::api::openapi_gen::UnitDomain::Land,
            stats: crate::domain::api::openapi_gen::CombatStats::new(1, 1, 1, 1),
            hit_constraint: crate::domain::api::openapi_gen::HitConstraint::Any,
            abilities: vec![],
        }
    }

    #[test]
    fn unknown_unit_ids_skips_present() {
        let units: BTreeMap<_, _> = (0..4u16).map(|id| (UnitId::new(id), test_unit(id))).collect();
        let rules = Rules {
            alliances: BTreeMap::new(),
            powers: BTreeMap::new(),
            units,
            structures: BTreeMap::new(),
            techs: BTreeMap::new(),
            board: crate::domain::rules::Board::new(
                BTreeMap::new(),
                [] as [(crate::domain::catalog::TerritoryId, crate::domain::catalog::TerritoryId); 0],
            ),
            victory: crate::domain::rules::Victory::default(),
            options: Default::default(),
        };
        let bad: Vec<_> = unknown_unit_ids(&[0, 4, 2, 5], &rules).collect();
        assert_eq!(bad, vec![UnitId::new(4), UnitId::new(5)]);
    }

    #[test]
    fn rejects_empty_include_in_profile_validation() {
        let units = BTreeMap::from([(UnitId::new(0), test_unit(0))]);
        let rules = Rules {
            alliances: BTreeMap::new(),
            powers: BTreeMap::new(),
            units,
            structures: BTreeMap::new(),
            techs: BTreeMap::new(),
            board: crate::domain::rules::Board::new(
                BTreeMap::new(),
                [] as [(crate::domain::catalog::TerritoryId, crate::domain::catalog::TerritoryId); 0],
            ),
            victory: crate::domain::rules::Victory::default(),
            options: Default::default(),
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
        let errors = validate_cargo_profile(UnitId::new(0), &profile, &rules);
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
        let structure = crate::domain::catalog::Structure {
            id: StructureId::from_index(0),
            cost: 15,
            abilities: vec![
                StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                    ability: StructureAbilityMobilizeAbility::Mobilize,
                    cap: StructureCap::territory_ipc(),
                }),
                StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                    ability: StructureAbilityMobilizeAbility::Mobilize,
                    cap: StructureCap::double_territory_ipc(),
                }),
                StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
                    ability: StructureAbilityBombingTargetAbility::BombingTarget,
                    max_damage: StructureCap::double_territory_ipc(),
                    source: strategic_bombing_source(),
                }),
            ],
        };
        let rules = Rules {
            alliances: BTreeMap::new(),
            powers: BTreeMap::new(),
            units: BTreeMap::new(),
            structures: BTreeMap::from([(StructureId::from_index(0), structure)]),
            techs: BTreeMap::new(),
            board: crate::domain::rules::Board::new(
                BTreeMap::new(),
                [] as [(crate::domain::catalog::TerritoryId, crate::domain::catalog::TerritoryId); 0],
            ),
            victory: crate::domain::rules::Victory::default(),
            options: Default::default(),
        };
        let errors = structure_ability_errors(&rules);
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
