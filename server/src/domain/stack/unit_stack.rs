use std::ops::{Add, Sub};

use super::error::StackError;
use super::unit_stacks::UnitStacks;
use crate::action::error::{MovementError, NextPhaseError};
use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::cargo::cargo_profile;
use crate::domain::catalog::{PowerDef, UnitDef};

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

    pub fn with_abilities(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, abilities: AbilityState<'a>) -> Self {
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities,
        }
    }

    pub fn with_cargo(power: PowerDef<'a>, unit: UnitDef<'a>, count: u16, cargo: UnitStacks<'a>) -> Self {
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
        self.unit.stats.cost.checked_mul(self.count).ok_or(NextPhaseError::CostOverflow {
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
        self.power.id == other.power.id && self.unit.id == other.unit.id && self.abilities == other.abilities
    }

    pub(super) fn with_count(&self, count: u16) -> Self {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::catalog::{PowerId, UnitId};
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
}
