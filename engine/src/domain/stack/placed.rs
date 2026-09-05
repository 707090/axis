use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use super::unit_stack::UnitStack;
use super::unit_stacks::UnitStacks;
use crate::action::MovementError;
use crate::domain::catalog::TerritoryDef;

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

    pub fn from_map(stacks: BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>) -> Result<Self, MovementError> {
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
    pub fn merge(&mut self, territory: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), MovementError> {
        if !stack.unit.domain.allowed_on(territory.kind) {
            return Err(MovementError::DomainMismatch {
                unit: stack.unit.wire().clone(),
                territory: territory.wire().clone(),
            });
        }
        self.inner.entry(territory).or_default().merge(stack);
        Ok(())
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
    use crate::action::MovementError;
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
        assert!(matches!(err, MovementError::DomainMismatch { .. }));
    }

    #[test]
    fn merges_onto_owned_land() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let eastland = loaded.catalogs.territory(TerritoryId::new(0)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 2);
        placed.merge(eastland, infantry).unwrap();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed.get(&TerritoryId::new(0)).unwrap()[0].count, 2);
    }
}
