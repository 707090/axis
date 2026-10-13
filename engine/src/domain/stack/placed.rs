use std::collections::BTreeMap;
use crate::domain::catalog::Resolve;

use educe::Educe;

use super::unit_stack::UnitStack;
use super::unit_stacks::UnitStacks;
use crate::action::MovementError;
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{CatalogResolved, Catalogs, Territory, TerritoryId};
use crate::domain::ruleset::ValidateError;

/// Units grouped by the territory they occupy or will be placed on.
///
/// Keys are [`TerritoryDef`]; [`TerritoryDef`] implements [`Borrow`]`<`[`TerritoryId`]`>`,
/// so the deref'd [`BTreeMap`] supports `get` / `get_mut` / `remove` with `&TerritoryId`.
///
/// Empty [`UnitStacks`] are dropped on insertion. [`Self::merge`] rejects stacks whose unit
/// domain is incompatible with the target territory -- which needs catalog data, hence `catalogs`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref, DerefMut)]
pub struct PlacedUnitStacks {
    #[educe(Deref, DerefMut)]
    inner: BTreeMap<Territory, UnitStacks>,
}

impl PlacedUnitStacks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(catalogs: &Catalogs, stacks: BTreeMap<Territory, UnitStacks>) -> Result<Self, MovementError> {
        let mut placed = Self::new();
        for (territory, territory_stacks) in stacks {
            for stack in territory_stacks {
                placed.merge(catalogs, territory, stack)?;
            }
        }
        Ok(placed)
    }

    pub fn or_default_stacks(&mut self, territory: Territory) -> &mut UnitStacks {
        self.inner.entry(territory).or_default()
    }

    /// Merge `stack` into `territory` when the unit domain is compatible with the territory.
    pub fn merge(&mut self, catalogs: &Catalogs, territory: Territory, stack: UnitStack) -> Result<(), MovementError> {
        let domain = stack.unit.resolve(&catalogs).domain;
        if !domain.allowed_on(territory.kind) {
            return Err(MovementError::DomainMismatch {
                unit: stack.unit,
                territory: territory.id,
            });
        }
        self.inner.entry(territory).or_default().merge(stack);
        Ok(())
    }
}

impl CatalogResolved for PlacedUnitStacks {
    type Input = BTreeMap<TerritoryId, openapi_gen::UnitStacks>;
    type Output = PlacedUnitStacks;

    fn from_wire(catalogs: &Catalogs, placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>) -> Result<PlacedUnitStacks, ValidateError> {
        let mut placed = PlacedUnitStacks::new();
        for (territory_id, stacks) in placements {
            let territory = territory_id.resolve(&catalogs).clone();
            let stacks = UnitStacks::from_wire(&catalogs, stacks)?;
            for stack in stacks {
                let unit_id = stack.unit;
                let domain = unit_id.resolve(&catalogs).domain;
                placed.merge(catalogs, territory, stack).map_err(|err| match err {
                    MovementError::DomainMismatch { .. } => ValidateError::DomainMismatch {
                        unit: unit_id,
                        domain,
                        territory: *territory_id,
                        kind: territory.kind,
                    },
                    other => panic!("unexpected placement error: {other:?}"),
                })?;
            }
        }
        Ok(placed)
    }

    fn to_wire(catalogs: &Catalogs, placed: &PlacedUnitStacks) -> BTreeMap<TerritoryId, openapi_gen::UnitStacks> {
        placed.iter().map(|(territory, stacks)| (territory.id, UnitStacks::to_wire(&catalogs, stacks))).collect()
    }
}

impl IntoIterator for PlacedUnitStacks {
    type Item = (Territory, UnitStacks);
    type IntoIter = std::collections::btree_map::IntoIter<Territory, UnitStacks>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'b> IntoIterator for &'b PlacedUnitStacks {
    type Item = (&'b Territory, &'b UnitStacks);
    type IntoIter = std::collections::btree_map::Iter<'b, Territory, UnitStacks>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::MovementError;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};

    #[test]
    fn merge_rejects_land_unit_on_sea() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut placed = PlacedUnitStacks::new();
        let sea = catalogs.try_territory(TerritoryId::new(2)).map(|t| t.clone()).unwrap();
        let red = *PowerId::new(0).resolve(&catalogs);
        let infantry = UnitStack::new(red, UnitId::new(0).resolve(&catalogs).clone(), 1);
        let err = placed.merge(&catalogs, sea, infantry).unwrap_err();
        assert!(matches!(err, MovementError::DomainMismatch { .. }));
    }

    #[test]
    fn merges_onto_owned_land() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut placed = PlacedUnitStacks::new();
        let eastland = catalogs.try_territory(TerritoryId::new(0)).map(|t| t.clone()).unwrap();
        let red = *PowerId::new(0).resolve(&catalogs);
        let infantry = UnitStack::new(red, UnitId::new(0).resolve(&catalogs).clone(), 2);
        placed.merge(&catalogs, eastland, infantry).unwrap();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed.get(&TerritoryId::new(0)).unwrap()[0].count, 2);
    }
}
