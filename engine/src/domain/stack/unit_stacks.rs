use std::ops::{Deref, Index};

use super::error::StackError;
use super::unit_stack::UnitStack;
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{CatalogResolved, Catalogs, PowerDef};
use crate::domain::ruleset::ValidateError;

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct UnitStacks<'a> {
    inner: Vec<UnitStack<'a>>,
}

impl<'a> UnitStacks<'a> {
    fn is_nonzero(stack: &UnitStack<'a>) -> bool {
        stack.count > 0
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vec(stacks: Vec<UnitStack<'a>>) -> Self {
        Self {
            inner: stacks.into_iter().filter(Self::is_nonzero).collect(),
        }
    }

    pub fn single(stack: UnitStack<'a>) -> Self {
        if Self::is_nonzero(&stack) { Self::from_vec(vec![stack]) } else { Self::new() }
    }

    pub fn as_slice(&self) -> &[UnitStack<'a>] {
        &self.inner
    }

    /// Total unit count across all stacks. `None` on `u16` overflow.
    pub fn total_stacks_count(&self) -> Option<u16> {
        self.iter().try_fold(0u16, |acc, stack| acc.checked_add(stack.count))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut UnitStack<'a>> {
        self.inner.iter_mut()
    }

    pub fn push(&mut self, stack: UnitStack<'a>) {
        if Self::is_nonzero(&stack) {
            self.inner.push(stack);
        }
    }

    pub fn remove(&mut self, index: usize) -> UnitStack<'a> {
        self.inner.remove(index)
    }

    pub fn replace(&mut self, index: usize, stack: UnitStack<'a>) {
        if Self::is_nonzero(&stack) {
            self.inner[index] = stack;
        } else {
            self.remove(index);
        }
    }

    pub fn merge(&mut self, incoming: UnitStack<'a>) {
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
            }
        }
        self.inner.push(incoming);
    }

    /// Remove units matching `requested` (same power, unit, abilities, and movement identity)
    /// and return them.
    pub fn take(&mut self, requested: &UnitStack<'a>) -> Result<UnitStack<'a>, StackError> {
        self.take_matching(requested, UnitStack::same_identity)
    }

    /// Like [`take`], but ignores `moved` so combat actions can select by unit type.
    pub fn take_unit(&mut self, requested: &UnitStack<'a>) -> Result<UnitStack<'a>, StackError> {
        self.take_matching(requested, UnitStack::same_unit_identity)
    }

    fn take_matching(&mut self, requested: &UnitStack<'a>, same: fn(&UnitStack<'a>, &UnitStack<'a>) -> bool) -> Result<UnitStack<'a>, StackError> {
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
    pub fn clear_moved(&mut self) {
        for stack in &mut self.inner {
            stack.clear_moved();
        }
    }

    /// Clear `moved` on stacks belonging to `power`, then merge compatible stacks.
    pub fn merge_up_for(&mut self, power: PowerDef<'a>) {
        for stack in &mut self.inner {
            if stack.power.id == power.id {
                stack.clear_moved();
            } else if let Some(cargo) = &mut stack.abilities.cargo {
                cargo.merge_up_for(power);
            }
        }
        self.consolidate();
    }

    /// Reset remaining fuel for stacks belonging to `power` (recurses into cargo).
    pub fn refresh_fuel_for(&mut self, power: PowerDef<'a>) {
        for stack in &mut self.inner {
            if stack.power.id == power.id {
                stack.refresh_fuel();
            }
            if let Some(cargo) = &mut stack.abilities.cargo {
                cargo.refresh_fuel_for(power);
            }
        }
    }

    /// Re-merge all stacks so equal identities collapse (recurses into cargo).
    pub fn consolidate(&mut self) {
        let old = std::mem::take(&mut self.inner);
        for mut stack in old {
            if let Some(cargo) = &mut stack.abilities.cargo {
                cargo.consolidate();
            }
            self.merge(stack);
        }
    }
}

impl<'a> CatalogResolved<'a> for UnitStacks<'a> {
    type Input = openapi_gen::UnitStacks;
    type Output = UnitStacks<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, stacks: &openapi_gen::UnitStacks) -> Result<UnitStacks<'a>, ValidateError> {
        let mut out = UnitStacks::new();
        for stack in stacks.iter() {
            if crate::domain::api::convert::wire_stack_count(stack) > 0 {
                out.merge(UnitStack::from_wire(&catalogs, stack)?);
            }
        }
        Ok(out)
    }

    fn to_wire(catalogs: &Catalogs<'_>, stacks: &UnitStacks<'_>) -> openapi_gen::UnitStacks {
        stacks.iter().filter(|stack| stack.count > 0).map(|stack| Box::new(UnitStack::to_wire(&catalogs, stack))).collect()
    }
}

impl<'a> Deref for UnitStacks<'a> {
    type Target = [UnitStack<'a>];

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> Index<usize> for UnitStacks<'a> {
    type Output = UnitStack<'a>;

    fn index(&self, index: usize) -> &Self::Output {
        &self.inner[index]
    }
}

impl<'a> IntoIterator for UnitStacks<'a> {
    type Item = UnitStack<'a>;
    type IntoIter = std::vec::IntoIter<UnitStack<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'a> IntoIterator for &'a UnitStacks<'a> {
    type Item = &'a UnitStack<'a>;
    type IntoIter = std::slice::Iter<'a, UnitStack<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl<'a> From<Vec<UnitStack<'a>>> for UnitStacks<'a> {
    fn from(stacks: Vec<UnitStack<'a>>) -> Self {
        Self::from_vec(stacks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::{CatalogResolved, PowerId, UnitDef, UnitId};

    #[test]
    fn merges_identical_carrier_stacks() {
        let game_config = GameConfig::example_tiny();
        let red = PowerDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(PowerId::new(0)));
        let transport = UnitDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(UnitId::new(2)));
        let carrier = UnitStack::with_cargo(red, transport, 1, UnitStacks::new());
        let mut stacks = UnitStacks::new();
        stacks.merge(carrier.clone());
        stacks.merge(carrier);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 2);
    }

    #[test]
    fn from_wire_merges_compatible_stacks() {
        let game_config = GameConfig::example_tiny();
        let red = PowerDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(PowerId::new(0)));
        let infantry = UnitDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(UnitId::new(0)));
        let wire = crate::domain::api::convert::test::unit_stacks_from_wire([
            UnitStack::to_wire(&game_config.try_catalogs().expect("validated"), &UnitStack::new(red, infantry, 2)),
            UnitStack::to_wire(&game_config.try_catalogs().expect("validated"), &UnitStack::new(red, infantry, 3)),
        ]);
        let stacks = UnitStacks::from_wire(&game_config.try_catalogs().expect("validated"), &wire).expect("from_wire");
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 5);
    }

    #[test]
    fn total_stacks_count_none_on_overflow() {
        let game_config = GameConfig::example_tiny();
        let red = PowerDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(PowerId::new(0)));
        let infantry = UnitDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(UnitId::new(0)));
        let stacks = UnitStacks::from_vec(vec![UnitStack::new(red, infantry, u16::MAX), UnitStack::new(red, infantry, 1)]);
        assert_eq!(stacks.total_stacks_count(), None);
    }
}
