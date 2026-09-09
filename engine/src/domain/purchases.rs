use std::collections::BTreeMap;

use educe::Educe;

use super::catalog::{CatalogResolved, Catalogs, StructureDef, StructureId, TerritoryDef, TerritoryId};
use super::ruleset::ValidateError;
use super::stack::UnitStacks;
use crate::domain::api::openapi_gen::{self, Unit};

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

    pub fn total_cost(&self) -> Result<u16, PurchaseCostError> {
        let units = self.units.iter().try_fold(0u16, |acc, stack| {
            let cost = stack.total_cost().ok_or_else(|| PurchaseCostError::UnitCostOverflow {
                unit: stack.unit.wire().clone(),
                count: stack.count,
            })?;
            acc.checked_add(cost).ok_or(PurchaseCostError::Overflow)
        })?;
        let structures = self.structures.total_cost()?;
        let repairs = self.repairs.total_cost()?;
        units.checked_add(structures).and_then(|sum| sum.checked_add(repairs)).ok_or(PurchaseCostError::Overflow)
    }
}

impl<'a> CatalogResolved<'a> for Purchases<'a> {
    type Input = openapi_gen::Purchases;
    type Output = Purchases<'a>;

    fn from_wire(catalogs: &'a Catalogs, purchases: &openapi_gen::Purchases) -> Result<Purchases<'a>, ValidateError> {
        Ok(Purchases {
            units: UnitStacks::from_wire(catalogs, purchases.units.as_ref())?,
            structures: StructureOrders::from_wire(catalogs, &purchases.structures)?,
            repairs: StructureRepairs::from_wire(catalogs, &purchases.repairs)?,
        })
    }

    fn to_wire(catalogs: &Catalogs, purchases: &Purchases<'_>) -> openapi_gen::Purchases {
        openapi_gen::Purchases {
            units: Box::new(UnitStacks::to_wire(catalogs, &purchases.units)),
            structures: StructureOrders::to_wire(catalogs, &purchases.structures),
            repairs: StructureRepairs::to_wire(catalogs, &purchases.repairs),
        }
    }
}

/// Domain-local cost arithmetic failure. Map to [`crate::action::PurchaseError`] at the purchase boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PurchaseCostError {
    UnitCostOverflow { unit: Unit, count: u16 },
    Overflow,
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

    pub fn total_cost(&self) -> Result<u16, PurchaseCostError> {
        self.inner.iter().try_fold(0u16, |acc, order| {
            order.structure.cost.checked_mul(order.count).and_then(|cost| acc.checked_add(cost)).ok_or(PurchaseCostError::Overflow)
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

    fn from_wire(catalogs: &'a Catalogs, orders: &openapi_gen::StructureOrders) -> Result<StructureOrders<'a>, ValidateError> {
        let mut resolved = Vec::with_capacity(orders.len());
        for order in orders {
            resolved.push(StructureOrder {
                structure: StructureDef::from_wire(catalogs, &StructureId::new(order.structure))?,
                count: order.count,
            });
        }
        Ok(StructureOrders::from_vec(resolved))
    }

    fn to_wire(_catalogs: &Catalogs, orders: &StructureOrders<'_>) -> openapi_gen::StructureOrders {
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

    pub fn total_cost(&self) -> Result<u16, PurchaseCostError> {
        self.inner.values().try_fold(0u16, |acc, repair| acc.checked_add(*repair).ok_or(PurchaseCostError::Overflow))
    }
}

impl<'a> CatalogResolved<'a> for StructureRepairs<'a> {
    type Input = openapi_gen::StructureRepairs;
    type Output = StructureRepairs<'a>;

    fn from_wire(catalogs: &'a Catalogs, repairs: &openapi_gen::StructureRepairs) -> Result<StructureRepairs<'a>, ValidateError> {
        let mut map = BTreeMap::new();
        for (key, repair) in &repairs.additional_properties {
            let (territory_id, structure_id) = parse_structure_repair_key(key)?;
            let territory = TerritoryDef::from_wire(catalogs, &territory_id)?;
            let structure = StructureDef::from_wire(catalogs, &structure_id)?;
            map.insert((territory, structure), *repair);
        }
        Ok(StructureRepairs::from_map(map))
    }

    fn to_wire(_catalogs: &Catalogs, repairs: &StructureRepairs<'_>) -> openapi_gen::StructureRepairs {
        let mut additional_properties = BTreeMap::new();
        for (&(territory, structure), &repair) in repairs.iter() {
            additional_properties.insert(format!("{}:{}", territory.id.get(), structure.id.get()), repair);
        }
        openapi_gen::StructureRepairs { additional_properties }
    }
}

impl Catalogs {
    pub fn resolve_structure_orders<'b>(&'b self, orders: &openapi_gen::StructureOrders) -> Result<StructureOrders<'b>, ValidateError> {
        StructureOrders::from_wire(self, orders)
    }

    pub fn resolve_structure_repairs<'b>(&'b self, repairs: &openapi_gen::StructureRepairs) -> Result<StructureRepairs<'b>, ValidateError> {
        StructureRepairs::from_wire(self, repairs)
    }

    pub fn resolve_purchases<'b>(&'b self, purchases: &openapi_gen::Purchases) -> Result<Purchases<'b>, ValidateError> {
        Purchases::from_wire(self, purchases)
    }

    pub fn structure_orders_to_wire(&self, orders: &StructureOrders<'_>) -> openapi_gen::StructureOrders {
        StructureOrders::to_wire(self, orders)
    }

    pub fn structure_repairs_to_wire(&self, repairs: &StructureRepairs<'_>) -> openapi_gen::StructureRepairs {
        StructureRepairs::to_wire(self, repairs)
    }

    pub fn purchases_to_wire(&self, purchases: &Purchases<'_>) -> openapi_gen::Purchases {
        Purchases::to_wire(self, purchases)
    }
}

fn parse_structure_repair_key(key: &str) -> Result<(TerritoryId, StructureId), ValidateError> {
    let (territory, structure) = key.split_once(':').ok_or_else(|| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    let territory_id = territory.parse::<u16>().map(TerritoryId::new).map_err(|_| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    let structure_id = structure.parse::<u16>().map(StructureId::new).map_err(|_| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    Ok((territory_id, structure_id))
}
