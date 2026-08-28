use std::collections::BTreeMap;
use std::ops::{Add, Deref, DerefMut};

use crate::catalog::{PowerId, TerritoryId, UnitId};
use crate::stack::StackError;

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct GenericStackIds {
    pub power: PowerId,
    pub unit: UnitId,
    pub count: u16,
    #[serde(default)]
    pub moved: bool,
}

impl GenericStackIds {
    pub fn new(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> Self {
        Self {
            power: power.into(),
            unit: unit.into(),
            count,
            moved: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CarrierStackIds {
    pub power: PowerId,
    pub unit: UnitId,
    pub cargo: UnitStacksIds,
    #[serde(default)]
    pub moved: bool,
}

impl CarrierStackIds {
    pub fn new(power: impl Into<PowerId>, unit: impl Into<UnitId>, cargo: UnitStacksIds) -> Self {
        Self {
            power: power.into(),
            unit: unit.into(),
            cargo,
            moved: false,
        }
    }
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct AircraftStackIds {
    pub stack: GenericStackIds,
    pub fuel: u16,
}

impl AircraftStackIds {
    pub fn new(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16, fuel: u16) -> Self {
        Self {
            stack: GenericStackIds::new(power, unit, count),
            fuel,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind")]
pub enum UnitStackIds {
    #[serde(rename = "Generic")]
    Generic(GenericStackIds),
    #[serde(rename = "Carrier")]
    Carrier(CarrierStackIds),
    #[serde(rename = "Aircraft")]
    Aircraft(AircraftStackIds),
}

impl UnitStackIds {
    pub fn new(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> Self {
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

    fn moved(&self) -> bool {
        match self {
            Self::Generic(stack) => stack.moved,
            Self::Carrier(stack) => stack.moved,
            Self::Aircraft(_) => false,
        }
    }

    fn same_identity(&self, other: &Self) -> bool {
        self.same_unit_identity(other) && self.moved() == other.moved()
    }

    fn same_unit_identity(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.power() == other.power()
            && self.unit() == other.unit()
            && match (self, other) {
                (Self::Aircraft(a), Self::Aircraft(b)) => a.fuel == b.fuel,
                (Self::Generic(_), Self::Generic(_)) | (Self::Carrier(_), Self::Carrier(_)) => true,
                _ => false,
            }
    }

    fn with_count(&self, count: u16) -> Result<Self, StackError> {
        match self {
            Self::Generic(stack) => Ok(Self::Generic(GenericStackIds {
                power: stack.power,
                unit: stack.unit,
                count,
                moved: stack.moved,
            })),
            Self::Aircraft(stack) => Ok(Self::Aircraft(AircraftStackIds {
                stack: GenericStackIds {
                    power: stack.stack.power,
                    unit: stack.stack.unit,
                    count,
                    moved: stack.stack.moved,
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

/// Co-located unit stacks (territory, submerged zone, carrier cargo, …).
///
/// Every stored [`UnitStackIds`] has a non-zero [`UnitStackIds::count`]. Zero-count stacks are
/// rejected on insertion.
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

    pub fn push(&mut self, stack: UnitStackIds) {
        if Self::is_nonzero(&stack) {
            self.inner.push(stack);
        }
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

/// Units grouped by territory they occupy or will be placed on (catalog IDs).
///
/// Empty [`UnitStacksIds`] are dropped on insertion.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct PlacedUnitStacksIds {
    inner: BTreeMap<TerritoryId, UnitStacksIds>,
}

impl PlacedUnitStacksIds {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(stacks: BTreeMap<TerritoryId, UnitStacksIds>) -> Self {
        Self {
            inner: stacks
                .into_iter()
                .filter(|(_, stacks)| !stacks.is_empty())
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (TerritoryId, &UnitStacksIds)> {
        self.inner
            .iter()
            .map(|(territory, stacks)| (*territory, stacks))
    }
}

impl Deref for PlacedUnitStacksIds {
    type Target = BTreeMap<TerritoryId, UnitStacksIds>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for PlacedUnitStacksIds {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl IntoIterator for PlacedUnitStacksIds {
    type Item = (TerritoryId, UnitStacksIds);
    type IntoIter = std::collections::btree_map::IntoIter<TerritoryId, UnitStacksIds>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'a> IntoIterator for &'a PlacedUnitStacksIds {
    type Item = (&'a TerritoryId, &'a UnitStacksIds);
    type IntoIter = std::collections::btree_map::Iter<'a, TerritoryId, UnitStacksIds>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl From<BTreeMap<TerritoryId, UnitStacksIds>> for PlacedUnitStacksIds {
    fn from(stacks: BTreeMap<TerritoryId, UnitStacksIds>) -> Self {
        Self::from_map(stacks)
    }
}

/// Wire/history form of a single unit move (catalog IDs only).
///
/// The path includes origin and destination and must have at least two territories before
/// [`UnitMove::resolve`](crate::stack::UnitMove::resolve).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnitMoveIds {
    /// Full route including origin and destination: `[start, …, end]`.
    pub path: Vec<TerritoryId>,
    pub stack: UnitStackIds,
}

impl UnitMoveIds {
    pub fn new(
        path: impl IntoIterator<Item = impl Into<TerritoryId>>,
        stack: UnitStackIds,
    ) -> Self {
        Self {
            path: path.into_iter().map(Into::into).collect(),
            stack,
        }
    }
}

/// Wire/history form of a movement phase payload.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnitMovesIds {
    pub moves: Vec<UnitMoveIds>,
}

impl UnitMovesIds {
    pub fn new(moves: Vec<UnitMoveIds>) -> Self {
        Self { moves }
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
    fn add_u16_increases_count() {
        let stack = UnitStackIds::new(0u16, 1u16, 2);
        let next = (&stack + 3u16).expect("no overflow");
        assert_eq!(next.count(), 5);
        assert_eq!(stack.count(), 2);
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
    fn rejects_zero_count_on_push() {
        let mut stacks = UnitStacksIds::new();
        stacks.push(UnitStackIds::new(0u16, 1u16, 0));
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
}
