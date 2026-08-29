use std::collections::BTreeMap;

use super::catalog::UnitId;
use super::ruleset::ValidateError;
use super::stack::UnitStacks;
use crate::domain::api::openapi_gen::{
    CargoLayout, CargoSlot, CargoUnitFilter, CargoUnitFilterExclude, CargoUnitFilterInclude,
    UnitAbility, UnitAbilityCargo, UnitStacks as WireUnitStacks,
};

pub fn unit_matches_filter(unit_id: UnitId, filter: &CargoUnitFilter) -> bool {
    let id = unit_id.get();
    match filter {
        CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include }) => {
            include.contains(&id)
        }
        CargoUnitFilter::CargoUnitFilterExclude(CargoUnitFilterExclude { exclude }) => {
            !exclude.contains(&id)
        }
    }
}

pub fn cargo_profile<'a>(abilities: &'a [UnitAbility]) -> Option<&'a UnitAbilityCargo> {
    abilities.iter().find_map(|entry| match entry {
        UnitAbility::UnitAbilityCargo(profile) => Some(profile),
        _ => None,
    })
}

pub fn validate_cargo_profile(
    owner: UnitId,
    profile: &UnitAbilityCargo,
    unit_count: usize,
) -> Vec<ValidateError> {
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
            errors.extend(validate_slot(owner, layout_idx, slot_idx, slot, unit_count));
        }
    }
    errors
}

fn validate_slot(
    owner: UnitId,
    layout: usize,
    slot: usize,
    slot_def: &CargoSlot,
    unit_count: usize,
) -> Vec<ValidateError> {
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
        CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include }) => {
            if include.is_empty() {
                errors.push(ValidateError::EmptyIncludeFilter {
                    unit: owner,
                    layout,
                    slot,
                });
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
        CargoUnitFilter::CargoUnitFilterExclude(CargoUnitFilterExclude { exclude }) => {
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

pub fn counts_from_wire(stacks: &WireUnitStacks) -> BTreeMap<UnitId, u16> {
    let mut counts = BTreeMap::new();
    for stack in stacks {
        let unit = crate::domain::api::convert::wire_stack_unit(stack);
        let count = crate::domain::api::convert::wire_stack_count(stack);
        *counts.entry(unit).or_insert(0) = counts.get(&unit).copied().unwrap_or(0) + count;
    }
    counts
}

pub fn counts_from_stacks(stacks: &UnitStacks<'_>) -> BTreeMap<UnitId, u16> {
    let mut counts = BTreeMap::new();
    for stack in stacks.iter() {
        *counts.entry(stack.unit.id).or_insert(0) += stack.count;
    }
    counts
}

pub fn cargo_matches(profile: &UnitAbilityCargo, cargo: &UnitStacks<'_>) -> bool {
    let counts = counts_from_stacks(cargo);
    if counts.values().all(|count| *count == 0) {
        return true;
    }
    profile
        .layouts
        .iter()
        .any(|layout| layout_matches(layout, &counts))
}

pub fn wire_cargo_matches(profile: &UnitAbilityCargo, cargo: &WireUnitStacks) -> bool {
    let counts = counts_from_wire(cargo);
    if counts.values().all(|count| *count == 0) {
        return true;
    }
    profile
        .layouts
        .iter()
        .any(|layout| layout_matches(layout, &counts))
}

pub fn layout_matches(layout: &CargoLayout, counts: &BTreeMap<UnitId, u16>) -> bool {
    try_slots(&layout.slots, 0, counts, &BTreeMap::new())
}

/// Whether `profile` defines at least one slot that can carry `unit`.
pub fn cargo_accepts_unit(profile: &UnitAbilityCargo, unit: UnitId) -> bool {
    profile.layouts.iter().any(|layout| {
        layout
            .slots
            .iter()
            .any(|slot| unit_matches_filter(unit, &slot.filter))
    })
}

/// Whether `cargo` can absorb `add_count` more of `unit` under `profile`.
pub fn cargo_has_capacity_for_unit(
    profile: &UnitAbilityCargo,
    cargo: &UnitStacks<'_>,
    unit: UnitId,
    add_count: u16,
) -> bool {
    let mut counts = counts_from_stacks(cargo);
    *counts.entry(unit).or_insert(0) = counts
        .get(&unit)
        .copied()
        .unwrap_or(0)
        .saturating_add(add_count);
    profile
        .layouts
        .iter()
        .any(|layout| layout_matches(layout, &counts))
}

fn try_slots(
    slots: &[CargoSlot],
    slot_idx: usize,
    remaining: &BTreeMap<UnitId, u16>,
    slot_take: &BTreeMap<UnitId, u16>,
) -> bool {
    if slot_idx >= slots.len() {
        return remaining.values().all(|count| *count == 0);
    }

    let slot = &slots[slot_idx];
    let assigned: u16 = slot_take.values().copied().sum();

    if assigned > slot.max {
        return false;
    }

    if assigned >= slot.min {
        let mut next_remaining = remaining.clone();
        for (unit, taken) in slot_take {
            if let Some(left) = next_remaining.get_mut(unit) {
                *left -= taken;
            }
        }
        if try_slots(slots, slot_idx + 1, &next_remaining, &BTreeMap::new()) {
            return true;
        }
    }

    if assigned == slot.max {
        return false;
    }

    for (unit, &available) in remaining {
        if available == 0 || !unit_matches_filter(*unit, &slot.filter) {
            continue;
        }
        let already = slot_take.get(unit).copied().unwrap_or(0);
        if already >= available {
            continue;
        }
        let mut next_take = slot_take.clone();
        *next_take.entry(*unit).or_insert(0) += 1;
        if try_slots(slots, slot_idx, remaining, &next_take) {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::{
        CargoLayout, CargoSlot, CargoUnitFilterInclude, UnitAbilityCargo, UnitAbilityCargoAbility,
    };
    use crate::domain::loaded::LoadedRuleset;

    const INF: u16 = 0;
    const ART: u16 = 1;
    const TANK: u16 = 2;
    const AAA: u16 = 3;

    fn transport_profile() -> UnitAbilityCargo {
        UnitAbilityCargo {
            ability: UnitAbilityCargoAbility::Cargo,
            layouts: vec![CargoLayout {
                slots: vec![
                    CargoSlot {
                        min: 0,
                        max: 1,
                        filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude {
                            include: vec![INF],
                        }),
                    },
                    CargoSlot {
                        min: 0,
                        max: 1,
                        filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude {
                            include: vec![INF, ART, TANK, AAA],
                        }),
                    },
                ],
            }],
        }
    }

    fn carrier_profile() -> UnitAbilityCargo {
        UnitAbilityCargo {
            ability: UnitAbilityCargoAbility::Cargo,
            layouts: vec![CargoLayout {
                slots: vec![CargoSlot {
                    min: 0,
                    max: 2,
                    filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude {
                        include: vec![4],
                    }),
                }],
            }],
        }
    }

    #[test]
    fn accepts_two_infantry_on_transport_layout() {
        let profile = transport_profile();
        let counts = BTreeMap::from([(UnitId::new(INF), 2)]);
        assert!(profile.layouts.iter().any(|l| layout_matches(l, &counts)));
    }

    #[test]
    fn accepts_infantry_plus_tank() {
        let profile = transport_profile();
        let counts = BTreeMap::from([(UnitId::new(INF), 1), (UnitId::new(TANK), 1)]);
        assert!(profile.layouts.iter().any(|l| layout_matches(l, &counts)));
    }

    #[test]
    fn accepts_single_infantry_partial_load() {
        let profile = transport_profile();
        let counts = BTreeMap::from([(UnitId::new(INF), 1)]);
        assert!(profile.layouts.iter().any(|l| layout_matches(l, &counts)));
    }

    #[test]
    fn rejects_two_tanks() {
        let profile = transport_profile();
        let counts = BTreeMap::from([(UnitId::new(TANK), 2)]);
        assert!(!profile.layouts.iter().any(|l| layout_matches(l, &counts)));
    }

    #[test]
    fn accepts_up_to_two_fighters_on_carrier() {
        let profile = carrier_profile();
        let one = BTreeMap::from([(UnitId::new(4), 1)]);
        let two = BTreeMap::from([(UnitId::new(4), 2)]);
        assert!(profile.layouts.iter().any(|l| layout_matches(l, &one)));
        assert!(profile.layouts.iter().any(|l| layout_matches(l, &two)));
    }

    #[test]
    fn exclude_empty_accepts_any_unit() {
        let layout = CargoLayout {
            slots: vec![CargoSlot {
                min: 0,
                max: 2,
                filter: CargoUnitFilter::CargoUnitFilterExclude(CargoUnitFilterExclude {
                    exclude: vec![],
                }),
            }],
        };
        let counts = BTreeMap::from([(UnitId::new(TANK), 2)]);
        assert!(layout_matches(&layout, &counts));
    }

    #[test]
    fn include_empty_matches_nothing() {
        let layout = CargoLayout {
            slots: vec![CargoSlot {
                min: 0,
                max: 1,
                filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude {
                    include: vec![],
                }),
            }],
        };
        let counts = BTreeMap::from([(UnitId::new(INF), 1)]);
        assert!(!layout_matches(&layout, &counts));
    }

    #[test]
    fn rejects_empty_include_in_profile_validation() {
        let profile = UnitAbilityCargo {
            ability: UnitAbilityCargoAbility::Cargo,
            layouts: vec![CargoLayout {
                slots: vec![CargoSlot {
                    min: 0,
                    max: 1,
                    filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude {
                        include: vec![],
                    }),
                }],
            }],
        };
        let errors = validate_cargo_profile(UnitId::new(0), &profile, 5);
        assert!(
            errors
                .iter()
                .any(|err| matches!(err, ValidateError::EmptyIncludeFilter { .. }))
        );
    }

    #[test]
    fn aa_1942_ruleset_setup_cargo_is_valid() {
        let path = format!("{}/config/aa_1942.json", env!("CARGO_MANIFEST_DIR"));
        let loaded = LoadedRuleset::from_json_path(path).expect("1942 ruleset loads");
        loaded.validate().expect("1942 validates");
    }
}
