use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Add, Deref, Sub};

use crate::ids::{PowerId, TerritoryId, UnitTypeId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StackError {
    /// Stacks differ in kind, power, or unit type and cannot be merged.
    Incompatible,
    /// Carriers are unique (per-cargo) and cannot be stacked or resized.
    NonStackable,
    /// Not enough units in the stack to subtract.
    Insufficient { have: u16, need: u16 },
}

impl fmt::Display for StackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incompatible => write!(f, "incompatible unit stacks"),
            Self::NonStackable => {
                write!(f, "carrier stacks are unique and cannot be merged or resized")
            }
            Self::Insufficient { have, need } => {
                write!(f, "insufficient units in stack: need {need}, have {have}")
            }
        }
    }
}

impl std::error::Error for StackError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct GenericStack {
    pub power: PowerId,
    pub unit_type: UnitTypeId,
    pub count: u16,
}

impl GenericStack {
    pub fn new(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
    ) -> Self {
        Self {
            power: power.into(),
            unit_type: unit_type.into(),
            count,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CarrierStack {
    pub power: PowerId,
    pub unit_type: UnitTypeId,
    pub cargo: UnitStacks,
}

impl CarrierStack {
    pub fn new(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        cargo: UnitStacks,
    ) -> Self {
        Self {
            power: power.into(),
            unit_type: unit_type.into(),
            cargo,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct AircraftStack {
    pub stack: GenericStack,
    pub fuel: u16,
}

impl AircraftStack {
    pub fn new(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        fuel: u16,
    ) -> Self {
        Self {
            stack: GenericStack::new(power, unit_type, count),
            fuel,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnitStack {
    Generic(GenericStack),
    Carrier(CarrierStack),
    Aircraft(AircraftStack),
}

impl UnitStack {
    pub fn new(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
    ) -> Self {
        Self::Generic(GenericStack::new(power, unit_type, count))
    }

    pub fn carrier(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        cargo: UnitStacks,
    ) -> Self {
        Self::Carrier(CarrierStack::new(power, unit_type, cargo))
    }

    pub fn aircraft(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        fuel: u16,
    ) -> Self {
        Self::Aircraft(AircraftStack::new(power, unit_type, count, fuel))
    }

    pub fn power(&self) -> PowerId {
        match self {
            Self::Generic(stack) => stack.power,
            Self::Carrier(stack) => stack.power,
            Self::Aircraft(stack) => stack.stack.power,
        }
    }

    pub fn unit_type(&self) -> UnitTypeId {
        match self {
            Self::Generic(stack) => stack.unit_type,
            Self::Carrier(stack) => stack.unit_type,
            Self::Aircraft(stack) => stack.stack.unit_type,
        }
    }

    /// Carriers are always a single unit; other stacks use their stored count.
    pub fn count(&self) -> u16 {
        match self {
            Self::Generic(stack) => stack.count,
            Self::Carrier(_) => 1,
            Self::Aircraft(stack) => stack.stack.count,
        }
    }

    fn same_identity(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.power() == other.power()
            && self.unit_type() == other.unit_type()
    }

    fn with_count(&self, count: u16) -> Result<Self, StackError> {
        match self {
            Self::Generic(stack) => Ok(Self::Generic(GenericStack {
                power: stack.power,
                unit_type: stack.unit_type,
                count,
            })),
            Self::Aircraft(stack) => Ok(Self::Aircraft(AircraftStack {
                stack: GenericStack {
                    power: stack.stack.power,
                    unit_type: stack.stack.unit_type,
                    count,
                },
                fuel: stack.fuel,
            })),
            Self::Carrier(_) => Err(StackError::NonStackable),
        }
    }
}

impl Add for &UnitStack {
    type Output = Result<UnitStack, StackError>;

    /// Merge two stacks of the same kind, power, and unit type by summing counts.
    /// Carriers are never stackable. Aircraft keep fuel from `self`.
    fn add(self, rhs: Self) -> Self::Output {
        if matches!(self, UnitStack::Carrier(_)) || matches!(rhs, UnitStack::Carrier(_)) {
            return Err(StackError::NonStackable);
        }
        if !self.same_identity(rhs) {
            return Err(StackError::Incompatible);
        }
        self + rhs.count()
    }
}

impl Add<u16> for &UnitStack {
    type Output = Result<UnitStack, StackError>;

    fn add(self, rhs: u16) -> Self::Output {
        if matches!(self, UnitStack::Carrier(_)) {
            return Err(StackError::NonStackable);
        }
        self.with_count(self.count().saturating_add(rhs))
    }
}

impl Sub<u16> for &UnitStack {
    type Output = Result<UnitStack, StackError>;

    fn sub(self, rhs: u16) -> Self::Output {
        if matches!(self, UnitStack::Carrier(_)) {
            // Callers must remove the whole carrier entry; counts are not resized.
            return Err(StackError::NonStackable);
        }
        let have = self.count();
        if have < rhs {
            return Err(StackError::Insufficient { have, need: rhs });
        }
        self.with_count(have - rhs)
    }
}

/// Co-located unit stacks (territory, submerged zone, carrier cargo, …).
///
/// Every stored [`UnitStack`] has a non-zero [`UnitStack::count`]. Zero-count stacks are
/// rejected on insertion and removed when an update would zero them out.
#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct UnitStacks {
    inner: Vec<UnitStack>,
}

impl UnitStacks {
    fn is_nonzero(stack: &UnitStack) -> bool {
        stack.count() > 0
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vec(stacks: Vec<UnitStack>) -> Self {
        Self {
            inner: stacks
                .into_iter()
                .filter(|stack| Self::is_nonzero(stack))
                .collect(),
        }
    }

    pub fn single(stack: UnitStack) -> Self {
        if Self::is_nonzero(&stack) {
            Self::from_vec(vec![stack])
        } else {
            Self::new()
        }
    }

    pub fn as_slice(&self) -> &[UnitStack] {
        &self.inner
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &UnitStack> {
        self.inner.iter()
    }

    // TODO: This gives the opportunity to mutate the stacks, which breaks our garuntee of no zero-count stacks.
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

    /// Assign `stack` at `index`, removing the slot if it would be zero-count.
    pub fn replace(&mut self, index: usize, stack: UnitStack) {
        if Self::is_nonzero(&stack) {
            self.inner[index] = stack;
        } else {
            self.remove(index);
        }
    }

    /// Merge `incoming` into a compatible stack, or push it if none can absorb it.
    ///
    /// Compatible generics/aircraft are combined via [`Add`]. Carriers and other non-stackable
    /// stacks always become their own entry. Zero-count `incoming` is ignored.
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
                Err(StackError::Incompatible | StackError::NonStackable) => {}
                Err(StackError::Insufficient { .. }) => unreachable!(
                    "You cannot have an insufficient stack when merging. Those errors are only for subtracting."
                ),
            }
        }
        self.inner.push(incoming);
    }
}

impl Deref for UnitStacks {
    type Target = [UnitStack];

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl std::ops::Index<usize> for UnitStacks {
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

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct StartingSetup {
    pub stacks: BTreeMap<TerritoryId, UnitStacks>,
}

impl StartingSetup {
    pub fn new(stacks: BTreeMap<TerritoryId, UnitStacks>) -> Self {
        Self { stacks }
    }

    pub fn from_placements<T>(
        placements: impl IntoIterator<Item = (T, UnitStack)>,
    ) -> Self
    where
        T: Into<TerritoryId>,
    {
        let mut stacks: BTreeMap<TerritoryId, UnitStacks> = BTreeMap::new();
        for (territory, stack) in placements {
            stacks.entry(territory.into()).or_default().push(stack);
        }
        Self { stacks }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_merges_compatible_generic_stacks() {
        let a = UnitStack::new(0u16, 1u16, 2);
        let b = UnitStack::new(0u16, 1u16, 3);
        let merged = (&a + &b).expect("compatible");
        assert_eq!(merged.count(), 5);
        assert_eq!(a.count(), 2);
        assert_eq!(b.count(), 3);
        assert!(matches!(merged, UnitStack::Generic(_)));
    }

    #[test]
    fn add_rejects_incompatible_stacks() {
        let a = UnitStack::new(0u16, 1u16, 2);
        let b = UnitStack::aircraft(0u16, 1u16, 1, 3);
        assert_eq!(&a + &b, Err(StackError::Incompatible));
    }

    #[test]
    fn add_rejects_carrier_stacks() {
        let a = UnitStack::carrier(0u16, 1u16, UnitStacks::new());
        let b = UnitStack::carrier(0u16, 1u16, UnitStacks::new());
        assert_eq!(&a + &b, Err(StackError::NonStackable));
        assert_eq!(&a + 1u16, Err(StackError::NonStackable));
    }

    #[test]
    fn carrier_count_is_always_one() {
        let stack = UnitStack::carrier(0u16, 1u16, UnitStacks::new());
        assert_eq!(stack.count(), 1);
    }

    #[test]
    fn sub_rejects_carrier_stacks() {
        let stack = UnitStack::carrier(0u16, 1u16, UnitStacks::new());
        assert_eq!(&stack - 1u16, Err(StackError::NonStackable));
    }

    #[test]
    fn add_u16_increases_count() {
        let stack = UnitStack::new(0u16, 1u16, 2);
        let next = (&stack + 3u16).expect("no overflow");
        assert_eq!(next.count(), 5);
        assert_eq!(stack.count(), 2);
    }

    #[test]
    fn sub_u16_reduces_count() {
        let stack = UnitStack::new(0u16, 1u16, 5);
        let next = (&stack - 2u16).expect("enough units");
        assert_eq!(next.count(), 3);
        assert_eq!(stack.count(), 5);
    }

    #[test]
    fn sub_u16_rejects_insufficient() {
        let stack = UnitStack::new(0u16, 1u16, 2);
        assert_eq!(
            &stack - 3u16,
            Err(StackError::Insufficient { have: 2, need: 3 })
        );
    }

    #[test]
    fn add_u16_saturates_instead_of_overflowing() {
        let stack = UnitStack::new(0u16, 1u16, u16::MAX);
        assert_eq!(
            (&stack + 1u16).expect("saturating add"),
            UnitStack::new(0u16, 1u16, u16::MAX)
        );
    }

    #[test]
    fn merge_combines_compatible_generics() {
        let mut stacks = UnitStacks::single(UnitStack::new(0u16, 1u16, 2));
        stacks.merge(UnitStack::new(0u16, 1u16, 3));
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 5);
    }

    #[test]
    fn merge_keeps_carriers_separate() {
        let mut stacks =
            UnitStacks::single(UnitStack::carrier(0u16, 1u16, UnitStacks::new()));
        stacks.merge(UnitStack::carrier(0u16, 1u16, UnitStacks::new()));
        assert_eq!(stacks.len(), 2);
        assert!(stacks.iter().all(|s| matches!(s, UnitStack::Carrier(_))));
    }

    #[test]
    fn merge_does_not_merge_generic_into_carrier() {
        let mut stacks =
            UnitStacks::single(UnitStack::carrier(0u16, 1u16, UnitStacks::new()));
        stacks.merge(UnitStack::new(0u16, 1u16, 2));
        assert_eq!(stacks.len(), 2);
        assert!(matches!(stacks[0], UnitStack::Carrier(_)));
        assert!(matches!(stacks[1], UnitStack::Generic(_)));
        assert_eq!(stacks[1].count(), 2);
    }

    #[test]
    fn rejects_zero_count_on_push_and_merge() {
        let mut stacks = UnitStacks::new();
        stacks.push(UnitStack::new(0u16, 1u16, 0));
        assert!(stacks.is_empty());
        stacks.merge(UnitStack::new(0u16, 1u16, 0));
        assert!(stacks.is_empty());
    }

    #[test]
    fn from_vec_filters_zero_count_stacks() {
        let stacks = UnitStacks::from_vec(vec![
            UnitStack::new(0u16, 1u16, 2),
            UnitStack::new(0u16, 1u16, 0),
        ]);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 2);
    }

    #[test]
    fn replace_removes_zero_count_stack() {
        let mut stacks = UnitStacks::single(UnitStack::new(0u16, 1u16, 3));
        stacks.replace(0, UnitStack::new(0u16, 1u16, 0));
        assert!(stacks.is_empty());
    }

    #[test]
    fn replace_updates_nonzero_stack() {
        let mut stacks = UnitStacks::single(UnitStack::new(0u16, 1u16, 5));
        stacks.replace(0, UnitStack::new(0u16, 1u16, 2));
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 2);
    }
}
