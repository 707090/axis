use crate::domain::catalog::Resolve;
use std::collections::BTreeSet;
use std::ops::{Add, Sub};

use super::error::StackError;
use super::unit_stacks::UnitStacks;
use crate::action::MovementError;
use crate::domain::api::openapi_gen::{self, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{CatalogResolved, Catalogs, Power, PowerId, TechId, Unit, UnitId};
use crate::domain::ruleset::ValidateError;
use crate::domain::tech::effective_movement;

/// Per-stack runtime payload for catalog abilities that carry stack-specific data.
///
/// Whether a field actually *applies* to a stack is answered exactly once, by asking the catalog
/// (`cargo_profile()`, `domain == Air`, `has_ability(SustainDamage)`, `bombard_attack()`) --
/// never by this struct. A field here is simply unused when the unit doesn't have the matching
/// ability, so "unit has ability" and "stack carries ability state" can't disagree: only the
/// catalog is ever asked. Reach these fields only through [`UnitStack`]'s accessor/`_mut`
/// methods, which do that gating (and so need `&Catalogs` to do it).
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

/// Read-only view onto a [`UnitStack`]'s ability-gated state, resolved against a catalog once at
/// construction (via [`UnitStack::abilities`]) so each accessor needs no further catalog lookup.
pub struct UnitAbilityView<'a> {
    unit: &'a Unit,
    abilities: &'a AbilityState,
}

impl<'a> UnitAbilityView<'a> {
    /// Remaining movement fuel, or `None` if this unit has no fuel ability.
    pub fn fuel(&self) -> Option<u16> {
        (self.unit.domain == UnitDomain::Air).then_some(self.abilities.fuel)
    }

    /// Whether this unit sustains damage, and whether it's currently damaged -- `None` if the
    /// unit has no `SustainDamage` ability.
    pub fn sustain_damage(&self) -> Option<bool> {
        self.unit.has_ability(UnitAbilityTag::SustainDamage).then_some(self.abilities.sustain_damage)
    }

    /// Whether this unit has already bombarded this turn -- `None` if it has no bombard attack.
    pub fn bombarded(&self) -> Option<bool> {
        self.unit.bombard_attack().is_some().then_some(self.abilities.bombarded)
    }

    /// Cargo hold contents, or `None` if this unit has no Cargo ability.
    pub fn cargo(&self) -> Option<&'a UnitStacks> {
        self.unit.cargo_profile().is_some().then_some(&self.abilities.cargo)
    }
}

/// Mutable view onto a [`UnitStack`]'s ability-gated state. See [`UnitAbilityView`].
pub struct UnitAbilityViewMut<'a> {
    unit: &'a Unit,
    abilities: &'a mut AbilityState,
}

impl<'a> UnitAbilityViewMut<'a> {
    /// Mutable remaining fuel, or `None` if this unit has no fuel ability.
    ///
    /// Consumes the view so the returned reference keeps the view's full `'a` lifetime rather
    /// than being shortened to an implicit `&mut self` borrow.
    pub fn fuel_mut(self) -> Option<&'a mut u16> {
        if self.unit.domain == UnitDomain::Air {
            Some(&mut self.abilities.fuel)
        } else {
            None
        }
    }

    /// Mutable sustain-damage flag, or `None` if the unit has no `SustainDamage` ability.
    pub fn sustain_damage_mut(self) -> Option<&'a mut bool> {
        if self.unit.has_ability(UnitAbilityTag::SustainDamage) {
            Some(&mut self.abilities.sustain_damage)
        } else {
            None
        }
    }

    /// Mutable bombarded-this-turn flag, or `None` if the unit has no bombard attack.
    pub fn bombarded_mut(self) -> Option<&'a mut bool> {
        if self.unit.bombard_attack().is_some() {
            Some(&mut self.abilities.bombarded)
        } else {
            None
        }
    }

    /// Mutable cargo hold, or `None` if this unit has no Cargo ability.
    pub fn cargo_mut(self) -> Option<&'a mut UnitStacks> {
        if self.unit.cargo_profile().is_some() {
            Some(&mut self.abilities.cargo)
        } else {
            None
        }
    }

    /// Cargo profile and mutable hold together, or `None` if this unit has no Cargo ability.
    ///
    /// Consumes the view so the profile (borrowed from the catalog) and the hold (borrowed from
    /// the stack) keep their independent lifetimes -- callers can hold both without a conflict.
    pub fn cargo_mut_with_profile(self) -> Option<(&'a openapi_gen::UnitAbilityCargo, &'a mut UnitStacks)> {
        let UnitAbilityViewMut { unit, abilities } = self;
        let profile = unit.cargo_profile()?;
        Some((profile, &mut abilities.cargo))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitStack {
    pub power: PowerId,
    pub unit: UnitId,
    pub count: u16,
    /// Spent combat or noncombat movement this turn. Part of merge identity.
    pub moved: bool,
    abilities: AbilityState,
}

impl UnitStack {
    /// IPC cost for this stack (`cost * count`). `None` on `u16` overflow.
    pub fn total_cost(&self, catalogs: &Catalogs) -> Option<u16> {
        self.unit.resolve(&catalogs).stats.cost.checked_mul(self.count)
    }

    /// View onto this stack's ability-gated state (fuel, cargo, sustain damage, bombarded),
    /// resolved against `catalogs` once so each accessor reads it directly.
    pub fn abilities<'a>(&'a self, catalogs: &'a Catalogs) -> UnitAbilityView<'a> {
        UnitAbilityView {
            unit: self.unit.resolve(&catalogs),
            abilities: &self.abilities,
        }
    }

    /// Mutable view onto this stack's ability-gated state. See [`Self::abilities`].
    pub fn abilities_mut<'a>(&'a mut self, catalogs: &'a Catalogs) -> UnitAbilityViewMut<'a> {
        UnitAbilityViewMut {
            unit: self.unit.resolve(&catalogs),
            abilities: &mut self.abilities,
        }
    }

    pub fn with_moved(mut self, catalogs: &Catalogs, moved: bool) -> Self {
        // Aircraft spend fuel instead of the moved flag.
        if self.abilities(catalogs).fuel().is_none() {
            self.moved = moved;
        }
        self
    }

    /// Decrement remaining fuel by `hops` for stacks with a fuel ability.
    pub fn spend_fuel(self, catalogs: &Catalogs, hops: u16) -> Result<Self, MovementError> {
        let Some(fuel) = self.abilities(catalogs).fuel() else {
            return Err(MovementError::MissingFuelAbility(self.unit));
        };
        if hops > fuel {
            return Err(MovementError::ExceedsFuel {
                unit: self.unit,
                need: hops,
                have: fuel,
            });
        }
        let mut stack = self;
        if let Some(remaining) = stack.abilities_mut(catalogs).fuel_mut() {
            *remaining = fuel - hops;
        }
        Ok(stack)
    }

    /// Reset remaining movement fuel to the unit's effective movement (Long-Range aware).
    pub fn refresh_fuel(&mut self, catalogs: &Catalogs, owned_techs: &BTreeSet<TechId>) {
        let movement = effective_movement(self.unit.resolve(&catalogs), owned_techs);
        if let Some(fuel) = self.abilities_mut(catalogs).fuel_mut() {
            *fuel = movement;
        }
    }

    /// Clear spent-movement flags (recurses into cargo). Also resets bombarded-this-turn.
    pub fn clear_moved(&mut self, catalogs: &Catalogs) {
        self.moved = false;
        if let Some(bombarded) = self.abilities_mut(catalogs).bombarded_mut() {
            *bombarded = false;
        }
        if let Some(cargo) = self.abilities_mut(catalogs).cargo_mut() {
            cargo.clear_moved(catalogs);
        }
    }

    pub(crate) fn same_identity(&self, other: &Self) -> bool {
        self.same_unit_identity(other) && self.moved == other.moved
    }

    /// Combat removal identity: power, unit, and abilities — not `moved`.
    pub(crate) fn same_unit_identity(&self, other: &Self) -> bool {
        self.power == other.power && self.unit == other.unit && self.abilities == other.abilities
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

    /// Construct a fresh stack with ability defaults derived from `unit` (fuel seeded to its
    /// movement stat when applicable; everything else starts at its empty/false default).
    pub(crate) fn seeded(power: Power, unit: Unit, count: u16) -> Self {
        let abilities = AbilityState::for_unit(&unit);
        Self {
            power: power.id,
            unit: unit.id,
            count,
            moved: false,
            abilities,
        }
    }
}

impl CatalogResolved for UnitStack {
    type Input = openapi_gen::UnitStack;
    type Output = UnitStack;

    fn from_wire(catalogs: &Catalogs, stack: &openapi_gen::UnitStack) -> Result<UnitStack, ValidateError> {
        let power = PowerId::new(stack.power);
        catalogs.try_power(power)?;
        let unit_id = UnitId::new(stack.unit);
        let unit = catalogs.try_unit(unit_id)?;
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
            unit: unit_id,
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
        let view = stack.abilities(catalogs);
        openapi_gen::UnitStack {
            power: stack.power.get(),
            unit: stack.unit.get(),
            count: stack.count,
            moved: Some(stack.moved),
            abilities: Box::new(openapi_gen::AbilityState {
                cargo: view.cargo().map(|cargo| Box::new(UnitStacks::to_wire(&catalogs, cargo))),
                fuel: view.fuel().map(i64::from),
                sustain_damage: view.sustain_damage(),
                bombarded: view.bombarded(),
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
        let red = *PowerId::new(0).resolve(&catalogs);
        let fighter = UnitId::new(1).resolve(&catalogs);
        let infantry = UnitId::new(0).resolve(&catalogs);
        assert!(UnitStack::new(red, fighter.clone(), 1).abilities(&catalogs).fuel().is_some());
        assert!(UnitStack::new(red, infantry.clone(), 1).abilities(&catalogs).fuel().is_none());
    }

    #[test]
    fn with_moved_is_noop_for_fuel_stacks() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(0).resolve(&catalogs);
        let fighter = UnitId::new(1).resolve(&catalogs);
        let stack = UnitStack::with_fuel(&catalogs, red, fighter.clone(), 1, 4);
        assert!(!stack.with_moved(&catalogs, true).moved);
    }

    #[test]
    fn sustain_damage_seeds_undamaged_for_battleship_only() {
        let game_config = red_land_sea().units([&UNIT_BATTLESHIP, &UNIT_CRUISER]).expect_build("battleship sustain");
        let catalogs = game_config.try_catalogs().expect("validated");
        let power = *PowerId::new(0).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let cruiser = UnitId::new(1).resolve(&catalogs);
        assert!(battleship.has_ability(UnitAbilityTag::SustainDamage));
        assert!(!cruiser.has_ability(UnitAbilityTag::SustainDamage));
        assert_eq!(UnitStack::new(power, battleship.clone(), 1).abilities(&catalogs).sustain_damage(), Some(false));
        assert_eq!(UnitStack::new(power, cruiser.clone(), 1).abilities(&catalogs).sustain_damage(), None);
    }

    #[test]
    fn bombarded_seeds_unfired_for_bombard_ships() {
        let game_config = red_land_sea().units([&UNIT_BATTLESHIP, &UNIT_CRUISER, &UNIT_INFANTRY]).expect_build("bombard seed");
        let catalogs = game_config.try_catalogs().expect("validated");
        let power = *PowerId::new(0).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let cruiser = UnitId::new(1).resolve(&catalogs);
        let infantry = UnitId::new(2).resolve(&catalogs);
        assert_eq!(UnitStack::new(power, battleship.clone(), 1).abilities(&catalogs).bombarded(), Some(false));
        assert_eq!(UnitStack::new(power, cruiser.clone(), 1).abilities(&catalogs).bombarded(), Some(false));
        assert_eq!(UnitStack::new(power, infantry.clone(), 1).abilities(&catalogs).bombarded(), None);
    }
}
