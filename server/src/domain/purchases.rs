use std::collections::BTreeMap;

use super::catalog::{StructureDef, TerritoryDef};
use super::stack::UnitStacks;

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

    pub fn total_cost(&self) -> Result<u16, crate::action::error::NextPhaseError> {
        let units = self.units.iter().try_fold(0u16, |acc, stack| {
            acc.checked_add(stack.total_cost()?)
                .ok_or(crate::action::error::NextPhaseError::UnitCountOverflow)
        })?;
        let structures = self
            .structures
            .total_cost()
            .map_err(|_| crate::action::error::NextPhaseError::UnitCountOverflow)?;
        let repairs = self
            .repairs
            .total_cost()
            .map_err(|_| crate::action::error::NextPhaseError::UnitCountOverflow)?;
        units
            .checked_add(structures)
            .and_then(|sum| sum.checked_add(repairs))
            .ok_or(crate::action::error::NextPhaseError::UnitCountOverflow)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PurchaseCostError {
    Overflow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructureOrder<'a> {
    pub structure: StructureDef<'a>,
    pub count: u16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StructureOrders<'a> {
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

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &StructureOrder<'a>> + '_ {
        self.inner.iter()
    }

    pub fn total_cost(&self) -> Result<u16, PurchaseCostError> {
        self.inner.iter().try_fold(0u16, |acc, order| {
            order
                .structure
                .cost
                .checked_mul(order.count)
                .and_then(|cost| acc.checked_add(cost))
                .ok_or(PurchaseCostError::Overflow)
        })
    }

    pub fn take(
        &mut self,
        structure: StructureDef<'a>,
        count: u16,
    ) -> Result<(), StructureTakeError> {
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructureTakeError;

/// Resolved `(TerritoryDef, StructureDef)` -> damage points to repair.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StructureRepairs<'a> {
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

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(
        &self,
    ) -> impl DoubleEndedIterator<Item = ((TerritoryDef<'a>, StructureDef<'a>), u16)> + '_ {
        self.inner.iter().map(|(key, repair)| (*key, *repair))
    }

    pub fn total_cost(&self) -> Result<u16, PurchaseCostError> {
        self.inner.values().try_fold(0u16, |acc, repair| {
            acc.checked_add(*repair).ok_or(PurchaseCostError::Overflow)
        })
    }
}
