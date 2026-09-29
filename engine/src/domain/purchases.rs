use std::collections::BTreeMap;

use educe::Educe;

use super::catalog::{CatalogResolved, Catalogs, StructureDef, StructureId, TerritoryDef, TerritoryId};
use super::ruleset::ValidateError;
use super::stack::UnitStacks;
use crate::domain::api::openapi_gen;

/// Combined purchase-phase orders: units, new structures, and structure repairs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Purchases<'a> {
    pub units: UnitStacks<'a>,
    pub structures: StructureOrders<'a>,
    pub repairs: StructureRepairs<'a>,
}

impl<'a> Purchases<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty() && self.structures.is_empty() && self.repairs.is_empty()
    }

    /// Combined IPC cost of units, structures, and repairs. `None` on `u16` overflow.
    pub fn total_cost(&self) -> Option<u16> {
        let units = self.units.iter().try_fold(0u16, |acc, stack| acc.checked_add(stack.total_cost()?))?;
        let structures = self.structures.total_cost()?;
        let repairs = self.repairs.total_cost()?;
        units.checked_add(structures)?.checked_add(repairs)
    }
}

impl<'a> CatalogResolved<'a> for Purchases<'a> {
    type Input = openapi_gen::Purchases;
    type Output = Purchases<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, purchases: &openapi_gen::Purchases) -> Result<Purchases<'a>, ValidateError> {
        Ok(Purchases {
            units: UnitStacks::from_wire(&catalogs, purchases.units.as_ref())?,
            structures: StructureOrders::from_wire(&catalogs, &purchases.structures)?,
            repairs: StructureRepairs::from_wire(&catalogs, &purchases.repairs)?,
        })
    }

    fn to_wire(catalogs: &Catalogs<'_>, purchases: &Purchases<'_>) -> openapi_gen::Purchases {
        openapi_gen::Purchases {
            units: Box::new(UnitStacks::to_wire(&catalogs, &purchases.units)),
            structures: StructureOrders::to_wire(&catalogs, &purchases.structures),
            repairs: StructureRepairs::to_wire(&catalogs, &purchases.repairs),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructureOrder<'a> {
    pub structure: StructureDef<'a>,
    pub count: u16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref)]
pub struct StructureOrders<'a> {
    #[educe(Deref)]
    inner: Vec<StructureOrder<'a>>,
}

impl<'a> StructureOrders<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vec(orders: Vec<StructureOrder<'a>>) -> Self {
        Self {
            inner: orders.into_iter().filter(|order| order.count > 0).collect(),
        }
    }

    /// IPC cost of these structure orders. `None` on `u16` overflow.
    pub fn total_cost(&self) -> Option<u16> {
        self.inner.iter().try_fold(0u16, |acc, order| {
            order.structure.cost.checked_mul(order.count).and_then(|cost| acc.checked_add(cost))
        })
    }

    pub fn take(&mut self, structure: StructureDef<'a>, count: u16) -> Result<(), StructureTakeError> {
        if count == 0 {
            return Ok(());
        }
        let mut remaining = count;
        let mut idx = 0;
        while idx < self.inner.len() {
            if self.inner[idx].structure != structure {
                idx += 1;
                continue;
            }
            let order = &mut self.inner[idx];
            if order.count <= remaining {
                remaining -= order.count;
                self.inner.remove(idx);
            } else {
                order.count -= remaining;
                remaining = 0;
            }
            if remaining == 0 {
                return Ok(());
            }
        }
        Err(StructureTakeError)
    }
}

impl<'a> CatalogResolved<'a> for StructureOrders<'a> {
    type Input = openapi_gen::StructureOrders;
    type Output = StructureOrders<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, orders: &openapi_gen::StructureOrders) -> Result<StructureOrders<'a>, ValidateError> {
        let mut resolved = Vec::with_capacity(orders.len());
        for order in orders {
            resolved.push(StructureOrder {
                structure: StructureDef::from_wire(&catalogs, &StructureId::new(order.structure))?,
                count: order.count,
            });
        }
        Ok(StructureOrders::from_vec(resolved))
    }

    fn to_wire(_catalogs: &Catalogs<'_>, orders: &StructureOrders<'_>) -> openapi_gen::StructureOrders {
        orders
            .iter()
            .map(|order| openapi_gen::StructureOrder {
                structure: order.structure.id.get(),
                count: order.count,
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructureTakeError;

/// Resolved `(TerritoryDef, StructureDef)` -> damage points to repair.
#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref)]
pub struct StructureRepairs<'a> {
    #[educe(Deref)]
    inner: BTreeMap<(TerritoryDef<'a>, StructureDef<'a>), u16>,
}

impl<'a> StructureRepairs<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(map: BTreeMap<(TerritoryDef<'a>, StructureDef<'a>), u16>) -> Self {
        Self {
            inner: map.into_iter().filter(|(_, repair)| *repair > 0).collect(),
        }
    }

    pub fn single(territory: TerritoryDef<'a>, structure: StructureDef<'a>, repair: u16) -> Self {
        Self::from_map(BTreeMap::from([((territory, structure), repair)]))
    }

    /// IPC cost of these repairs. `None` on `u16` overflow.
    pub fn total_cost(&self) -> Option<u16> {
        self.inner.values().try_fold(0u16, |acc, repair| acc.checked_add(*repair))
    }
}

impl<'a> CatalogResolved<'a> for StructureRepairs<'a> {
    type Input = openapi_gen::StructureRepairs;
    type Output = StructureRepairs<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, repairs: &openapi_gen::StructureRepairs) -> Result<StructureRepairs<'a>, ValidateError> {
        let mut map = BTreeMap::new();
        for (key, repair) in &repairs.additional_properties {
            let (territory_id, structure_id) = parse_structure_repair_key(key)?;
            let territory = TerritoryDef::from_wire(&catalogs, &territory_id)?;
            let structure = StructureDef::from_wire(&catalogs, &structure_id)?;
            map.insert((territory, structure), *repair);
        }
        Ok(StructureRepairs::from_map(map))
    }

    fn to_wire(_catalogs: &Catalogs<'_>, repairs: &StructureRepairs<'_>) -> openapi_gen::StructureRepairs {
        let mut additional_properties = BTreeMap::new();
        for (&(territory, structure), &repair) in repairs.iter() {
            additional_properties.insert(format!("{}:{}", territory.id.get(), structure.id.get()), repair);
        }
        openapi_gen::StructureRepairs { additional_properties }
    }
}

fn parse_structure_repair_key(key: &str) -> Result<(TerritoryId, StructureId), ValidateError> {
    let (territory, structure) = key.split_once(':').ok_or_else(|| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    let territory_id = territory.parse::<u16>().map(TerritoryId::new).map_err(|_| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    let structure_id = structure.parse::<u16>().map(StructureId::new).map_err(|_| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    Ok((territory_id, structure_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, StructureId, TerritoryId, UnitDef, UnitId};
    use crate::domain::stack::UnitStack;

    #[test]
    fn total_cost_none_on_unit_cost_overflow() {
        let game_config = GameConfig::example_tiny();
        let red = PowerDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(PowerId::new(0)));
        let infantry = UnitDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(UnitId::new(0)));
        let purchases = Purchases {
            units: UnitStacks::single(UnitStack::new(red, infantry, u16::MAX)),
            structures: StructureOrders::new(),
            repairs: StructureRepairs::new(),
        };
        assert_eq!(purchases.total_cost(), None);
    }

    #[test]
    fn total_cost_none_on_repair_sum_overflow() {
        let game_config = GameConfig::example_tiny();
        let a = TerritoryDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(TerritoryId::new(0)));
        let b = TerritoryDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(TerritoryId::new(1)));
        let ic = StructureDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(StructureId::new(0)));
        let repairs = StructureRepairs::from_map(BTreeMap::from([((a, ic), u16::MAX), ((b, ic), 1)]));
        assert_eq!(repairs.total_cost(), None);
    }
}
