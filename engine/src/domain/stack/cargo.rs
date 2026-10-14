use crate::domain::catalog::Resolve;
use std::collections::BTreeMap;

use super::{UnitStack, UnitStacks};
use crate::domain::api::openapi_gen::{
    CargoLayout, CargoSlot, UnitAbilityCargo, UnitFilter, UnitFilterExclude, UnitFilterInclude, UnitStacks as WireUnitStacks,
};
use crate::domain::catalog::UnitId;
use crate::domain::rules::Rules;

pub fn unit_matches_filter(unit_id: UnitId, filter: &UnitFilter) -> bool {
    let id = unit_id.get();
    match filter {
        UnitFilter::UnitFilterInclude(UnitFilterInclude { include }) => include.contains(&id),
        UnitFilter::UnitFilterExclude(UnitFilterExclude { exclude }) => !exclude.contains(&id),
    }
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

pub fn counts_from_stacks(stacks: &UnitStacks) -> BTreeMap<UnitId, u16> {
    let mut counts = BTreeMap::new();
    for stack in stacks.iter() {
        *counts.entry(stack.unit).or_insert(0) += stack.count;
    }
    counts
}

pub fn cargo_matches(profile: &UnitAbilityCargo, cargo: &UnitStacks) -> bool {
    let counts = counts_from_stacks(cargo);
    if counts.values().all(|count| *count == 0) {
        return true;
    }
    profile.layouts.iter().any(|layout| layout_matches(layout, &counts))
}

/// Whether `carrier`'s hold plus `additions` still matches its cargo profile.
pub fn carrier_can_accept_cargoes(rules: &Rules, carrier: &UnitStack, additions: &[UnitStack]) -> bool {
    let Some(profile) = carrier.unit.resolve(&rules).cargo_profile() else {
        return false;
    };
    let Some(hold) = carrier.abilities(rules).cargo() else {
        return false;
    };
    let mut merged = hold.clone();
    for add in additions {
        merged.merge(add.clone());
    }
    cargo_matches(profile, &merged)
}

pub fn wire_cargo_matches(profile: &UnitAbilityCargo, cargo: &WireUnitStacks) -> bool {
    let counts = counts_from_wire(cargo);
    if counts.values().all(|count| *count == 0) {
        return true;
    }
    profile.layouts.iter().any(|layout| layout_matches(layout, &counts))
}

pub fn layout_matches(layout: &CargoLayout, counts: &BTreeMap<UnitId, u16>) -> bool {
    try_slots(&layout.slots, 0, counts, &BTreeMap::new())
}

/// Whether `profile` defines at least one slot that can carry `unit`.
pub fn cargo_accepts_unit(profile: &UnitAbilityCargo, unit: UnitId) -> bool {
    profile.layouts.iter().any(|layout| layout.slots.iter().any(|slot| unit_matches_filter(unit, &slot.filter)))
}

/// Whether `cargo` can absorb `add_count` more of `unit` under `profile`.
pub fn cargo_has_capacity_for_unit(profile: &UnitAbilityCargo, cargo: &UnitStacks, unit: UnitId, add_count: u16) -> bool {
    let mut counts = counts_from_stacks(cargo);
    *counts.entry(unit).or_insert(0) = counts.get(&unit).copied().unwrap_or(0).saturating_add(add_count);
    profile.layouts.iter().any(|layout| layout_matches(layout, &counts))
}

/// Maximum additional count of `unit` that `cargo` can absorb under `profile`.
pub fn cargo_remaining_capacity_for_unit(profile: &UnitAbilityCargo, cargo: &UnitStacks, unit: UnitId) -> u16 {
    if !cargo_accepts_unit(profile, unit) {
        return 0;
    }
    let upper = profile.layouts.iter().flat_map(|layout| layout.slots.iter()).filter(|slot| unit_matches_filter(unit, &slot.filter)).map(|slot| slot.max).sum();
    let mut remaining = 0u16;
    for add in 1..=upper {
        if cargo_has_capacity_for_unit(profile, cargo, unit, add) {
            remaining = add;
        } else {
            break;
        }
    }
    remaining
}

fn try_slots(slots: &[CargoSlot], slot_idx: usize, remaining: &BTreeMap<UnitId, u16>, slot_take: &BTreeMap<UnitId, u16>) -> bool {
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
    use crate::domain::api::openapi_gen::{CargoLayout, CargoSlot, UnitAbilityCargo, UnitAbilityCargoAbility, UnitFilterInclude};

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
                        filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INF] }),
                    },
                    CargoSlot {
                        min: 0,
                        max: 1,
                        filter: UnitFilter::UnitFilterInclude(UnitFilterInclude {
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
                    filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![4] }),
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
                filter: UnitFilter::UnitFilterExclude(UnitFilterExclude { exclude: vec![] }),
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
                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![] }),
            }],
        };
        let counts = BTreeMap::from([(UnitId::new(INF), 1)]);
        assert!(!layout_matches(&layout, &counts));
    }

    #[test]
    fn transport_with_infantry_cargo_setup_validates() {
        use crate::domain::api::convert::test::{wire_stack_carrier, wire_stack_new};
        use crate::domain::catalog::test::{UNIT_INFANTRY, UNIT_TRANSPORT};
        use crate::domain::rules::test::red_land_sea;

        let game_config = red_land_sea()
            .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
            .stack(1u16, wire_stack_carrier(0u16, 1u16, vec![Box::new(wire_stack_new(0u16, 0u16, 1))]))
            .expect_build("transport cargo setup");
        game_config.validate().expect("transport with infantry cargo validates");
    }
}
