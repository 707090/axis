use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use super::unit_stack::UnitStack;
use super::unit_stacks::UnitStacks;
use crate::action::{MobilizationError, NextPhaseError};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::catalog::{PowerDef, TerritoryDef};

/// Units grouped by the territory they occupy or will be placed on.
///
/// Keys are [`TerritoryDef`]; [`TerritoryDef`] implements [`Borrow`]`<`[`TerritoryId`]`>`,
/// so the deref'd [`BTreeMap`] supports `get` / `get_mut` / `remove` with `&TerritoryId`.
///
/// Empty [`UnitStacks`] are dropped on insertion. [`Self::merge`] and [`Self::place`]
/// reject stacks whose unit domain is incompatible with the target territory.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PlacedUnitStacks<'a> {
    inner: BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>,
}

impl<'a> PlacedUnitStacks<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(stacks: BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>) -> Result<Self, NextPhaseError> {
        let mut placed = Self::new();
        for (territory, territory_stacks) in stacks {
            for stack in territory_stacks {
                placed.merge(territory, stack)?;
            }
        }
        Ok(placed)
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (TerritoryDef<'a>, &UnitStacks<'a>)> {
        self.inner.iter().map(|(territory, stacks)| (*territory, stacks))
    }

    pub fn or_default_stacks(&mut self, territory: TerritoryDef<'a>) -> &mut UnitStacks<'a> {
        self.inner.entry(territory).or_default()
    }

    /// Merge `stack` into `territory` when the unit domain is compatible with the territory.
    pub fn merge(&mut self, territory: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), NextPhaseError> {
        if !stack.unit.domain.allowed_on(territory.kind) {
            return Err(NextPhaseError::DomainMismatch {
                unit: stack.unit.wire().clone(),
                territory: territory.wire().clone(),
            });
        }
        self.inner.entry(territory).or_default().merge(stack);
        if self.inner.get(&territory.id).is_some_and(UnitStacks::is_empty) {
            self.inner.remove(&territory.id);
        }
        Ok(())
    }

    /// Place `stack` on `territory` after domain and ownership checks.
    ///
    /// `owner` is the current controller of `territory`. Land units (and air
    /// units on land) may only be placed when that controller is the stack's power.
    pub fn place(&mut self, territory: TerritoryDef<'a>, territory_owner: Option<PowerDef<'a>>, stack: UnitStack<'a>) -> Result<(), MobilizationError> {
        let territory_id = territory.id;
        let unit = stack.unit;
        if !unit.domain.allowed_on(territory.kind) {
            return Err(MobilizationError::DomainMismatch {
                unit: unit.wire().clone(),
                territory: territory.wire().clone(),
            });
        }
        let territory_owned_by_stack = territory_owner.map(|power| power == stack.power).unwrap_or(false);
        match unit.domain {
            UnitDomain::Land => {
                if !territory_owned_by_stack {
                    return Err(MobilizationError::UnownedPlacement(territory_id));
                }
            }
            UnitDomain::Air => {
                if territory.kind == TerritoryKind::Land && !territory_owned_by_stack {
                    return Err(MobilizationError::UnownedPlacement(territory_id));
                }
            }
            UnitDomain::Sea => {}
        }
        self.merge(territory, stack).map_err(|err| match err {
            NextPhaseError::DomainMismatch { unit, territory } => MobilizationError::DomainMismatch { unit, territory },
            other => panic!("unexpected placement merge error: {other:?}"),
        })
    }
}

impl<'a> Deref for PlacedUnitStacks<'a> {
    type Target = BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> DerefMut for PlacedUnitStacks<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl<'a> IntoIterator for PlacedUnitStacks<'a> {
    type Item = (TerritoryDef<'a>, UnitStacks<'a>);
    type IntoIter = std::collections::btree_map::IntoIter<TerritoryDef<'a>, UnitStacks<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'a, 'b> IntoIterator for &'b PlacedUnitStacks<'a> {
    type Item = (&'b TerritoryDef<'a>, &'b UnitStacks<'a>);
    type IntoIter = std::collections::btree_map::Iter<'b, TerritoryDef<'a>, UnitStacks<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl<'a> From<BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>> for PlacedUnitStacks<'a> {
    fn from(stacks: BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>) -> Self {
        Self::from_map(stacks).expect("placed stacks must match territory domains")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{MobilizationError, NextPhaseError};
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::loaded::LoadedRuleset;

    #[test]
    fn merge_rejects_land_unit_on_sea() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let sea = loaded.catalogs.territory(TerritoryId::new(2)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 1);
        let err = placed.merge(sea, infantry).unwrap_err();
        assert!(matches!(err, NextPhaseError::DomainMismatch { .. }));
    }

    #[test]
    fn place_rejects_land_unit_on_sea() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let sea = loaded.catalogs.territory(TerritoryId::new(2)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 1);
        let err = placed.place(sea, None, infantry).unwrap_err();
        assert!(matches!(err, MobilizationError::DomainMismatch { .. }));
    }

    #[test]
    fn place_rejects_unowned_land() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let eastland = loaded.catalogs.territory(TerritoryId::new(0)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let blue = loaded.catalogs.power_at(PowerId::new(1));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 1);
        let err = placed.place(eastland, Some(blue), infantry).unwrap_err();
        assert_eq!(err, MobilizationError::UnownedPlacement(TerritoryId::new(0)));
    }

    #[test]
    fn place_merges_onto_owned_land() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let eastland = loaded.catalogs.territory(TerritoryId::new(0)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 2);
        placed.place(eastland, Some(red), infantry).unwrap();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed.get(&TerritoryId::new(0)).unwrap()[0].count, 2);
    }
}
