use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Add, Deref, DerefMut, Sub};

use crate::action::error::{MovementError, NextPhaseError, resolve_catalog_err};
use crate::catalog::TerritoryId;
use crate::catalog::{Catalogs, PowerDef, TerritoryDef, UnitDef};
use crate::openapi_gen;
use crate::territory::TerritoryKind;
use crate::unit::{UnitAbilityName, UnitDomain};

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
                write!(
                    f,
                    "carrier stacks are unique and cannot be merged or resized"
                )
            }
            Self::Insufficient { have, need } => {
                write!(f, "insufficient units in stack: need {need}, have {have}")
            }
        }
    }
}

impl std::error::Error for StackError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GenericStack<'a> {
    pub power: PowerDef<'a>,
    pub unit: UnitDef<'a>,
    pub count: u16,
    /// Spent combat or noncombat movement this turn. Part of merge identity.
    pub moved: bool,
}

impl<'a> GenericStack<'a> {
    pub fn new(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16) -> Self {
        Self {
            power,
            unit,
            count,
            moved: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CarrierStack<'a> {
    pub power: PowerDef<'a>,
    pub unit: UnitDef<'a>,
    pub cargo: UnitStacks<'a>,
    pub moved: bool,
}

impl<'a> CarrierStack<'a> {
    pub fn new(power: PowerDef<'a>, unit: UnitDef<'a>, cargo: UnitStacks<'a>) -> Self {
        Self {
            power,
            unit,
            cargo,
            moved: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AircraftStack<'a> {
    pub stack: GenericStack<'a>,
    pub fuel: u16,
}

impl<'a> AircraftStack<'a> {
    pub fn new(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, fuel: u16) -> Self {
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
    pub fn new(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16) -> Self {
        Self::Generic(GenericStack::new(power, unit, count))
    }

    pub fn carrier(power: PowerDef<'a>, unit: UnitDef<'a>, cargo: UnitStacks<'a>) -> Self {
        Self::Carrier(CarrierStack::new(power, unit, cargo))
    }

    pub fn aircraft(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, fuel: u16) -> Self {
        Self::Aircraft(AircraftStack::new(power, unit, count, fuel))
    }

    pub fn power(&self) -> PowerDef<'a> {
        match self {
            Self::Generic(stack) => stack.power,
            Self::Carrier(stack) => stack.power,
            Self::Aircraft(stack) => stack.stack.power,
        }
    }

    pub fn unit(&self) -> UnitDef<'a> {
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

    // TODO: Having PhaseError in this struct is not preferred. Make a it so that all overflows in the crate use a standard overflow error.
    pub fn total_cost(&self) -> Result<u16, NextPhaseError> {
        self.unit()
            .stats
            .cost
            .checked_mul(self.count())
            .ok_or(NextPhaseError::CostOverflow {
                unit: self.unit().wire().clone(),
                count: self.count(),
            })
    }

    pub fn moved(&self) -> bool {
        match self {
            Self::Generic(stack) => stack.moved,
            Self::Carrier(stack) => stack.moved,
            // Aircraft use remaining fuel as their cross-phase budget, not this flag.
            // TODO: This is not preferred to have this silently give irrelevant data. Check for ways to use typing to garuntee that callers dont try using this on aircraft
            Self::Aircraft(_) => false,
        }
    }

    pub fn with_moved(self, moved: bool) -> Self {
        match self {
            Self::Generic(stack) => Self::Generic(GenericStack { moved, ..stack }),
            Self::Carrier(stack) => Self::Carrier(CarrierStack { moved, ..stack }),
            // TODO: This is not preferred to have this silently modify irrelevant data. Check for ways to use typing to garuntee that callers dont try using this on aircraft
            Self::Aircraft(stack) => Self::Aircraft(stack),
        }
    }

    /// Clear spent-movement flags (recurses into carrier cargo).
    pub fn clear_moved(&mut self) {
        match self {
            Self::Generic(stack) => stack.moved = false,
            Self::Carrier(stack) => {
                stack.moved = false;
                stack.cargo.clear_moved();
            }
            Self::Aircraft(stack) => stack.stack.moved = false,
        }
    }

    pub(crate) fn same_identity(&self, other: &Self) -> bool {
        self.same_unit_identity(other) && self.moved() == other.moved()
    }

    /// Combat removal identity: kind, power, unit, and aircraft fuel — not `moved`.
    pub(crate) fn same_unit_identity(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.power().id == other.power().id
            && self.unit().id == other.unit().id
            && match (self, other) {
                (Self::Aircraft(a), Self::Aircraft(b)) => a.fuel == b.fuel,
                (Self::Generic(_), Self::Generic(_)) | (Self::Carrier(_), Self::Carrier(_)) => true,
                _ => false,
            }
    }

    fn with_count(&self, count: u16) -> Result<Self, StackError> {
        match self {
            Self::Generic(stack) => Ok(Self::Generic(GenericStack {
                power: stack.power,
                unit: stack.unit,
                count,
                moved: stack.moved,
            })),
            Self::Aircraft(stack) => Ok(Self::Aircraft(AircraftStack {
                stack: GenericStack {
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

    /// Remove units matching `requested` (same kind, power, unit, and movement identity)
    /// and return them.
    ///
    /// Finds a single stored stack with equal or greater count, subtracts the requested
    /// quantity (or removes the stack entirely when counts match), and returns the taken
    /// stack. Returns [`StackError::Incompatible`] when no matching identity exists, or
    /// [`StackError::Insufficient`] when a match exists but none has enough units.
    pub fn take(&mut self, requested: &UnitStack<'a>) -> Result<UnitStack<'a>, StackError> {
        self.take_matching(requested, UnitStack::same_identity)
    }

    /// Like [`take`], but ignores `moved` so combat actions can select by unit type.
    pub fn take_unit(&mut self, requested: &UnitStack<'a>) -> Result<UnitStack<'a>, StackError> {
        self.take_matching(requested, UnitStack::same_unit_identity)
    }

    fn take_matching(
        &mut self,
        requested: &UnitStack<'a>,
        same: fn(&UnitStack<'a>, &UnitStack<'a>) -> bool,
    ) -> Result<UnitStack<'a>, StackError> {
        let need = requested.count();
        if need == 0 {
            return Ok(requested.clone());
        }

        if !self.inner.iter().any(|existing| same(existing, requested)) {
            return Err(StackError::Incompatible);
        }

        let Some(index) = self
            .inner
            .iter()
            .position(|existing| same(existing, requested) && existing.count() >= need)
        else {
            let have = self
                .inner
                .iter()
                .filter(|existing| same(existing, requested))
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

    /// Clear `moved` on every stack (including carrier cargo).
    pub fn clear_moved(&mut self) {
        for stack in &mut self.inner {
            stack.clear_moved();
        }
    }

    /// Clear `moved` on stacks belonging to `power`, then merge compatible stacks.
    pub fn merge_up_for(&mut self, power: PowerDef<'a>) {
        for stack in &mut self.inner {
            if stack.power().id == power.id {
                stack.clear_moved();
            } else if let UnitStack::Carrier(carrier) = stack {
                carrier.cargo.merge_up_for(power);
            }
        }
        self.consolidate();
    }

    /// Re-merge all stacks so equal identities collapse (recurses into carrier cargo).
    pub fn consolidate(&mut self) {
        let old = std::mem::take(&mut self.inner);
        for mut stack in old {
            if let UnitStack::Carrier(carrier) = &mut stack {
                carrier.cargo.consolidate();
            }
            self.merge(stack);
        }
    }
}

/// Predicate: stack unit has the given ability.
pub fn with_ability(ability: UnitAbilityName) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.unit().has_ability(ability)
}

/// Predicate: stack unit lacks the given ability.
pub fn without_ability(ability: UnitAbilityName) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| !stack.unit().has_ability(ability)
}

/// Predicate: stack belongs to the given power.
pub fn from_power(power: PowerDef<'_>) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.power().id == power.id
}

/// Predicate: stack does not belong to the given power.
pub fn not_from_power(power: PowerDef<'_>) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.power().id != power.id
}

/// Predicate: stack's power shares an alliance with the given power.
pub fn in_alliance_with(power: PowerDef<'_>) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.power().alliance == power.alliance
}

/// Predicate: stack's power is hostile to the given power.
pub fn not_in_alliance_with(power: PowerDef<'_>) -> impl Fn(&UnitStack<'_>) -> bool {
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

/// Units grouped by the territory they occupy or will be placed on.
///
/// Empty [`UnitStacks`] are dropped on insertion.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PlacedUnitStacks<'a> {
    inner: BTreeMap<TerritoryId, UnitStacks<'a>>,
}

impl<'a> PlacedUnitStacks<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(stacks: BTreeMap<TerritoryId, UnitStacks<'a>>) -> Self {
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

    pub fn iter(&self) -> impl Iterator<Item = (TerritoryId, &UnitStacks<'a>)> {
        self.inner
            .iter()
            .map(|(territory, stacks)| (*territory, stacks))
    }

    /// Merge `stack` into `territory` with no placement-rule checks.
    pub fn merge(&mut self, territory: TerritoryId, stack: UnitStack<'a>) {
        self.inner.entry(territory).or_default().merge(stack);
        if self.inner.get(&territory).is_some_and(UnitStacks::is_empty) {
            self.inner.remove(&territory);
        }
    }

    /// Place `stack` on `territory` after domain and ownership checks.
    ///
    /// `owner` is the current controller of `territory`. Land units (and air
    /// units on land) may only be placed when that controller is the stack's power.
    pub fn place(
        &mut self,
        territory: crate::catalog::TerritoryDef<'a>,
        territory_owner: Option<PowerDef<'a>>,
        stack: UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        let territory_id = territory.id;
        let unit = stack.unit();
        if !unit.domain.allowed_on(territory.kind) {
            return Err(NextPhaseError::DomainMismatch {
                unit: unit.wire().clone(),
                territory: territory.wire().clone(),
            });
        }
        let territory_owned_by_stack = territory_owner
            .map(|power| power.id == stack.power().id)
            .unwrap_or(false);
        match unit.domain {
            UnitDomain::Land => {
                if !territory_owned_by_stack {
                    return Err(NextPhaseError::UnownedPlacement(territory_id));
                }
            }
            UnitDomain::Air => {
                if territory.kind == TerritoryKind::Land && !territory_owned_by_stack {
                    return Err(NextPhaseError::UnownedPlacement(territory_id));
                }
            }
            UnitDomain::Sea => {}
        }
        self.merge(territory_id, stack);
        Ok(())
    }
}

impl<'a> Deref for PlacedUnitStacks<'a> {
    type Target = BTreeMap<TerritoryId, UnitStacks<'a>>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> DerefMut for PlacedUnitStacks<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl<'a> IntoIterator for PlacedUnitStacks<'a> {
    type Item = (TerritoryId, UnitStacks<'a>);
    type IntoIter = std::collections::btree_map::IntoIter<TerritoryId, UnitStacks<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'a, 'b> IntoIterator for &'b PlacedUnitStacks<'a> {
    type Item = (&'b TerritoryId, &'b UnitStacks<'a>);
    type IntoIter = std::collections::btree_map::Iter<'b, TerritoryId, UnitStacks<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl<'a> From<BTreeMap<TerritoryId, UnitStacks<'a>>> for PlacedUnitStacks<'a> {
    fn from(stacks: BTreeMap<TerritoryId, UnitStacks<'a>>) -> Self {
        Self::from_map(stacks)
    }
}

/// Maximum territories in a path (origin + destination + intermediate hops).
///
/// Ensures hop count `path.len() - 1` fits in [`u16`].
pub(crate) const MAX_UNIT_MOVE_PATH_LEN: usize = u16::MAX as usize + 1;

/// Resolved unit move: path and stack borrow the ruleset catalogs.
///
/// The path always includes origin and destination, has at least two territories, and at most
/// [`MAX_UNIT_MOVE_PATH_LEN`] so [`UnitMove::hops`] fits in [`u16`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitMove<'a> {
    /// Full route including origin and destination: `[start, …, end]`.
    path: Vec<TerritoryDef<'a>>,
    pub stack: UnitStack<'a>,
}

impl<'a> UnitMove<'a> {
    fn validate_path_len(len: usize) -> Result<(), MovementError> {
        if (2..=MAX_UNIT_MOVE_PATH_LEN).contains(&len) {
            Ok(())
        } else {
            Err(MovementError::InvalidPath)
        }
    }

    fn new(path: Vec<TerritoryDef<'a>>, stack: UnitStack<'a>) -> Result<Self, MovementError> {
        Self::validate_path_len(path.len())?;
        Ok(Self { path, stack })
    }

    pub fn path(&self) -> &[TerritoryDef<'a>] {
        &self.path
    }

    /// Edge count along the path: `path.len() - 1`.
    pub fn hops(&self) -> u16 {
        (self.path.len() - 1) as u16
    }

    pub fn origin(&self) -> TerritoryDef<'a> {
        self.path
            .first()
            .copied()
            .expect("UnitMove path has at least two territories")
    }

    pub fn destination(&self) -> TerritoryDef<'a> {
        self.path
            .last()
            .copied()
            .expect("UnitMove path has at least two territories")
    }

    pub fn resolve(
        catalogs: &'a Catalogs,
        mv: &openapi_gen::UnitMove,
    ) -> Result<Self, NextPhaseError> {
        Self::validate_path_len(mv.path.len())?;
        let stack = catalogs
            .resolve_stack(mv.stack.as_ref())
            .map_err(resolve_catalog_err)?;
        let mut path = Vec::with_capacity(mv.path.len());
        for &territory_id in &mv.path {
            path.push(
                catalogs
                    .territory(TerritoryId::new(territory_id))
                    .map_err(resolve_catalog_err)?,
            );
        }
        Self::new(path, stack).map_err(Into::into)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UnitMoves<'a> {
    pub moves: Vec<UnitMove<'a>>,
}

impl<'a> UnitMoves<'a> {
    pub fn new(moves: Vec<UnitMove<'a>>) -> Self {
        Self { moves }
    }

    pub fn resolve(
        catalogs: &'a Catalogs,
        moves: &[openapi_gen::UnitMove],
    ) -> Result<Self, NextPhaseError> {
        let mut out = Vec::with_capacity(moves.len());
        for unit_move in moves {
            out.push(UnitMove::resolve(catalogs, unit_move)?);
        }
        Ok(Self { moves: out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::error::MovementError;
    use crate::api_convert::{wire_move_new, wire_stack_new};
    use crate::catalog::TerritoryId;
    use crate::loaded::LoadedRuleset;

    #[test]
    fn place_rejects_land_unit_on_sea() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let sea = loaded.catalogs.territory(TerritoryId::new(2)).unwrap();
        let red = loaded.catalogs.power_at(crate::catalog::PowerId::new(0));
        let infantry = UnitStack::new(
            red,
            loaded.catalogs.unit_at(crate::catalog::UnitId::new(0)),
            1,
        );
        let err = placed.place(sea, None, infantry).unwrap_err();
        assert!(matches!(err, NextPhaseError::DomainMismatch { .. }));
    }

    #[test]
    fn place_rejects_unowned_land() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let eastland = loaded.catalogs.territory(TerritoryId::new(0)).unwrap();
        let red = loaded.catalogs.power_at(crate::catalog::PowerId::new(0));
        let blue = loaded.catalogs.power_at(crate::catalog::PowerId::new(1));
        let infantry = UnitStack::new(
            red,
            loaded.catalogs.unit_at(crate::catalog::UnitId::new(0)),
            1,
        );
        let err = placed.place(eastland, Some(blue), infantry).unwrap_err();
        assert_eq!(err, NextPhaseError::UnownedPlacement(TerritoryId::new(0)));
    }

    #[test]
    fn place_merges_onto_owned_land() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let eastland = loaded.catalogs.territory(TerritoryId::new(0)).unwrap();
        let red = loaded.catalogs.power_at(crate::catalog::PowerId::new(0));
        let infantry = UnitStack::new(
            red,
            loaded.catalogs.unit_at(crate::catalog::UnitId::new(0)),
            2,
        );
        placed.place(eastland, Some(red), infantry).unwrap();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[&TerritoryId::new(0)][0].count(), 2);
    }

    #[test]
    fn resolve_rejects_short_path() {
        let loaded = LoadedRuleset::example_tiny();
        let mv = wire_move_new([TerritoryId::new(0)], wire_stack_new(0u16, 0u16, 1));
        let err = UnitMove::resolve(&loaded.catalogs, &mv).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidPath)
        );
    }

    #[test]
    fn resolve_rejects_overlong_path() {
        let loaded = LoadedRuleset::example_tiny();
        let path = vec![TerritoryId::new(0); MAX_UNIT_MOVE_PATH_LEN + 1];
        let mv = wire_move_new(path, wire_stack_new(0u16, 0u16, 1));
        let err = UnitMove::resolve(&loaded.catalogs, &mv).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidPath)
        );
    }
}
