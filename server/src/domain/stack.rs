use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Add, Deref, DerefMut, Sub};

use super::cargo::cargo_profile;
use super::catalog::{PowerDef, TerritoryDef, UnitDef};
use crate::action::error::{LoadError, MovementError, NextPhaseError};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbility, UnitDomain};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StackError {
    /// Stacks differ in power, unit, abilities, or movement state and cannot be merged.
    Incompatible,
    /// Not enough units in the stack to subtract.
    Insufficient { have: u16, need: u16 },
}

impl fmt::Display for StackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incompatible => write!(f, "incompatible unit stacks"),
            Self::Insufficient { have, need } => {
                write!(f, "insufficient units in stack: need {need}, have {have}")
            }
        }
    }
}

impl std::error::Error for StackError {}

/// Runtime state for catalog abilities that carry per-stack data.
///
/// Prefer this struct over `BTreeMap<StatefulAbilityKind, _>` while the set of
/// stateful abilities stays small (Cargo, Fuel, …). Each `Option` field is one
/// discriminant slot — at most one runtime entry per kind. Switch to a map when
/// many heterogeneous payloads make new fields unwieldy.
///
/// Marker abilities (`FirstStrike`, etc.) stay on [`UnitDef::abilities`] only.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AbilityState<'a> {
    /// Present when the unit has the Cargo catalog ability. An empty hold is
    /// `Some` with no stacks, not `None`.
    pub cargo: Option<UnitStacks<'a>>,
    pub fuel: Option<u16>,
}

impl<'a> AbilityState<'a> {
    pub fn for_unit(unit: UnitDef<'a>) -> Self {
        let mut abilities = Self::default();
        if cargo_profile(unit.abilities).is_some() {
            abilities.cargo = Some(UnitStacks::new());
        }
        if unit.domain == UnitDomain::Air {
            abilities.fuel = Some(unit.stats.movement);
        }
        abilities
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitStack<'a> {
    pub power: PowerDef<'a>,
    pub unit: UnitDef<'a>,
    pub count: u16,
    /// Spent combat or noncombat movement this turn. Part of merge identity.
    pub moved: bool,
    pub abilities: AbilityState<'a>,
}

impl<'a> UnitStack<'a> {
    pub fn new(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16) -> Self {
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities: AbilityState::for_unit(unit),
        }
    }

    pub fn with_abilities(
        power: PowerDef<'a>,
        unit: UnitDef<'a>,
        count: u16,
        abilities: AbilityState<'a>,
    ) -> Self {
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities,
        }
    }

    pub fn with_cargo(
        power: PowerDef<'a>,
        unit: UnitDef<'a>,
        count: u16,
        cargo: UnitStacks<'a>,
    ) -> Self {
        let mut abilities = AbilityState::for_unit(unit);
        abilities.cargo = Some(cargo);
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities,
        }
    }

    pub fn with_fuel(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, fuel: u16) -> Self {
        let mut abilities = AbilityState::for_unit(unit);
        abilities.fuel = Some(fuel);
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities,
        }
    }

    // TODO: Having PhaseError in this struct is not preferred. Make a it so that all overflows in the crate use a standard overflow error.
    pub fn total_cost(&self) -> Result<u16, NextPhaseError> {
        self.unit
            .stats
            .cost
            .checked_mul(self.count)
            .ok_or(NextPhaseError::CostOverflow {
                unit: self.unit.wire().clone(),
                count: self.count,
            })
    }

    pub fn with_moved(mut self, moved: bool) -> Self {
        // Aircraft spend fuel instead of the moved flag.
        if !self.spends_fuel() {
            self.moved = moved;
        }
        self
    }

    /// Whether this stack spends [`AbilityState::fuel`] per hop instead of using [`Self::moved`].
    pub fn spends_fuel(&self) -> bool {
        self.abilities.fuel.is_some()
    }

    /// Decrement remaining fuel by `hops` for stacks with a fuel ability.
    pub fn spend_fuel(self, hops: u16) -> Result<Self, MovementError> {
        let Some(fuel) = self.abilities.fuel else {
            return Err(MovementError::MissingFuelAbility(self.unit.id));
        };
        if hops > fuel {
            return Err(MovementError::InsufficientFuel {
                unit: self.unit.id,
                need: hops,
                have: fuel,
            });
        }
        let mut stack = self;
        stack.abilities.fuel = Some(fuel - hops);
        Ok(stack)
    }

    /// Reset remaining movement fuel to the unit's movement stat.
    pub fn refresh_fuel(&mut self) {
        if let Some(fuel) = self.abilities.fuel.as_mut() {
            *fuel = self.unit.stats.movement;
        }
    }

    /// Clear spent-movement flags (recurses into cargo).
    pub fn clear_moved(&mut self) {
        self.moved = false;
        if let Some(cargo) = &mut self.abilities.cargo {
            cargo.clear_moved();
        }
    }

    pub(crate) fn same_identity(&self, other: &Self) -> bool {
        self.same_unit_identity(other) && self.moved == other.moved
    }

    /// Combat removal identity: power, unit, and abilities — not `moved`.
    pub(crate) fn same_unit_identity(&self, other: &Self) -> bool {
        self.power.id == other.power.id
            && self.unit.id == other.unit.id
            && self.abilities == other.abilities
    }

    fn with_count(&self, count: u16) -> Self {
        Self {
            power: self.power,
            unit: self.unit,
            count,
            moved: self.moved,
            abilities: self.abilities.clone(),
        }
    }
}

impl<'a> Add for &UnitStack<'a> {
    type Output = Result<UnitStack<'a>, StackError>;

    fn add(self, rhs: Self) -> Self::Output {
        if !self.same_identity(rhs) {
            return Err(StackError::Incompatible);
        }
        self + rhs.count
    }
}

impl<'a> Add<u16> for &UnitStack<'a> {
    type Output = Result<UnitStack<'a>, StackError>;

    fn add(self, rhs: u16) -> Self::Output {
        Ok(self.with_count(self.count.saturating_add(rhs)))
    }
}

impl<'a> Sub<u16> for &UnitStack<'a> {
    type Output = Result<UnitStack<'a>, StackError>;

    fn sub(self, rhs: u16) -> Self::Output {
        let have = self.count;
        if have < rhs {
            return Err(StackError::Insufficient { have, need: rhs });
        }
        Ok(self.with_count(have - rhs))
    }
}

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
                Err(StackError::Incompatible) => {}
                Err(StackError::Insufficient { .. }) => unreachable!(
                    "You cannot have an insufficient stack when merging. Those errors are only for subtracting."
                ),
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

    fn take_matching(
        &mut self,
        requested: &UnitStack<'a>,
        same: fn(&UnitStack<'a>, &UnitStack<'a>) -> bool,
    ) -> Result<UnitStack<'a>, StackError> {
        let need = requested.count;
        if need == 0 {
            return Ok(requested.clone());
        }

        if !self.inner.iter().any(|existing| same(existing, requested)) {
            return Err(StackError::Incompatible);
        }

        let Some(index) = self
            .inner
            .iter()
            .position(|existing| same(existing, requested) && existing.count >= need)
        else {
            let have = self
                .inner
                .iter()
                .filter(|existing| same(existing, requested))
                .map(|s| s.count)
                .max()
                .unwrap_or(0);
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

/// Predicate: stack unit has the given ability.
pub fn with_ability(ability: impl Into<UnitAbility>) -> impl Fn(&UnitStack<'_>) -> bool {
    let ability = ability.into();
    move |stack| stack.unit.has_ability(ability.clone())
}

/// Predicate: stack unit lacks the given ability.
pub fn without_ability(ability: impl Into<UnitAbility>) -> impl Fn(&UnitStack<'_>) -> bool {
    let ability = ability.into();
    move |stack| !stack.unit.has_ability(ability.clone())
}

/// Predicate: stack belongs to the given power.
pub fn from_power(power: PowerDef<'_>) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.power.id == power.id
}

/// Predicate: stack does not belong to the given power.
pub fn not_from_power(power: PowerDef<'_>) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.power.id != power.id
}

/// Predicate: stack's power shares an alliance with the given power.
pub fn in_alliance_with(power: PowerDef<'_>) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.power.alliance == power.alliance
}

/// Predicate: stack's power is hostile to the given power.
pub fn not_in_alliance_with(power: PowerDef<'_>) -> impl Fn(&UnitStack<'_>) -> bool {
    move |stack| stack.power.alliance != power.alliance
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
/// Keys are [`TerritoryDef`]; [`TerritoryDef`] implements [`Borrow`]`<`[`TerritoryId`]`>`,
/// so the deref'd [`BTreeMap`] supports `get` / `get_mut` / `remove` with `&TerritoryId`.
///
/// Empty [`UnitStacks`] are dropped on insertion. [`Self::merge`] and [`Self::place`]
/// reject stacks whose unit domain is incompatible with the target territory.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PlacedUnitStacks<'a> {
    inner: BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>,
}

impl<'a> PlacedUnitStacks<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(
        stacks: BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>,
    ) -> Result<Self, NextPhaseError> {
        let mut placed = Self::new();
        for (territory, territory_stacks) in stacks {
            for stack in territory_stacks {
                placed.merge(territory, stack)?;
            }
        }
        Ok(placed)
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (TerritoryDef<'a>, &UnitStacks<'a>)> {
        self.inner
            .iter()
            .map(|(territory, stacks)| (*territory, stacks))
    }

    pub fn or_default_stacks(&mut self, territory: TerritoryDef<'a>) -> &mut UnitStacks<'a> {
        self.inner.entry(territory).or_default()
    }

    /// Merge `stack` into `territory` when the unit domain is compatible with the territory.
    pub fn merge(
        &mut self,
        territory: TerritoryDef<'a>,
        stack: UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        if !stack.unit.domain.allowed_on(territory.kind) {
            return Err(NextPhaseError::DomainMismatch {
                unit: stack.unit.wire().clone(),
                territory: territory.wire().clone(),
            });
        }
        self.inner.entry(territory).or_default().merge(stack);
        if self
            .inner
            .get(&territory.id)
            .is_some_and(UnitStacks::is_empty)
        {
            self.inner.remove(&territory.id);
        }
        Ok(())
    }

    /// Place `stack` on `territory` after domain and ownership checks.
    ///
    /// `owner` is the current controller of `territory`. Land units (and air
    /// units on land) may only be placed when that controller is the stack's power.
    pub fn place(
        &mut self,
        territory: TerritoryDef<'a>,
        territory_owner: Option<PowerDef<'a>>,
        stack: UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        let territory_id = territory.id;
        let unit = stack.unit;
        if !unit.domain.allowed_on(territory.kind) {
            return Err(NextPhaseError::DomainMismatch {
                unit: unit.wire().clone(),
                territory: territory.wire().clone(),
            });
        }
        let territory_owned_by_stack = territory_owner
            .map(|power| power == stack.power)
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
        self.merge(territory, stack)
    }
}

impl<'a> Deref for PlacedUnitStacks<'a> {
    type Target = BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>;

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
    type Item = (TerritoryDef<'a>, UnitStacks<'a>);
    type IntoIter = std::collections::btree_map::IntoIter<TerritoryDef<'a>, UnitStacks<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'a, 'b> IntoIterator for &'b PlacedUnitStacks<'a> {
    type Item = (&'b TerritoryDef<'a>, &'b UnitStacks<'a>);
    type IntoIter = std::collections::btree_map::Iter<'b, TerritoryDef<'a>, UnitStacks<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl<'a> From<BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>> for PlacedUnitStacks<'a> {
    fn from(stacks: BTreeMap<TerritoryDef<'a>, UnitStacks<'a>>) -> Self {
        Self::from_map(stacks).expect("placed stacks must match territory domains")
    }
}

pub(crate) const MAX_UNIT_MOVE_PATH_LEN: usize = u16::MAX as usize + 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MoveAction<'a> {
    Travel(TerritoryDef<'a>),
    Load {
        territory: TerritoryDef<'a>,
        cargo: UnitStack<'a>,
    },
    Unload(TerritoryDef<'a>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitMove<'a> {
    pub origin: TerritoryDef<'a>,
    path: Vec<MoveAction<'a>>,
    pub stack: UnitStack<'a>,
}

impl<'a> UnitMove<'a> {
    fn validate_path_len(len: usize) -> Result<(), MovementError> {
        if (1..=MAX_UNIT_MOVE_PATH_LEN).contains(&len) {
            Ok(())
        } else {
            Err(MovementError::InvalidPath)
        }
    }

    fn validate_path_carrier_actions(
        path: &[MoveAction<'a>],
        stack: &UnitStack<'a>,
    ) -> Result<(), MovementError> {
        let has_load_unload = path
            .iter()
            .any(|step| matches!(step, MoveAction::Load { .. } | MoveAction::Unload(_)));
        if has_load_unload && cargo_profile(stack.unit.abilities).is_none() {
            return Err(MovementError::Load(LoadError::NonCarrierUnit {
                unit: stack.unit.id,
            }));
        }
        Ok(())
    }

    pub(crate) fn new(
        origin: TerritoryDef<'a>,
        path: Vec<MoveAction<'a>>,
        stack: UnitStack<'a>,
    ) -> Result<Self, MovementError> {
        Self::validate_path_len(path.len())?;
        Self::validate_path_carrier_actions(&path, &stack)?;
        Ok(Self {
            origin,
            path,
            stack,
        })
    }

    pub fn path(&self) -> &[MoveAction<'a>] {
        &self.path
    }

    pub fn travel_steps(&self) -> impl DoubleEndedIterator<Item = TerritoryDef<'a>> + '_ {
        self.path.iter().filter_map(|step| match step {
            MoveAction::Travel(territory) => Some(*territory),
            _ => None,
        })
    }

    pub fn hops(&self) -> u16 {
        self.travel_steps().count() as u16
    }

    pub fn destination(&self) -> TerritoryDef<'a> {
        self.path
            .iter()
            .rev()
            .find_map(|step| match step {
                MoveAction::Travel(territory) => Some(*territory),
                _ => None,
            })
            .unwrap_or(self.origin)
    }

    pub fn traveled(&self) -> bool {
        self.path
            .iter()
            .any(|step| matches!(step, MoveAction::Travel(_)))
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
}

#[cfg(test)]
mod tests {
    use super::super::catalog::{PowerId, TerritoryId, UnitId};
    use super::*;
    use crate::action::error::{LoadError, MovementError};
    use crate::domain::api::convert::{
        self, wire_move_with_actions, wire_stack_new, wire_travel, wire_unload,
    };
    use crate::domain::loaded::LoadedRuleset;

    #[test]
    fn spends_fuel_for_air_stacks_only() {
        let loaded = LoadedRuleset::example_tiny();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let fighter = loaded.catalogs.unit_at(UnitId::new(1));
        let infantry = loaded.catalogs.unit_at(UnitId::new(0));
        assert!(UnitStack::new(red, fighter, 1).spends_fuel());
        assert!(!UnitStack::new(red, infantry, 1).spends_fuel());
    }

    #[test]
    fn with_moved_is_noop_for_fuel_stacks() {
        let loaded = LoadedRuleset::example_tiny();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let fighter = loaded.catalogs.unit_at(UnitId::new(1));
        let stack = UnitStack::with_fuel(red, fighter, 1, 4);
        assert!(!stack.with_moved(true).moved);
    }

    #[test]
    fn merges_identical_carrier_stacks() {
        let loaded = LoadedRuleset::example_tiny();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let transport = loaded.catalogs.unit_at(UnitId::new(2));
        let carrier = UnitStack::with_cargo(red, transport, 1, UnitStacks::new());
        let mut stacks = UnitStacks::new();
        stacks.merge(carrier.clone());
        stacks.merge(carrier);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 2);
    }

    #[test]
    fn merge_rejects_land_unit_on_sea() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let sea = loaded.catalogs.territory(TerritoryId::new(2)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 1);
        let err = placed.merge(sea, infantry).unwrap_err();
        assert!(matches!(err, NextPhaseError::DomainMismatch { .. }));
    }

    #[test]
    fn place_rejects_land_unit_on_sea() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let sea = loaded.catalogs.territory(TerritoryId::new(2)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 1);
        let err = placed.place(sea, None, infantry).unwrap_err();
        assert!(matches!(err, NextPhaseError::DomainMismatch { .. }));
    }

    #[test]
    fn place_rejects_unowned_land() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let eastland = loaded.catalogs.territory(TerritoryId::new(0)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let blue = loaded.catalogs.power_at(PowerId::new(1));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 1);
        let err = placed.place(eastland, Some(blue), infantry).unwrap_err();
        assert_eq!(err, NextPhaseError::UnownedPlacement(TerritoryId::new(0)));
    }

    #[test]
    fn place_merges_onto_owned_land() {
        let loaded = LoadedRuleset::example_tiny();
        let mut placed = PlacedUnitStacks::new();
        let eastland = loaded.catalogs.territory(TerritoryId::new(0)).unwrap();
        let red = loaded.catalogs.power_at(PowerId::new(0));
        let infantry = UnitStack::new(red, loaded.catalogs.unit_at(UnitId::new(0)), 2);
        placed.place(eastland, Some(red), infantry).unwrap();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed.get(&TerritoryId::new(0)).unwrap()[0].count, 2);
    }

    #[test]
    fn resolve_rejects_load_unload_on_non_carrier() {
        let loaded = LoadedRuleset::example_tiny();
        let mv = wire_move_with_actions(2u16, [wire_unload(0u16)], wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&loaded.catalogs, &mv).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::LoadError(LoadError::NonCarrierUnit {
                unit: UnitId::new(0),
            })
        );
    }

    #[test]
    fn resolve_rejects_empty_path() {
        let loaded = LoadedRuleset::example_tiny();
        let mv = wire_move_with_actions(0u16, [], wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&loaded.catalogs, &mv).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidPath)
        );
    }

    #[test]
    fn resolve_rejects_overlong_path() {
        let loaded = LoadedRuleset::example_tiny();
        let path = (0..=MAX_UNIT_MOVE_PATH_LEN)
            .map(|_| wire_travel(TerritoryId::new(0)))
            .collect::<Vec<_>>();
        let mv = wire_move_with_actions(0u16, path, wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&loaded.catalogs, &mv).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidPath)
        );
    }
}
