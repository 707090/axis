use std::ops::{Add, Sub};

use super::error::StackError;
use super::unit_stacks::UnitStacks;
use crate::action::MovementError;
use crate::domain::api::openapi_gen::{self, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{CatalogResolved, Catalogs, Power, PowerId, Unit, UnitId};
use crate::domain::ruleset::ValidateError;

/// Per-stack runtime payload for catalog abilities that carry stack-specific data.
///
/// Whether a field actually *applies* to a stack is answered exactly once, by asking
/// [`UnitStack::unit`] (`cargo_profile()`, `domain == Air`, `has_ability(SustainDamage)`,
/// `bombard_attack()`) -- never by this struct. A field here is simply unused when the unit
/// doesn't have the matching ability, so "unit has ability" and "stack carries ability state"
/// can't disagree: only the unit is ever asked. Reach these fields only through
/// [`UnitStack`]'s accessor/setter methods, which do that gating.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct AbilityState {
    cargo: UnitStacks,
    fuel: u16,
    sustain_damage: bool,
    bombarded: bool,
}

impl AbilityState {
    fn for_unit(unit: &Unit) -> Self {
        Self {
            cargo: UnitStacks::new(),
            fuel: if unit.domain == UnitDomain::Air { unit.stats.movement } else { 0 },
            sustain_damage: false,
            bombarded: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitStack {
    pub power: Power,
    pub unit: Unit,
    pub count: u16,
    /// Spent combat or noncombat movement this turn. Part of merge identity.
    pub moved: bool,
    abilities: AbilityState,
}

impl UnitStack {
    /// IPC cost for this stack (`cost * count`). `None` on `u16` overflow.
    pub fn total_cost(&self) -> Option<u16> {
        self.unit.stats.cost.checked_mul(self.count)
    }

    pub fn with_moved(mut self, moved: bool) -> Self {
        // Aircraft spend fuel instead of the moved flag.
        if !self.spends_fuel() {
            self.moved = moved;
        }
        self
    }

    /// Whether this stack spends fuel per hop instead of using [`Self::moved`].
    pub fn spends_fuel(&self) -> bool {
        self.unit.domain == UnitDomain::Air
    }

    /// Remaining movement fuel, or `None` if this unit has no fuel ability.
    pub fn remaining_fuel(&self) -> Option<u16> {
        self.spends_fuel().then_some(self.abilities.fuel)
    }

    /// Set remaining fuel directly (search/graded-move seeding). Meaningful only when
    /// [`Self::spends_fuel`]; harmless no-op data otherwise.
    pub fn set_remaining_fuel(&mut self, fuel: u16) {
        self.abilities.fuel = fuel;
    }

    /// Decrement remaining fuel by `hops` for stacks with a fuel ability.
    pub fn spend_fuel(self, hops: u16) -> Result<Self, MovementError> {
        if !self.spends_fuel() {
            return Err(MovementError::MissingFuelAbility(self.unit.id));
        }
        let fuel = self.abilities.fuel;
        if hops > fuel {
            return Err(MovementError::ExceedsFuel {
                unit: self.unit.id,
                need: hops,
                have: fuel,
            });
        }
        let mut stack = self;
        stack.abilities.fuel = fuel - hops;
        Ok(stack)
    }

    /// Reset remaining movement fuel to the unit's movement stat.
    pub fn refresh_fuel(&mut self) {
        if self.spends_fuel() {
            self.abilities.fuel = self.unit.stats.movement;
        }
    }

    /// Clear spent-movement flags (recurses into cargo). Also resets bombarded-this-turn.
    pub fn clear_moved(&mut self) {
        self.moved = false;
        if self.is_bombarded().is_some() {
            self.abilities.bombarded = false;
        }
        if let Some(cargo) = self.cargo_mut() {
            cargo.clear_moved();
        }
    }

    /// Hits one ship in this stack can still absorb (undamaged sustain = 2).
    pub fn absorb_capacity(&self) -> u16 {
        match self.is_sustain_damaged() {
            Some(false) => 2,
            _ => 1,
        }
    }

    /// Whether this unit sustains damage, and whether it's currently damaged -- `None` if the
    /// unit has no `SustainDamage` ability.
    pub fn is_sustain_damaged(&self) -> Option<bool> {
        self.unit.has_ability(UnitAbilityTag::SustainDamage).then_some(self.abilities.sustain_damage)
    }

    /// Clone with sustain-damage state set (for damage/destroy intents).
    pub fn with_sustain_damage(&self, damaged: bool) -> Self {
        let mut stack = self.clone();
        stack.set_sustain_damaged(damaged);
        stack
    }

    pub fn set_sustain_damaged(&mut self, damaged: bool) {
        self.abilities.sustain_damage = damaged;
    }

    /// Casualty intent that damages an undamaged sustain unit (1 hit).
    pub fn is_sustain_damage_intent(&self) -> bool {
        self.is_sustain_damaged() == Some(false)
    }

    /// Whether this unit has already bombarded this turn -- `None` if it has no bombard attack.
    pub fn is_bombarded(&self) -> Option<bool> {
        self.unit.bombard_attack().is_some().then_some(self.abilities.bombarded)
    }

    /// Set the bombarded-this-turn flag directly. Meaningful only when [`Self::is_bombarded`]
    /// is `Some`; harmless no-op data otherwise.
    pub fn set_bombarded(&mut self, bombarded: bool) {
        self.abilities.bombarded = bombarded;
    }

    /// Cargo hold contents, or `None` if this unit has no Cargo ability.
    pub fn cargo(&self) -> Option<&UnitStacks> {
        self.unit.cargo_profile().is_some().then_some(&self.abilities.cargo)
    }

    /// Mutable cargo hold, or `None` if this unit has no Cargo ability.
    pub fn cargo_mut(&mut self) -> Option<&mut UnitStacks> {
        if self.unit.cargo_profile().is_some() {
            Some(&mut self.abilities.cargo)
        } else {
            None
        }
    }

    /// Replace the cargo hold directly. Meaningful only when the unit has a Cargo ability;
    /// harmless no-op data otherwise.
    pub fn set_cargo(&mut self, cargo: UnitStacks) {
        self.abilities.cargo = cargo;
    }

    /// Cargo profile and mutable hold together, or `None` if this unit has no Cargo ability.
    ///
    /// Split out from [`Self::cargo_mut`] for callers that also need the profile alongside a
    /// mutable hold borrow -- going through two separate accessor calls would hold two
    /// conflicting borrows of `self`.
    pub fn cargo_mut_with_profile(&mut self) -> Option<(&openapi_gen::UnitAbilityCargo, &mut UnitStacks)> {
        let Self { unit, abilities, .. } = self;
        let profile = unit.cargo_profile()?;
        Some((profile, &mut abilities.cargo))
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
            unit: self.unit.clone(),
            count,
            moved: self.moved,
            abilities: self.abilities.clone(),
        }
    }

    /// Construct a fresh stack with ability defaults derived from `unit` (fuel seeded to its
    /// movement stat when applicable; everything else starts at its empty/false default).
    pub(crate) fn seeded(power: Power, unit: Unit, count: u16) -> Self {
        let abilities = AbilityState::for_unit(&unit);
        Self {
            power,
            unit,
            count,
            moved: false,
            abilities,
        }
    }
}

impl<'a> CatalogResolved for UnitStack {
    type Input = openapi_gen::UnitStack;
    type Output = UnitStack;

    fn from_wire(catalogs: &Catalogs, stack: &openapi_gen::UnitStack) -> Result<UnitStack, ValidateError> {
        let power = *catalogs.try_power(PowerId::new(stack.power))?;
        let unit = catalogs.try_unit(UnitId::new(stack.unit))?.clone();
        let wire = stack.abilities.as_ref();

        let cargo = match &wire.cargo {
            Some(cargo) => UnitStacks::from_wire(&catalogs, cargo.as_ref())?,
            None => UnitStacks::new(),
        };
        let fuel = match wire.fuel {
            Some(fuel) => u16::try_from(fuel).map_err(|_| ValidateError::ValueOutOfRange {
                field: "abilities.fuel",
                value: u16::MAX,
            })?,
            None if unit.domain == UnitDomain::Air => unit.stats.movement,
            None => 0,
        };

        Ok(UnitStack {
            power,
            unit,
            count: stack.count,
            moved: stack.moved.unwrap_or(false),
            abilities: AbilityState {
                cargo,
                fuel,
                sustain_damage: wire.sustain_damage.unwrap_or(false),
                bombarded: wire.bombarded.unwrap_or(false),
            },
        })
    }

    fn to_wire(catalogs: &Catalogs, stack: &UnitStack) -> openapi_gen::UnitStack {
        openapi_gen::UnitStack {
            power: stack.power.id.get(),
            unit: stack.unit.id.get(),
            count: stack.count,
            moved: Some(stack.moved),
            abilities: Box::new(openapi_gen::AbilityState {
                cargo: stack.cargo().map(|cargo| Box::new(UnitStacks::to_wire(&catalogs, cargo))),
                fuel: stack.remaining_fuel().map(i64::from),
                sustain_damage: stack.is_sustain_damaged(),
                bombarded: stack.is_bombarded(),
            }),
        }
    }
}

impl Add for &UnitStack {
    type Output = Result<UnitStack, StackError>;

    fn add(self, rhs: Self) -> Self::Output {
        if !self.same_identity(rhs) {
            return Err(StackError::Incompatible);
        }
        self + rhs.count
    }
}

impl Add<u16> for &UnitStack {
    type Output = Result<UnitStack, StackError>;

    fn add(self, rhs: u16) -> Self::Output {
        Ok(self.with_count(self.count.saturating_add(rhs)))
    }
}

impl Sub<u16> for &UnitStack {
    type Output = Result<UnitStack, StackError>;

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
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::UnitAbilityTag;
    use crate::domain::catalog::test::{UNIT_BATTLESHIP, UNIT_CRUISER, UNIT_INFANTRY};
    use crate::domain::catalog::{PowerId, UnitId};
    use crate::domain::ruleset::test::red_land_sea;

    #[test]
    fn spends_fuel_for_air_stacks_only() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *catalogs.expect_power(PowerId::new(0));
        let fighter = catalogs.expect_unit(UnitId::new(1));
        let infantry = catalogs.expect_unit(UnitId::new(0));
        assert!(UnitStack::new(red, fighter.clone(), 1).spends_fuel());
        assert!(!UnitStack::new(red, infantry.clone(), 1).spends_fuel());
    }

    #[test]
    fn with_moved_is_noop_for_fuel_stacks() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *catalogs.expect_power(PowerId::new(0));
        let fighter = catalogs.expect_unit(UnitId::new(1));
        let stack = UnitStack::with_fuel(red, fighter.clone(), 1, 4);
        assert!(!stack.with_moved(true).moved);
    }

    #[test]
    fn sustain_damage_seeds_undamaged_for_battleship_only() {
        let game_config = red_land_sea().units([&UNIT_BATTLESHIP, &UNIT_CRUISER]).expect_build("battleship sustain");
        let catalogs = game_config.try_catalogs().expect("validated");
        let power = *catalogs.expect_power(PowerId::new(0));
        let battleship = catalogs.expect_unit(UnitId::new(0));
        let cruiser = catalogs.expect_unit(UnitId::new(1));
        assert!(battleship.has_ability(UnitAbilityTag::SustainDamage));
        assert!(!cruiser.has_ability(UnitAbilityTag::SustainDamage));
        assert_eq!(UnitStack::new(power, battleship.clone(), 1).is_sustain_damaged(), Some(false));
        assert_eq!(UnitStack::new(power, cruiser.clone(), 1).is_sustain_damaged(), None);
    }

    #[test]
    fn bombarded_seeds_unfired_for_bombard_ships() {
        let game_config = red_land_sea().units([&UNIT_BATTLESHIP, &UNIT_CRUISER, &UNIT_INFANTRY]).expect_build("bombard seed");
        let catalogs = game_config.try_catalogs().expect("validated");
        let power = *catalogs.expect_power(PowerId::new(0));
        let battleship = catalogs.expect_unit(UnitId::new(0));
        let cruiser = catalogs.expect_unit(UnitId::new(1));
        let infantry = catalogs.expect_unit(UnitId::new(2));
        assert_eq!(UnitStack::new(power, battleship.clone(), 1).is_bombarded(), Some(false));
        assert_eq!(UnitStack::new(power, cruiser.clone(), 1).is_bombarded(), Some(false));
        assert_eq!(UnitStack::new(power, infantry.clone(), 1).is_bombarded(), None);
    }
}
