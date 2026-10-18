use std::collections::BTreeSet;
use std::ops::{Deref, Index};

use super::error::StackError;
use super::unit_stack::UnitStack;
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{CatalogResolved, PowerId, TechId};
use crate::domain::rules::Rules;
use crate::domain::rules::ValidateError;

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct UnitStacks {
    inner: Vec<UnitStack>,
}

impl UnitStacks {
    fn is_nonzero(stack: &UnitStack) -> bool {
        stack.count > 0
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vec(stacks: Vec<UnitStack>) -> Self {
        Self {
            inner: stacks.into_iter().filter(Self::is_nonzero).collect(),
        }
    }

    pub fn single(stack: UnitStack) -> Self {
        if Self::is_nonzero(&stack) { Self::from_vec(vec![stack]) } else { Self::new() }
    }

    pub fn as_slice(&self) -> &[UnitStack] {
        &self.inner
    }

    /// Total unit count across all stacks. `None` on `u16` overflow.
    pub fn total_stacks_count(&self) -> Option<u16> {
        self.iter().try_fold(0u16, |acc, stack| acc.checked_add(stack.count))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut UnitStack> {
        self.inner.iter_mut()
    }

    pub fn push(&mut self, stack: UnitStack) {
        if Self::is_nonzero(&stack) {
            self.inner.push(stack);
        }
    }

    pub fn remove(&mut self, index: usize) -> UnitStack {
        self.inner.remove(index)
    }

    pub fn replace(&mut self, index: usize, stack: UnitStack) {
        if Self::is_nonzero(&stack) {
            self.inner[index] = stack;
        } else {
            self.remove(index);
        }
    }

    pub fn merge(&mut self, incoming: UnitStack) {
        if !Self::is_nonzero(&incoming) {
            return;
        }
        for existing in self.inner.iter_mut() {
            match &*existing + &incoming {
                Ok(merged) => {
                    debug_assert!(Self::is_nonzero(&merged));
                    *existing = merged;
                    return;
                }
                Err(StackError::Incompatible) => {}
                Err(StackError::Insufficient { .. }) => {
                    unreachable!("You cannot have an insufficient stack when merging. Those errors are only for subtracting.")
                }
                Err(StackError::AbilityNotPresent { .. } | StackError::StackedCarrierCargo { .. }) => {
                    unreachable!("Add never asks for an ability; it only compares identity")
                }
            }
        }
        self.inner.push(incoming);
    }

    /// Remove units matching `requested` (same power, unit, abilities, and movement identity)
    /// and return them.
    pub fn take(&mut self, requested: &UnitStack) -> Result<UnitStack, StackError> {
        self.take_matching(requested, UnitStack::same_identity)
    }

    /// Like [`take`], but ignores `moved` so combat actions can select by unit type.
    pub fn take_unit(&mut self, requested: &UnitStack) -> Result<UnitStack, StackError> {
        self.take_matching(requested, UnitStack::same_unit_identity)
    }

    fn take_matching(&mut self, requested: &UnitStack, same: fn(&UnitStack, &UnitStack) -> bool) -> Result<UnitStack, StackError> {
        let need = requested.count;
        if need == 0 {
            return Ok(requested.clone());
        }

        if !self.inner.iter().any(|existing| same(existing, requested)) {
            return Err(StackError::Incompatible);
        }

        let Some(index) = self.inner.iter().position(|existing| same(existing, requested) && existing.count >= need) else {
            let have = self.inner.iter().filter(|existing| same(existing, requested)).map(|s| s.count).max().unwrap_or(0);
            return Err(StackError::Insufficient { have, need });
        };

        if self.inner[index].count == need {
            return Ok(self.inner.remove(index));
        }

        let taken = self.inner[index].with_count(need);
        let remaining = (&self.inner[index] - need)?;
        self.replace(index, remaining);
        Ok(taken)
    }

    /// Clear `moved` on every stack (including nested cargo).
    pub fn clear_moved(&mut self, rules: &Rules) {
        for stack in &mut self.inner {
            stack.clear_moved(rules);
        }
    }

    /// Clear `moved` on stacks belonging to `power`, then merge compatible stacks.
    pub fn merge_up_for(&mut self, rules: &Rules, power: PowerId) {
        for stack in &mut self.inner {
            if stack.power == power {
                stack.clear_moved(rules);
            } else if let Ok(cargo) = stack.cargo_mut(rules) {
                cargo.merge_up_for(rules, power);
            }
        }
        self.consolidate(rules);
    }

    /// Reset remaining fuel for stacks belonging to `power` (recurses into cargo).
    pub fn refresh_fuel_for(&mut self, rules: &Rules, power: PowerId, owned_techs: &BTreeSet<TechId>) {
        for stack in &mut self.inner {
            if stack.power == power {
                let _ = stack.refresh_fuel(rules, owned_techs);
            }
            if let Ok(cargo) = stack.cargo_mut(rules) {
                cargo.refresh_fuel_for(rules, power, owned_techs);
            }
        }
    }

    /// Re-merge all stacks so equal identities collapse (recurses into cargo).
    pub fn consolidate(&mut self, rules: &Rules) {
        let old = std::mem::take(&mut self.inner);
        for mut stack in old {
            if let Ok(cargo) = stack.cargo_mut(rules) {
                cargo.consolidate(rules);
            }
            self.merge(stack);
        }
    }
}

impl CatalogResolved for UnitStacks {
    type Input = openapi_gen::UnitStacks;
    type Output = UnitStacks;

    fn from_wire(rules: &Rules, stacks: &openapi_gen::UnitStacks) -> Result<UnitStacks, ValidateError> {
        let mut out = UnitStacks::new();
        for stack in stacks.iter() {
            if crate::domain::api::convert::wire_stack_count(stack) > 0 {
                out.merge(UnitStack::from_wire(&rules, stack)?);
            }
        }
        Ok(out)
    }

    fn to_wire(rules: &Rules, stacks: &UnitStacks) -> openapi_gen::UnitStacks {
        stacks.iter().filter(|stack| stack.count > 0).map(|stack| Box::new(UnitStack::to_wire(&rules, stack))).collect()
    }
}

impl Deref for UnitStacks {
    type Target = [UnitStack];

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl Index<usize> for UnitStacks {
    type Output = UnitStack;

    fn index(&self, index: usize) -> &Self::Output {
        &self.inner[index]
    }
}

impl IntoIterator for UnitStacks {
    type Item = UnitStack;
    type IntoIter = std::vec::IntoIter<UnitStack>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'a> IntoIterator for &'a UnitStacks {
    type Item = &'a UnitStack;
    type IntoIter = std::slice::Iter<'a, UnitStack>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl From<Vec<UnitStack>> for UnitStacks {
    fn from(stacks: Vec<UnitStack>) -> Self {
        Self::from_vec(stacks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::{PowerId, Resolve, UnitId};

    #[test]
    fn merges_identical_carrier_stacks() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(0).resolve(&rules);
        let transport = UnitId::new(2).resolve(&rules).clone();
        let carrier = UnitStack::with_cargo(&rules, red, transport.clone(), 1, UnitStacks::new());
        let mut stacks = UnitStacks::new();
        stacks.merge(carrier.clone());
        stacks.merge(carrier);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 2);
    }

    #[test]
    fn never_merges_identically_loaded_cargo_carriers() {
        // Two transports with the exact same cargo can't merge: the hold belongs to one hull,
        // and a merged count=2 entry couldn't say which physical transport carries what.
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(0).resolve(&rules);
        let transport = UnitId::new(2).resolve(&rules).clone();
        let infantry = UnitId::new(0).resolve(&rules).clone();
        let cargo = UnitStacks::single(UnitStack::new(red, infantry, 1));
        let loaded_transport = UnitStack::with_cargo(&rules, red, transport, 1, cargo);

        let mut stacks = UnitStacks::new();
        stacks.merge(loaded_transport.clone());
        stacks.merge(loaded_transport);

        assert_eq!(
            stacks.len(),
            2,
            "identically-loaded transports must stay as separate hulls, not merge to count=2"
        );
        assert!(stacks.iter().all(|stack| stack.count == 1));
    }

    #[test]
    fn from_wire_merges_compatible_stacks() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(0).resolve(&rules);
        let infantry = UnitId::new(0).resolve(&rules).clone();
        let wire = crate::domain::api::convert::test::unit_stacks_from_wire([
            UnitStack::to_wire(&rules, &UnitStack::new(red, infantry.clone(), 2)),
            UnitStack::to_wire(&rules, &UnitStack::new(red, infantry.clone(), 3)),
        ]);
        let stacks = UnitStacks::from_wire(&rules, &wire).expect("from_wire");
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 5);
    }

    #[test]
    fn total_stacks_count_none_on_overflow() {
        let game_config = GameConfig::example_tiny();
        let red = *game_config.try_rules().expect("validated").expect_power(PowerId::new(0));
        let infantry = game_config.try_rules().expect("validated").expect_unit(UnitId::new(0)).clone();
        let mut stacks = UnitStacks::new();
        stacks.push(UnitStack::new(red, infantry.clone(), u16::MAX));
        stacks.push(UnitStack::new(red, infantry.clone(), 0));
        assert_eq!(stacks.total_stacks_count(), Some(u16::MAX));
    }
}
