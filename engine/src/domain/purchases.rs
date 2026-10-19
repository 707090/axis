use crate::domain::catalog::Resolve;
use std::collections::{BTreeMap, BTreeSet};

use educe::Educe;

use super::catalog::{CatalogResolved, StructureId, TechId, TerritoryId};
use super::research::ResearchRules;
use super::rules::ValidateError;
use super::stack::UnitStacks;
use super::tech::{effective_cost, structure_repair_ipc_cost};
use crate::domain::api::openapi_gen;
use crate::domain::rules::Rules;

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
    ///
    /// Unit costs use [`effective_cost`](super::tech::effective_cost) so Improved Shipyards
    /// discounts apply when `owned` contains that tech and `research` supplies the table.
    /// Repair costs use [`structure_repair_ipc_cost`](super::tech::structure_repair_ipc_cost)
    /// so Increased Factory Production half-price repairs apply when owned.
    pub fn total_cost(&self, rules: &Rules, owned: &BTreeSet<TechId>, research: Option<&ResearchRules>) -> Option<u16> {
        let units = self.units.iter().try_fold(0u16, |acc, stack| {
            let unit_cost = effective_cost(stack.unit.resolve(&rules), owned, research);
            acc.checked_add(unit_cost.checked_mul(stack.count)?)
        })?;
        let structures = self.structures.total_cost(rules)?;
        let repairs = self.repairs.total_cost(owned)?;
        units.checked_add(structures)?.checked_add(repairs)
    }
}

impl CatalogResolved for Purchases {
    type Input = openapi_gen::Purchases;
    type Output = Purchases;

    fn from_wire(rules: &Rules, purchases: &openapi_gen::Purchases) -> Result<Purchases, ValidateError> {
        Ok(Purchases {
            units: UnitStacks::from_wire(&rules, purchases.units.as_ref())?,
            structures: StructureOrders::from_wire(&rules, &purchases.structures)?,
            repairs: StructureRepairs::from_wire(&rules, &purchases.repairs)?,
        })
    }

    fn to_wire(rules: &Rules, purchases: &Purchases) -> openapi_gen::Purchases {
        openapi_gen::Purchases {
            units: Box::new(UnitStacks::to_wire(&rules, &purchases.units)),
            structures: StructureOrders::to_wire(&rules, &purchases.structures),
            repairs: StructureRepairs::to_wire(&rules, &purchases.repairs),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructureOrder {
    pub structure: StructureId,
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
    pub fn total_cost(&self, rules: &Rules) -> Option<u16> {
        self.inner.iter().try_fold(0u16, |acc, order| {
            let cost = order.structure.resolve(&rules).cost;
            cost.checked_mul(order.count).and_then(|cost| acc.checked_add(cost))
        })
    }

    pub fn take(&mut self, structure: StructureId, count: u16) -> Result<(), StructureTakeError> {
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

impl CatalogResolved for StructureOrders {
    type Input = openapi_gen::StructureOrders;
    type Output = StructureOrders;

    fn from_wire(rules: &Rules, orders: &openapi_gen::StructureOrders) -> Result<StructureOrders, ValidateError> {
        let mut resolved = Vec::with_capacity(orders.len());
        for order in orders {
            let structure = StructureId::new(order.structure);
            rules.try_structure(structure)?;
            resolved.push(StructureOrder { structure, count: order.count });
        }
        Ok(StructureOrders::from_vec(resolved))
    }

    fn to_wire(_catalogs: &Rules, orders: &StructureOrders) -> openapi_gen::StructureOrders {
        orders
            .iter()
            .map(|order| openapi_gen::StructureOrder {
                structure: order.structure.get(),
                count: order.count,
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructureTakeError;

/// Resolved `(TerritoryId, StructureId)` -> damage points to repair.
#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref)]
pub struct StructureRepairs {
    #[educe(Deref)]
    inner: BTreeMap<(TerritoryId, StructureId), u16>,
}

impl StructureRepairs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(map: BTreeMap<(TerritoryId, StructureId), u16>) -> Self {
        Self {
            inner: map.into_iter().filter(|(_, repair)| *repair > 0).collect(),
        }
    }

    pub fn single(territory: TerritoryId, structure: StructureId, repair: u16) -> Self {
        Self::from_map(BTreeMap::from([((territory, structure), repair)]))
    }

    /// IPC cost of these repairs. `None` on `u16` overflow.
    ///
    /// With Increased Factory Production, each order costs `points.div_ceil(2)` IPC.
    pub fn total_cost(&self, owned: &BTreeSet<TechId>) -> Option<u16> {
        self.inner.values().try_fold(0u16, |acc, repair| acc.checked_add(structure_repair_ipc_cost(*repair, owned)))
    }
}

impl CatalogResolved for StructureRepairs {
    type Input = openapi_gen::StructureRepairs;
    type Output = StructureRepairs;

    fn from_wire(rules: &Rules, repairs: &openapi_gen::StructureRepairs) -> Result<StructureRepairs, ValidateError> {
        let mut map = BTreeMap::new();
        for (key, repair) in &repairs.additional_properties {
            let (territory_id, structure_id) = parse_structure_repair_key(key)?;
            rules.try_territory(territory_id)?;
            rules.try_structure(structure_id)?;
            map.insert((territory_id, structure_id), *repair);
        }
        Ok(StructureRepairs::from_map(map))
    }

    fn to_wire(_catalogs: &Rules, repairs: &StructureRepairs) -> openapi_gen::StructureRepairs {
        let mut additional_properties = BTreeMap::new();
        for (&(territory_id, structure_id), &repair) in repairs.iter() {
            additional_properties.insert(format!("{}:{}", territory_id.get(), structure_id.get()), repair);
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
        let red = *game_config.try_rules().expect("validated").expect_power(PowerId::new(0));
        let infantry = game_config.try_rules().expect("validated").expect_unit(UnitId::new(0)).clone();
        let purchases = Purchases {
            units: UnitStacks::single(UnitStack::new(red, infantry, u16::MAX)),
            structures: StructureOrders::new(),
            repairs: StructureRepairs::new(),
        };
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        assert_eq!(purchases.total_cost(&rules, &BTreeSet::new(), None), None);
    }

    #[test]
    fn total_cost_none_on_repair_sum_overflow() {
        let a = TerritoryId::new(0);
        let b = TerritoryId::new(1);
        let ic = StructureId::new(0);
        let repairs = StructureRepairs::from_map(BTreeMap::from([((a, ic), u16::MAX), ((b, ic), 1)]));
        assert_eq!(repairs.total_cost(&BTreeSet::new()), None);
    }

    #[test]
    fn repair_total_cost_halves_with_increased_factory_production() {
        use crate::domain::tech::ids;

        let a = TerritoryId::new(0);
        let ic = StructureId::new(0);
        let repairs = StructureRepairs::single(a, ic, 4);
        let owned = BTreeSet::from([ids::INCREASED_FACTORY_PRODUCTION]);
        assert_eq!(repairs.total_cost(&owned), Some(2));
        assert_eq!(repairs.total_cost(&BTreeSet::new()), Some(4));
    }
}
