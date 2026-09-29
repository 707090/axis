use std::collections::BTreeMap;

use educe::Educe;

use super::unit_stack::UnitStack;
use super::unit_stacks::UnitStacks;
use crate::action::MovementError;
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{CatalogResolved, Catalogs, TerritoryDef, TerritoryId};
use crate::domain::ruleset::ValidateError;

/// Units grouped by the territory they occupy or will be placed on.
///
/// Keys are [`TerritoryDef`]; [`TerritoryDef`] implements [`Borrow`]`<`[`TerritoryId`]`>`,
/// so the deref'd [`BTreeMap`] supports `get` / `get_mut` / `remove` with `&TerritoryId`.
///
/// Empty [`UnitStacks`] are dropped on insertion. [`Self::merge`] and [`Self::place`]
/// reject stacks whose unit domain is incompatible with the target territory.
#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref, DerefMut)]
pub struct PlacedUnitStacks<'a> {
    #[educe(Deref, DerefMut)]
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

    pub fn or_default_stacks(&mut self, territory: TerritoryDef<'a>) -> &mut UnitStacks<'a> {
        self.inner.entry(territory).or_default()
    }

    /// Merge `stack` into `territory` when the unit domain is compatible with the territory.
    pub fn merge(&mut self, territory: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), MovementError> {
        if !stack.unit.domain.allowed_on(territory.kind) {
            return Err(MovementError::DomainMismatch {
                unit: stack.unit.id,
                territory: territory.id,
            });
        }
        self.inner.entry(territory).or_default().merge(stack);
        Ok(())
    }
}

impl<'a> CatalogResolved<'a> for PlacedUnitStacks<'a> {
    type Input = BTreeMap<TerritoryId, openapi_gen::UnitStacks>;
    type Output = PlacedUnitStacks<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>) -> Result<PlacedUnitStacks<'a>, ValidateError> {
        let mut placed = PlacedUnitStacks::new();
        for (territory_id, stacks) in placements {
            let territory = TerritoryDef::expect_from_wire(&catalogs, &(*territory_id));
            let stacks = UnitStacks::from_wire(&catalogs, stacks)?;
            for stack in stacks {
                let unit = stack.unit;
                let unit_id = unit.id;
                let domain = unit.domain;
                placed.merge(territory, stack).map_err(|err| match err {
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

    fn to_wire(catalogs: &Catalogs<'_>, placed: &PlacedUnitStacks<'_>) -> BTreeMap<TerritoryId, openapi_gen::UnitStacks> {
        placed.iter().map(|(territory, stacks)| (territory.id, UnitStacks::to_wire(&catalogs, stacks))).collect()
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
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryId, UnitDef, UnitId};

    #[test]
    fn merge_rejects_land_unit_on_sea() {
        let game_config = GameConfig::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let sea = TerritoryDef::from_wire(&game_config.try_catalogs().expect("validated"), &(TerritoryId::new(2))).unwrap();
        let red = PowerDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(PowerId::new(0)));
        let infantry = UnitStack::new(
            red,
            UnitDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(UnitId::new(0))),
            1,
        );
        let err = placed.merge(sea, infantry).unwrap_err();
        assert!(matches!(err, MovementError::DomainMismatch { .. }));
    }

    #[test]
    fn merges_onto_owned_land() {
        let game_config = GameConfig::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let eastland = TerritoryDef::from_wire(&game_config.try_catalogs().expect("validated"), &(TerritoryId::new(0))).unwrap();
        let red = PowerDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(PowerId::new(0)));
        let infantry = UnitStack::new(
            red,
            UnitDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(UnitId::new(0))),
            2,
        );
        placed.merge(eastland, infantry).unwrap();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed.get(&TerritoryId::new(0)).unwrap()[0].count, 2);
    }
}
