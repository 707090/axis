use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Add, Deref, Sub};

use crate::ids::{PowerId, TerritoryId, UnitId};
use crate::power::Power;
use crate::unit::{Unit, UnitAbility};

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

// ---------------------------------------------------------------------------
// ID-based stacks (wire / ruleset setup)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct GenericStackIds {
    pub power: PowerId,
    pub unit: UnitId,
    pub count: u16,
}

impl GenericStackIds {
    pub fn new(
        power: impl Into<PowerId>,
        unit: impl Into<UnitId>,
        count: u16,
    ) -> Self {
        Self {
            power: power.into(),
            unit: unit.into(),
            count,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CarrierStackIds {
    pub power: PowerId,
    pub unit: UnitId,
    pub cargo: UnitStacksIds,
}

impl CarrierStackIds {
    pub fn new(
        power: impl Into<PowerId>,
        unit: impl Into<UnitId>,
        cargo: UnitStacksIds,
    ) -> Self {
        Self {
            power: power.into(),
            unit: unit.into(),
            cargo,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AircraftStackIds {
    pub stack: GenericStackIds,
    pub fuel: u16,
}

impl AircraftStackIds {
    pub fn new(
        power: impl Into<PowerId>,
        unit: impl Into<UnitId>,
        count: u16,
        fuel: u16,
    ) -> Self {
        Self {
            stack: GenericStackIds::new(power, unit, count),
            fuel,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum UnitStackIds {
    Generic(GenericStackIds),
    Carrier(CarrierStackIds),
    Aircraft(AircraftStackIds),
}

impl UnitStackIds {
    pub fn new(
        power: impl Into<PowerId>,
        unit: impl Into<UnitId>,
        count: u16,
    ) -> Self {
        Self::Generic(GenericStackIds::new(power, unit, count))
    }

    pub fn carrier(
        power: impl Into<PowerId>,
        unit: impl Into<UnitId>,
        cargo: UnitStacksIds,
    ) -> Self {
        Self::Carrier(CarrierStackIds::new(power, unit, cargo))
    }

    pub fn aircraft(
        power: impl Into<PowerId>,
        unit: impl Into<UnitId>,
        count: u16,
        fuel: u16,
    ) -> Self {
        Self::Aircraft(AircraftStackIds::new(power, unit, count, fuel))
    }

    pub fn power(&self) -> PowerId {
        match self {
            Self::Generic(stack) => stack.power,
            Self::Carrier(stack) => stack.power,
            Self::Aircraft(stack) => stack.stack.power,
        }
    }

    pub fn unit(&self) -> UnitId {
        match self {
            Self::Generic(stack) => stack.unit,
            Self::Carrier(stack) => stack.unit,
            Self::Aircraft(stack) => stack.stack.unit,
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

    // TODO: this function currently acts as a way to tell if two stacks are mergable, but aircraft are only mergable if their fuel levels are the same.
    fn same_identity(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.power() == other.power()
            && self.unit() == other.unit()
    }

    fn with_count(&self, count: u16) -> Result<Self, StackError> {
        match self {
            Self::Generic(stack) => Ok(Self::Generic(GenericStackIds {
                power: stack.power,
                unit: stack.unit,
                count,
            })),
            Self::Aircraft(stack) => Ok(Self::Aircraft(AircraftStackIds {
                stack: GenericStackIds {
                    power: stack.stack.power,
                    unit: stack.stack.unit,
                    count,
                },
                fuel: stack.fuel,
            })),
            Self::Carrier(_) => Err(StackError::NonStackable),
        }
    }
}

impl Add for &UnitStackIds {
    type Output = Result<UnitStackIds, StackError>;

    fn add(self, rhs: Self) -> Self::Output {
        if matches!(self, UnitStackIds::Carrier(_)) || matches!(rhs, UnitStackIds::Carrier(_)) {
            return Err(StackError::NonStackable);
        }
        if !self.same_identity(rhs) {
            return Err(StackError::Incompatible);
        }
        self + rhs.count()
    }
}

impl Add<u16> for &UnitStackIds {
    type Output = Result<UnitStackIds, StackError>;

    fn add(self, rhs: u16) -> Self::Output {
        if matches!(self, UnitStackIds::Carrier(_)) {
            return Err(StackError::NonStackable);
        }
        self.with_count(self.count().saturating_add(rhs))
    }
}

impl Sub<u16> for &UnitStackIds {
    type Output = Result<UnitStackIds, StackError>;

    fn sub(self, rhs: u16) -> Self::Output {
        if matches!(self, UnitStackIds::Carrier(_)) {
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
/// Every stored [`UnitStackIds`] has a non-zero [`UnitStackIds::count`]. Zero-count stacks are
/// rejected on insertion and removed when an update would zero them out.
#[derive(Clone, Debug, Eq, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct UnitStacksIds {
    inner: Vec<UnitStackIds>,
}

impl UnitStacksIds {
    fn is_nonzero(stack: &UnitStackIds) -> bool {
        stack.count() > 0
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vec(stacks: Vec<UnitStackIds>) -> Self {
        Self {
            inner: stacks
                .into_iter()
                .filter(|stack| Self::is_nonzero(stack))
                .collect(),
        }
    }

    pub fn single(stack: UnitStackIds) -> Self {
        if Self::is_nonzero(&stack) {
            Self::from_vec(vec![stack])
        } else {
            Self::new()
        }
    }

    pub fn as_slice(&self) -> &[UnitStackIds] {
        &self.inner
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &UnitStackIds> {
        self.inner.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut UnitStackIds> {
        self.inner.iter_mut()
    }

    pub fn push(&mut self, stack: UnitStackIds) {
        if Self::is_nonzero(&stack) {
            self.inner.push(stack);
        }
    }

    pub fn remove(&mut self, index: usize) -> UnitStackIds {
        self.inner.remove(index)
    }

    pub fn replace(&mut self, index: usize, stack: UnitStackIds) {
        if Self::is_nonzero(&stack) {
            self.inner[index] = stack;
        } else {
            self.remove(index);
        }
    }

    pub fn merge(&mut self, incoming: UnitStackIds) {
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

    /// Remove units matching `requested` (same kind, power, and unit) and return them.
    ///
    /// Finds a single stored stack with equal or greater count, subtracts the requested
    /// quantity (or removes the stack entirely when counts match), and returns the taken
    /// stack. Returns [`StackError::Incompatible`] when no matching identity exists, or
    /// [`StackError::Insufficient`] when a match exists but none has enough units.
    pub fn take(&mut self, requested: &UnitStackIds) -> Result<UnitStackIds, StackError> {
        let need = requested.count();
        if need == 0 {
            return Ok(requested.clone());
        }

        if !self.inner.iter().any(|existing| existing.same_identity(requested)) {
            return Err(StackError::Incompatible);
        }

        let Some(index) = self.inner.iter().position(|existing| {
            existing.same_identity(requested) && existing.count() >= need
        }) else {
            let have = self
                .inner
                .iter()
                .filter(|existing| existing.same_identity(requested))
                .map(UnitStackIds::count)
                .max()
                .unwrap_or(0);
            return Err(StackError::Insufficient { have, need });
        };

        if self.inner[index].count() == need {
            return Ok(self.inner.remove(index));
        }

        let taken = self.inner[index].with_count(need)?;
        let remaining = (&self.inner[index] - need)?;
        self.replace(index, remaining);
        Ok(taken)
    }
}

impl Deref for UnitStacksIds {
    type Target = [UnitStackIds];

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl std::ops::Index<usize> for UnitStacksIds {
    type Output = UnitStackIds;

    fn index(&self, index: usize) -> &Self::Output {
        &self.inner[index]
    }
}

impl IntoIterator for UnitStacksIds {
    type Item = UnitStackIds;
    type IntoIter = std::vec::IntoIter<UnitStackIds>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'a> IntoIterator for &'a UnitStacksIds {
    type Item = &'a UnitStackIds;
    type IntoIter = std::slice::Iter<'a, UnitStackIds>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl From<Vec<UnitStackIds>> for UnitStacksIds {
    fn from(stacks: Vec<UnitStackIds>) -> Self {
        Self::from_vec(stacks)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct StartingSetup {
    pub stacks: BTreeMap<TerritoryId, UnitStacksIds>,
}

impl StartingSetup {
    pub fn new(stacks: BTreeMap<TerritoryId, UnitStacksIds>) -> Self {
        Self { stacks }
    }

    pub fn from_placements<T>(
        placements: impl IntoIterator<Item = (T, UnitStackIds)>,
    ) -> Self
    where
        T: Into<TerritoryId>,
    {
        let mut stacks: BTreeMap<TerritoryId, UnitStacksIds> = BTreeMap::new();
        for (territory, stack) in placements {
            stacks.entry(territory.into()).or_default().push(stack);
        }
        Self { stacks }
    }
}

// ---------------------------------------------------------------------------
// Lifetime-resolved stacks (live game state)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GenericStack<'a> {
    pub power: &'a Power,
    pub unit: &'a Unit,
    pub count: u16,
}

impl<'a> GenericStack<'a> {
    pub fn new(power: &'a Power, unit: &'a Unit, count: u16) -> Self {
        Self { power, unit, count }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CarrierStack<'a> {
    pub power: &'a Power,
    pub unit: &'a Unit,
    pub cargo: UnitStacks<'a>,
}

impl<'a> CarrierStack<'a> {
    pub fn new(power: &'a Power, unit: &'a Unit, cargo: UnitStacks<'a>) -> Self {
        Self { power, unit, cargo }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AircraftStack<'a> {
    pub stack: GenericStack<'a>,
    pub fuel: u16,
}

impl<'a> AircraftStack<'a> {
    pub fn new(power: &'a Power, unit: &'a Unit, count: u16, fuel: u16) -> Self {
        Self {
            stack: GenericStack::new(power, unit, count),
            fuel,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnitStack<'a> {
    Generic(GenericStack<'a>),
    Carrier(CarrierStack<'a>),
    Aircraft(AircraftStack<'a>),
}

impl<'a> UnitStack<'a> {
    pub fn new(power: &'a Power, unit: &'a Unit, count: u16) -> Self {
        Self::Generic(GenericStack::new(power, unit, count))
    }

    pub fn carrier(power: &'a Power, unit: &'a Unit, cargo: UnitStacks<'a>) -> Self {
        Self::Carrier(CarrierStack::new(power, unit, cargo))
    }

    pub fn aircraft(power: &'a Power, unit: &'a Unit, count: u16, fuel: u16) -> Self {
        Self::Aircraft(AircraftStack::new(power, unit, count, fuel))
    }

    pub fn power(&self) -> &'a Power {
        match self {
            Self::Generic(stack) => stack.power,
            Self::Carrier(stack) => stack.power,
            Self::Aircraft(stack) => stack.stack.power,
        }
    }

    pub fn unit(&self) -> &'a Unit {
        match self {
            Self::Generic(stack) => stack.unit,
            Self::Carrier(stack) => stack.unit,
            Self::Aircraft(stack) => stack.stack.unit,
        }
    }

    pub fn count(&self) -> u16 {
        match self {
            Self::Generic(stack) => stack.count,
            Self::Carrier(_) => 1,
            Self::Aircraft(stack) => stack.stack.count,
        }
    }

    fn same_identity(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && std::ptr::eq(self.power(), other.power())
            && std::ptr::eq(self.unit(), other.unit())
    }

    fn with_count(&self, count: u16) -> Result<Self, StackError> {
        match self {
            Self::Generic(stack) => Ok(Self::Generic(GenericStack {
                power: stack.power,
                unit: stack.unit,
                count,
            })),
            Self::Aircraft(stack) => Ok(Self::Aircraft(AircraftStack {
                stack: GenericStack {
                    power: stack.stack.power,
                    unit: stack.stack.unit,
                    count,
                },
                fuel: stack.fuel,
            })),
            Self::Carrier(_) => Err(StackError::NonStackable),
        }
    }
}

impl<'a> Add for &UnitStack<'a> {
    type Output = Result<UnitStack<'a>, StackError>;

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

impl<'a> Add<u16> for &UnitStack<'a> {
    type Output = Result<UnitStack<'a>, StackError>;

    fn add(self, rhs: u16) -> Self::Output {
        if matches!(self, UnitStack::Carrier(_)) {
            return Err(StackError::NonStackable);
        }
        self.with_count(self.count().saturating_add(rhs))
    }
}

impl<'a> Sub<u16> for &UnitStack<'a> {
    type Output = Result<UnitStack<'a>, StackError>;

    fn sub(self, rhs: u16) -> Self::Output {
        if matches!(self, UnitStack::Carrier(_)) {
            return Err(StackError::NonStackable);
        }
        let have = self.count();
        if have < rhs {
            return Err(StackError::Insufficient { have, need: rhs });
        }
        self.with_count(have - rhs)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct UnitStacks<'a> {
    inner: Vec<UnitStack<'a>>,
}

impl<'a> UnitStacks<'a> {
    fn is_nonzero(stack: &UnitStack<'a>) -> bool {
        stack.count() > 0
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vec(stacks: Vec<UnitStack<'a>>) -> Self {
        Self {
            inner: stacks
                .into_iter()
                .filter(|stack| Self::is_nonzero(stack))
                .collect(),
        }
    }

    pub fn single(stack: UnitStack<'a>) -> Self {
        if Self::is_nonzero(&stack) {
            Self::from_vec(vec![stack])
        } else {
            Self::new()
        }
    }

    pub fn as_slice(&self) -> &[UnitStack<'a>] {
        &self.inner
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &UnitStack<'a>> {
        self.inner.iter()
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
                Err(StackError::Incompatible | StackError::NonStackable) => {}
                Err(StackError::Insufficient { .. }) => unreachable!(
                    "You cannot have an insufficient stack when merging. Those errors are only for subtracting."
                ),
            }
        }
        self.inner.push(incoming);
    }

    /// Remove units matching `requested` (same kind, power, and unit) and return them.
    ///
    /// Finds a single stored stack with equal or greater count, subtracts the requested
    /// quantity (or removes the stack entirely when counts match), and returns the taken
    /// stack. Returns [`StackError::Incompatible`] when no matching identity exists, or
    /// [`StackError::Insufficient`] when a match exists but none has enough units.
    pub fn take(&mut self, requested: &UnitStack<'a>) -> Result<UnitStack<'a>, StackError> {
        let need = requested.count();
        if need == 0 {
            return Ok(requested.clone());
        }

        if !self.inner.iter().any(|existing| existing.same_identity(requested)) {
            return Err(StackError::Incompatible);
        }

        let Some(index) = self.inner.iter().position(|existing| {
            existing.same_identity(requested) && existing.count() >= need
        }) else {
            let have = self
                .inner
                .iter()
                .filter(|existing| existing.same_identity(requested))
                .map(UnitStack::count)
                .max()
                .unwrap_or(0);
            return Err(StackError::Insufficient { have, need });
        };

        if self.inner[index].count() == need {
            return Ok(self.inner.remove(index));
        }

        let taken = self.inner[index].with_count(need)?;
        let remaining = (&self.inner[index] - need)?;
        self.replace(index, remaining);
        Ok(taken)
    }
}

/// Predicate: stack unit has the given ability.
pub fn with_ability(ability: UnitAbility) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.unit().abilities.contains(&ability)
}

/// Predicate: stack unit lacks the given ability.
pub fn without_ability(ability: UnitAbility) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| !stack.unit().abilities.contains(&ability)
}

/// Predicate: stack belongs to the given power.
pub fn from_power<'p>(power: &'p Power) -> impl Fn(&UnitStack<'_>) -> bool + 'p {
    move |stack| std::ptr::eq(stack.power(), power)
}

/// Predicate: stack does not belong to the given power.
pub fn not_from_power<'p>(power: &'p Power) -> impl Fn(&UnitStack<'_>) -> bool + 'p {
    move |stack| !std::ptr::eq(stack.power(), power)
}

/// Predicate: stack's power shares an alliance with the given power.
pub fn in_alliance_with<'p>(power: &'p Power) -> impl Fn(&UnitStack<'_>) -> bool + 'p {
    move |stack| stack.power().alliance == power.alliance
}

/// Predicate: stack's power is hostile to the given power.
pub fn not_in_alliance_with<'p>(power: &'p Power) -> impl Fn(&UnitStack<'_>) -> bool + 'p {
    move |stack| stack.power().alliance != power.alliance
}

impl<'a> Deref for UnitStacks<'a> {
    type Target = [UnitStack<'a>];

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> std::ops::Index<usize> for UnitStacks<'a> {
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

    #[test]
    fn add_merges_compatible_generic_stacks() {
        let a = UnitStackIds::new(0u16, 1u16, 2);
        let b = UnitStackIds::new(0u16, 1u16, 3);
        let merged = (&a + &b).expect("compatible");
        assert_eq!(merged.count(), 5);
        assert_eq!(a.count(), 2);
        assert_eq!(b.count(), 3);
        assert!(matches!(merged, UnitStackIds::Generic(_)));
    }

    #[test]
    fn add_rejects_incompatible_stacks() {
        let a = UnitStackIds::new(0u16, 1u16, 2);
        let b = UnitStackIds::aircraft(0u16, 1u16, 1, 3);
        assert_eq!(&a + &b, Err(StackError::Incompatible));
    }

    #[test]
    fn add_rejects_carrier_stacks() {
        let a = UnitStackIds::carrier(0u16, 1u16, UnitStacksIds::new());
        let b = UnitStackIds::carrier(0u16, 1u16, UnitStacksIds::new());
        assert_eq!(&a + &b, Err(StackError::NonStackable));
        assert_eq!(&a + 1u16, Err(StackError::NonStackable));
    }

    #[test]
    fn carrier_count_is_always_one() {
        let stack = UnitStackIds::carrier(0u16, 1u16, UnitStacksIds::new());
        assert_eq!(stack.count(), 1);
    }

    #[test]
    fn sub_rejects_carrier_stacks() {
        let stack = UnitStackIds::carrier(0u16, 1u16, UnitStacksIds::new());
        assert_eq!(&stack - 1u16, Err(StackError::NonStackable));
    }

    #[test]
    fn add_u16_increases_count() {
        let stack = UnitStackIds::new(0u16, 1u16, 2);
        let next = (&stack + 3u16).expect("no overflow");
        assert_eq!(next.count(), 5);
        assert_eq!(stack.count(), 2);
    }

    #[test]
    fn sub_u16_reduces_count() {
        let stack = UnitStackIds::new(0u16, 1u16, 5);
        let next = (&stack - 2u16).expect("enough units");
        assert_eq!(next.count(), 3);
        assert_eq!(stack.count(), 5);
    }

    #[test]
    fn sub_u16_rejects_insufficient() {
        let stack = UnitStackIds::new(0u16, 1u16, 2);
        assert_eq!(
            &stack - 3u16,
            Err(StackError::Insufficient { have: 2, need: 3 })
        );
    }

    #[test]
    fn add_u16_saturates_instead_of_overflowing() {
        let stack = UnitStackIds::new(0u16, 1u16, u16::MAX);
        assert_eq!(
            (&stack + 1u16).expect("saturating add"),
            UnitStackIds::new(0u16, 1u16, u16::MAX)
        );
    }

    #[test]
    fn merge_combines_compatible_generics() {
        let mut stacks = UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 2));
        stacks.merge(UnitStackIds::new(0u16, 1u16, 3));
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 5);
    }

    #[test]
    fn merge_keeps_carriers_separate() {
        let mut stacks =
            UnitStacksIds::single(UnitStackIds::carrier(0u16, 1u16, UnitStacksIds::new()));
        stacks.merge(UnitStackIds::carrier(0u16, 1u16, UnitStacksIds::new()));
        assert_eq!(stacks.len(), 2);
        assert!(stacks.iter().all(|s| matches!(s, UnitStackIds::Carrier(_))));
    }

    #[test]
    fn merge_does_not_merge_generic_into_carrier() {
        let mut stacks =
            UnitStacksIds::single(UnitStackIds::carrier(0u16, 1u16, UnitStacksIds::new()));
        stacks.merge(UnitStackIds::new(0u16, 1u16, 2));
        assert_eq!(stacks.len(), 2);
        assert!(matches!(stacks[0], UnitStackIds::Carrier(_)));
        assert!(matches!(stacks[1], UnitStackIds::Generic(_)));
        assert_eq!(stacks[1].count(), 2);
    }

    #[test]
    fn rejects_zero_count_on_push_and_merge() {
        let mut stacks = UnitStacksIds::new();
        stacks.push(UnitStackIds::new(0u16, 1u16, 0));
        assert!(stacks.is_empty());
        stacks.merge(UnitStackIds::new(0u16, 1u16, 0));
        assert!(stacks.is_empty());
    }

    #[test]
    fn from_vec_filters_zero_count_stacks() {
        let stacks = UnitStacksIds::from_vec(vec![
            UnitStackIds::new(0u16, 1u16, 2),
            UnitStackIds::new(0u16, 1u16, 0),
        ]);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 2);
    }

    #[test]
    fn replace_removes_zero_count_stack() {
        let mut stacks = UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 3));
        stacks.replace(0, UnitStackIds::new(0u16, 1u16, 0));
        assert!(stacks.is_empty());
    }

    #[test]
    fn replace_updates_nonzero_stack() {
        let mut stacks = UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 5));
        stacks.replace(0, UnitStackIds::new(0u16, 1u16, 2));
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 2);
    }

    #[test]
    fn take_removes_partial_matching_stack() {
        let mut stacks = UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 5));
        let taken = stacks
            .take(&UnitStackIds::new(0u16, 1u16, 2))
            .expect("enough units");
        assert_eq!(taken.count(), 2);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 3);
    }

    #[test]
    fn take_removes_entire_matching_stack() {
        let mut stacks = UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 3));
        let taken = stacks
            .take(&UnitStackIds::new(0u16, 1u16, 3))
            .expect("exact match");
        assert_eq!(taken.count(), 3);
        assert!(stacks.is_empty());
    }

    #[test]
    fn take_removes_carrier_entirely() {
        let carrier = UnitStackIds::carrier(0u16, 1u16, UnitStacksIds::new());
        let mut stacks = UnitStacksIds::single(carrier.clone());
        let taken = stacks.take(&carrier).expect("carrier present");
        assert!(matches!(taken, UnitStackIds::Carrier(_)));
        assert!(stacks.is_empty());
    }

    #[test]
    fn take_rejects_incompatible_identity() {
        let mut stacks = UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 3));
        assert_eq!(
            stacks.take(&UnitStackIds::new(0u16, 2u16, 1)),
            Err(StackError::Incompatible)
        );
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 3);
    }

    #[test]
    fn take_rejects_insufficient_quantity() {
        let mut stacks = UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 2));
        assert_eq!(
            stacks.take(&UnitStackIds::new(0u16, 1u16, 5)),
            Err(StackError::Insufficient { have: 2, need: 5 })
        );
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 2);
    }

    #[test]
    fn take_uses_stack_with_sufficient_quantity() {
        let mut stacks = UnitStacksIds::from_vec(vec![
            UnitStackIds::new(0u16, 1u16, 1),
            UnitStackIds::new(0u16, 1u16, 4),
        ]);
        let taken = stacks
            .take(&UnitStackIds::new(0u16, 1u16, 3))
            .expect("second stack has enough");
        assert_eq!(taken.count(), 3);
        assert_eq!(stacks.len(), 2);
        assert_eq!(stacks[0].count(), 1);
        assert_eq!(stacks[1].count(), 1);
    }
}
