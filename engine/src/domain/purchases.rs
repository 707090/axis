use std::collections::BTreeMap;

use educe::Educe;

use super::catalog::{CatalogResolved, Catalogs, Structure, StructureId, Territory, TerritoryId};
use super::ruleset::ValidateError;
use super::stack::UnitStacks;
use crate::domain::api::openapi_gen;

/// Combined purchase-phase orders: units, new structures, and structure repairs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Purchases {
    pub units: UnitStacks,
    pub structures: StructureOrders,
    pub repairs: StructureRepairs,
}

impl Purchases {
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

impl CatalogResolved for Purchases {
    type Input = openapi_gen::Purchases;
    type Output = Purchases;

    fn from_wire(catalogs: &Catalogs, purchases: &openapi_gen::Purchases) -> Result<Purchases, ValidateError> {
        Ok(Purchases {
            units: UnitStacks::from_wire(&catalogs, purchases.units.as_ref())?,
            structures: StructureOrders::from_wire(&catalogs, &purchases.structures)?,
            repairs: StructureRepairs::from_wire(&catalogs, &purchases.repairs)?,
        })
    }

    fn to_wire(catalogs: &Catalogs, purchases: &Purchases) -> openapi_gen::Purchases {
        openapi_gen::Purchases {
            units: Box::new(UnitStacks::to_wire(&catalogs, &purchases.units)),
            structures: StructureOrders::to_wire(&catalogs, &purchases.structures),
            repairs: StructureRepairs::to_wire(&catalogs, &purchases.repairs),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructureOrder {
    pub structure: Structure,
    pub count: u16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref)]
pub struct StructureOrders {
    #[educe(Deref)]
    inner: Vec<StructureOrder>,
}

impl StructureOrders {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vec(orders: Vec<StructureOrder>) -> Self {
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

    pub fn take(&mut self, structure: &Structure, count: u16) -> Result<(), StructureTakeError> {
        if count == 0 {
            return Ok(());
        }
        let mut remaining = count;
        let mut idx = 0;
        while idx < self.inner.len() {
            if self.inner[idx].structure != *structure {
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

impl CatalogResolved for StructureOrders {
    type Input = openapi_gen::StructureOrders;
    type Output = StructureOrders;

    fn from_wire(catalogs: &Catalogs, orders: &openapi_gen::StructureOrders) -> Result<StructureOrders, ValidateError> {
        let mut resolved = Vec::with_capacity(orders.len());
        for order in orders {
            resolved.push(StructureOrder {
                structure: catalogs.try_structure(StructureId::new(order.structure))?.clone(),
                count: order.count,
            });
        }
        Ok(StructureOrders::from_vec(resolved))
    }

    fn to_wire(_catalogs: &Catalogs, orders: &StructureOrders) -> openapi_gen::StructureOrders {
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

/// Resolved `(Territory, Structure)` -> damage points to repair.
#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref)]
pub struct StructureRepairs {
    #[educe(Deref)]
    inner: BTreeMap<(Territory, Structure), u16>,
}

impl StructureRepairs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(map: BTreeMap<(Territory, Structure), u16>) -> Self {
        Self {
            inner: map.into_iter().filter(|(_, repair)| *repair > 0).collect(),
        }
    }

    pub fn single(territory: Territory, structure: Structure, repair: u16) -> Self {
        Self::from_map(BTreeMap::from([((territory, structure), repair)]))
    }

    /// IPC cost of these repairs. `None` on `u16` overflow.
    pub fn total_cost(&self) -> Option<u16> {
        self.inner.values().try_fold(0u16, |acc, repair| acc.checked_add(*repair))
    }
}

impl CatalogResolved for StructureRepairs {
    type Input = openapi_gen::StructureRepairs;
    type Output = StructureRepairs;

    fn from_wire(catalogs: &Catalogs, repairs: &openapi_gen::StructureRepairs) -> Result<StructureRepairs, ValidateError> {
        let mut map = BTreeMap::new();
        for (key, repair) in &repairs.additional_properties {
            let (territory_id, structure_id) = parse_structure_repair_key(key)?;
            let territory = catalogs.try_territory(territory_id).map(|t| t.clone())?;
            let structure = catalogs.try_structure(structure_id)?.clone();
            map.insert((territory, structure), *repair);
        }
        Ok(StructureRepairs::from_map(map))
    }

    fn to_wire(_catalogs: &Catalogs, repairs: &StructureRepairs) -> openapi_gen::StructureRepairs {
        let mut additional_properties = BTreeMap::new();
        for ((territory, structure), &repair) in repairs.iter() {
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
    use crate::domain::catalog::{PowerId, StructureId, TerritoryId, UnitId};
    use crate::domain::stack::UnitStack;

    #[test]
    fn total_cost_none_on_unit_cost_overflow() {
        let game_config = GameConfig::example_tiny();
        let red = *game_config.try_catalogs().expect("validated").expect_power(PowerId::new(0));
        let infantry = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(0)).clone();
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
        let catalogs = game_config.try_catalogs().expect("validated");
        let a = catalogs.expect_territory(TerritoryId::new(0)).clone();
        let b = catalogs.expect_territory(TerritoryId::new(1)).clone();
        let ic = catalogs.expect_structure(StructureId::new(0)).clone();
        let repairs = StructureRepairs::from_map(BTreeMap::from([((a, ic.clone()), u16::MAX), ((b, ic), 1)]));
        assert_eq!(repairs.total_cost(), None);
    }
}
