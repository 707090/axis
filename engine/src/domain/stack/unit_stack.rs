use crate::domain::catalog::Resolve;
use std::collections::BTreeSet;
use std::ops::Add;

use super::error::StackError;
use super::unit_stacks::UnitStacks;
use crate::action::MovementError;
use crate::domain::api::openapi_gen::{self, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{CatalogResolved, PowerId, TechId, UnitId};
#[cfg(any(test, feature = "test-support"))]
use crate::domain::catalog::{Power, Unit};
use crate::domain::rules::Rules;
use crate::domain::rules::ValidateError;
use crate::domain::tech::effective_stats;

/// Per-stack runtime payload for catalog abilities that carry stack-specific data.
///
/// Whether a field actually *applies* to a stack is answered exactly once, by each ability's
/// `has_*_ability` method (`has_cargo_ability`, `has_fuel_ability`, `has_sustain_damage_ability`,
/// `has_bombarded_ability`) -- never by this struct. A field here is simply unused when the unit
/// doesn't have the matching ability, so "unit has ability" and "stack carries ability state"
/// can't disagree: only the catalog is ever asked. Reach these fields only through [`UnitStack`]'s
/// accessor/`_mut`/`set_*` methods, which do that gating (and so need `&Rules` to do it).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct AbilityState {
    cargo: UnitStacks,
    fuel: u16,
    sustain_damage: bool,
    bombarded: bool,
}

impl AbilityState {
    #[cfg(any(test, feature = "test-support"))]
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
    pub power: PowerId,
    pub unit: UnitId,
    pub count: u16,
    /// Spent combat or noncombat movement this turn. Part of merge identity.
    pub moved: bool,
    abilities: AbilityState,
}

impl UnitStack {
    /// IPC cost for this stack (`cost * count`). `None` on `u16` overflow.
    pub fn total_cost(&self, rules: &Rules) -> Option<u16> {
        self.unit.resolve(&rules).stats.cost.checked_mul(self.count)
    }

    // --- Cargo ---

    /// Whether this unit has a Cargo ability.
    pub fn has_cargo_ability(&self, rules: &Rules) -> bool {
        self.unit.resolve(rules).cargo_profile().is_some()
    }

    /// Cargo hold contents, or `Err(StackError::AbilityNotPresent)` if this unit has no Cargo ability.
    pub fn cargo(&self, rules: &Rules) -> Result<&UnitStacks, StackError> {
        if self.has_cargo_ability(rules) {
            Ok(&self.abilities.cargo)
        } else {
            Err(StackError::AbilityNotPresent { unit: self.unit })
        }
    }

    /// Mutable cargo hold, or `Err(StackError::AbilityNotPresent)` if this unit has no Cargo
    /// ability, or `Err(StackError::StackedCarrierCargo)` if `count != 1` -- a hold belongs to
    /// one hull, so a merged group of carriers can't say which hull it would belong to.
    pub fn cargo_mut(&mut self, rules: &Rules) -> Result<&mut UnitStacks, StackError> {
        if !self.has_cargo_ability(rules) {
            return Err(StackError::AbilityNotPresent { unit: self.unit });
        }
        if self.count != 1 {
            return Err(StackError::StackedCarrierCargo { unit: self.unit });
        }
        Ok(&mut self.abilities.cargo)
    }

    /// Cargo profile and mutable hold together, or `Err(StackError::AbilityNotPresent)` /
    /// `Err(StackError::StackedCarrierCargo)` under the same conditions as [`cargo_mut`](Self::cargo_mut).
    ///
    /// Resolves the unit against `rules` first so the profile (borrowed from the catalog) and the
    /// hold (borrowed from the stack) keep independent lifetimes -- callers can hold both without
    /// a conflict.
    pub fn cargo_mut_with_profile<'a>(&'a mut self, rules: &'a Rules) -> Result<(&'a openapi_gen::UnitAbilityCargo, &'a mut UnitStacks), StackError> {
        let profile = self.unit.resolve(rules).cargo_profile().ok_or(StackError::AbilityNotPresent { unit: self.unit })?;
        if self.count != 1 {
            return Err(StackError::StackedCarrierCargo { unit: self.unit });
        }
        Ok((profile, &mut self.abilities.cargo))
    }

    // --- Fuel ---

    /// Whether this unit has the fuel ability (air units only).
    pub fn has_fuel_ability(&self, rules: &Rules) -> bool {
        self.unit.resolve(rules).domain == UnitDomain::Air
    }

    /// Remaining movement fuel, or `Err(StackError::AbilityNotPresent)` if this unit has no fuel ability.
    pub fn fuel(&self, rules: &Rules) -> Result<u16, StackError> {
        if self.has_fuel_ability(rules) {
            Ok(self.abilities.fuel)
        } else {
            Err(StackError::AbilityNotPresent { unit: self.unit })
        }
    }

    /// Mutable remaining fuel, or `Err(StackError::AbilityNotPresent)` if this unit has no fuel ability.
    pub fn fuel_mut(&mut self, rules: &Rules) -> Result<&mut u16, StackError> {
        if self.has_fuel_ability(rules) {
            Ok(&mut self.abilities.fuel)
        } else {
            Err(StackError::AbilityNotPresent { unit: self.unit })
        }
    }

    /// Write remaining fuel when this unit has the fuel ability.
    pub fn set_fuel(&mut self, rules: &Rules, value: u16) -> Result<(), StackError> {
        *self.fuel_mut(rules)? = value;
        Ok(())
    }

    /// Reset remaining movement fuel to the unit's effective movement (Long-Range aware).
    pub fn refresh_fuel(&mut self, rules: &Rules, owned_techs: &BTreeSet<TechId>) -> Result<(), StackError> {
        let movement = effective_stats(self.unit.resolve(&rules), owned_techs).movement;
        self.set_fuel(rules, movement)
    }

    // --- Sustain damage ---

    /// Whether this unit has the `SustainDamage` ability.
    pub fn has_sustain_damage_ability(&self, rules: &Rules) -> bool {
        self.unit.resolve(rules).has_ability(UnitAbilityTag::SustainDamage)
    }

    /// Whether this unit sustains damage, and whether it's currently damaged -- `Err(StackError::AbilityNotPresent)`
    /// if the unit has no `SustainDamage` ability.
    pub fn sustain_damage(&self, rules: &Rules) -> Result<bool, StackError> {
        if self.has_sustain_damage_ability(rules) {
            Ok(self.abilities.sustain_damage)
        } else {
            Err(StackError::AbilityNotPresent { unit: self.unit })
        }
    }

    /// Mutable sustain-damage flag, or `Err(StackError::AbilityNotPresent)` if the unit has no `SustainDamage` ability.
    pub fn sustain_damage_mut(&mut self, rules: &Rules) -> Result<&mut bool, StackError> {
        if self.has_sustain_damage_ability(rules) {
            Ok(&mut self.abilities.sustain_damage)
        } else {
            Err(StackError::AbilityNotPresent { unit: self.unit })
        }
    }

    /// Write the sustain-damage flag when this unit has `SustainDamage`.
    pub fn set_sustain_damage(&mut self, rules: &Rules, value: bool) -> Result<(), StackError> {
        *self.sustain_damage_mut(rules)? = value;
        Ok(())
    }

    // --- Bombarded ---

    /// Whether this unit has a bombard attack.
    pub fn has_bombarded_ability(&self, rules: &Rules) -> bool {
        self.unit.resolve(rules).bombard_attack().is_some()
    }

    /// Whether this unit has already bombarded this turn -- `Err(StackError::AbilityNotPresent)`
    /// if it has no bombard attack.
    pub fn bombarded(&self, rules: &Rules) -> Result<bool, StackError> {
        if self.has_bombarded_ability(rules) {
            Ok(self.abilities.bombarded)
        } else {
            Err(StackError::AbilityNotPresent { unit: self.unit })
        }
    }

    /// Mutable bombarded-this-turn flag, or `Err(StackError::AbilityNotPresent)` if the unit has no bombard attack.
    pub fn bombarded_mut(&mut self, rules: &Rules) -> Result<&mut bool, StackError> {
        if self.has_bombarded_ability(rules) {
            Ok(&mut self.abilities.bombarded)
        } else {
            Err(StackError::AbilityNotPresent { unit: self.unit })
        }
    }

    /// Write the bombarded-this-turn flag when this unit has a bombard attack.
    pub fn set_bombarded(&mut self, rules: &Rules, value: bool) -> Result<(), StackError> {
        *self.bombarded_mut(rules)? = value;
        Ok(())
    }

    // --- Behaviors spanning multiple abilities ---

    pub fn with_moved(mut self, rules: &Rules, moved: bool) -> Self {
        // Aircraft spend fuel instead of the moved flag.
        if !self.has_fuel_ability(rules) {
            self.moved = moved;
        }
        self
    }

    /// Decrement remaining fuel by `hops` for stacks with a fuel ability.
    pub fn spend_fuel(self, rules: &Rules, hops: u16) -> Result<Self, MovementError> {
        let fuel = self.fuel(rules).map_err(|_| MovementError::UnitMissingAbility(self.unit))?;
        if hops > fuel {
            return Err(MovementError::ExceedsFuel {
                unit: self.unit,
                need: hops,
                have: fuel,
            });
        }
        let mut stack = self;
        let _ = stack.set_fuel(rules, fuel - hops);
        Ok(stack)
    }

    /// Clear spent-movement flags (recurses into cargo). Also resets bombarded-this-turn.
    pub fn clear_moved(&mut self, rules: &Rules) {
        self.moved = false;
        let _ = self.set_bombarded(rules, false);
        if let Ok(cargo) = self.cargo_mut(rules) {
            cargo.clear_moved(rules);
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

    /// Split `count` units off this stack, leaving the rest in `self`. Errors
    /// `StackError::Insufficient` if `count >= self.count` -- splitting off the whole stack
    /// (or more) would leave nothing behind, which for a split counts as insufficient even when
    /// `count == self.count` exactly (that's a take, not a split); remove the whole stack
    /// through its container instead of splitting it.
    pub fn split(&mut self, count: u16) -> Result<Self, StackError> {
        if self.count <= count {
            return Err(StackError::Insufficient { have: self.count, need: count });
        }
        let split_off = self.with_count(count);
        self.count -= count;
        Ok(split_off)
    }

    /// Construct a fresh stack with ability defaults derived from `unit` (fuel seeded to its
    /// movement stat when applicable; everything else starts at its empty/false default).
    #[cfg(any(test, feature = "test-support"))]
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

    fn from_wire(rules: &Rules, stack: &openapi_gen::UnitStack) -> Result<UnitStack, ValidateError> {
        let power = PowerId::new(stack.power);
        rules.try_power(power)?;
        let unit_id = UnitId::new(stack.unit);
        let unit = rules.try_unit(unit_id)?;
        let wire = stack.abilities.as_ref();

        let cargo = match &wire.cargo {
            Some(cargo) => UnitStacks::from_wire(&rules, cargo.as_ref())?,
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

    fn to_wire(rules: &Rules, stack: &UnitStack) -> openapi_gen::UnitStack {
        openapi_gen::UnitStack {
            power: stack.power.get(),
            unit: stack.unit.get(),
            count: stack.count,
            moved: Some(stack.moved),
            abilities: Box::new(openapi_gen::AbilityState {
                cargo: stack.cargo(rules).ok().map(|cargo| Box::new(UnitStacks::to_wire(&rules, cargo))),
                fuel: stack.fuel(rules).ok().map(i64::from),
                sustain_damage: stack.sustain_damage(rules).ok(),
                bombarded: stack.bombarded(rules).ok(),
            }),
        }
    }
}

impl Add for &UnitStack {
    type Output = Result<UnitStack, StackError>;

    fn add(self, rhs: Self) -> Self::Output {
        // Cargo lives in one hull and can't shuffle between merged carriers, so a cargo-bearing
        // stack never merges -- even with an identical hold -- or the merged count>1 entry could
        // no longer say which physical hull holds what.
        if !self.same_identity(rhs) || !self.abilities.cargo.is_empty() || !rhs.abilities.cargo.is_empty() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::UnitAbilityTag;
    use crate::domain::catalog::test::{UNIT_BATTLESHIP, UNIT_CRUISER, UNIT_INFANTRY};
    use crate::domain::catalog::{PowerId, UnitId};
    use crate::domain::rules::test::red_land_sea;

    #[test]
    fn add_rejects_cargo_bearing_stacks_even_with_identical_holds() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(0).resolve(&rules);
        let transport = UnitId::new(2).resolve(&rules).clone();
        let infantry = UnitId::new(0).resolve(&rules).clone();
        let empty = UnitStack::with_cargo(&rules, red, transport.clone(), 1, UnitStacks::new());
        assert!((&empty + &empty).is_ok(), "two empty-hold transports still merge");

        let cargo = UnitStacks::single(UnitStack::new(red, infantry, 1));
        let loaded = UnitStack::with_cargo(&rules, red, transport, 1, cargo);
        assert_eq!((&loaded + &loaded), Err(StackError::Incompatible));
    }

    #[test]
    fn cargo_mut_rejects_a_stacked_carrier_group() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(0).resolve(&rules);
        let transport = UnitId::new(2).resolve(&rules).clone();

        let mut single = UnitStack::with_cargo(&rules, red, transport.clone(), 1, UnitStacks::new());
        assert!(single.cargo_mut(&rules).is_ok(), "a lone carrier can reach its own hold");
        assert!(single.cargo_mut_with_profile(&rules).is_ok());

        let mut grouped = UnitStack::new(red, transport, 2);
        let grouped_unit = grouped.unit;
        assert_eq!(grouped.cargo_mut(&rules), Err(StackError::StackedCarrierCargo { unit: grouped_unit }));
        assert_eq!(
            grouped.cargo_mut_with_profile(&rules).map(|_| ()),
            Err(StackError::StackedCarrierCargo { unit: grouped_unit })
        );
        // Reading (not mutating) a grouped carrier's hold is still fine -- only writing is ambiguous.
        assert!(grouped.cargo(&rules).is_ok());
    }

    #[test]
    fn split_peels_count_off_leaving_the_rest_behind() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(0).resolve(&rules);
        let infantry = UnitId::new(0).resolve(&rules);

        let mut stack = UnitStack::new(red, infantry.clone(), 5);
        let piece = stack.split(2).expect("5 > 2, splitting leaves 3 behind");
        assert_eq!(piece.count, 2);
        assert_eq!(stack.count, 3);

        // Splitting off everything that's left (or more) is rejected -- it would leave nothing
        // behind; remove the whole stack through its container instead.
        assert_eq!(stack.split(3), Err(StackError::Insufficient { have: 3, need: 3 }));
        assert_eq!(stack.split(4), Err(StackError::Insufficient { have: 3, need: 4 }));
        assert_eq!(stack.count, 3, "a rejected split must not mutate the stack");
    }

    #[test]
    fn spends_fuel_for_air_stacks_only() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(0).resolve(&rules);
        let fighter = UnitId::new(1).resolve(&rules);
        let infantry = UnitId::new(0).resolve(&rules);
        assert!(UnitStack::new(red, fighter.clone(), 1).has_fuel_ability(&rules));
        assert!(!UnitStack::new(red, infantry.clone(), 1).has_fuel_ability(&rules));
    }

    #[test]
    fn with_moved_is_noop_for_fuel_stacks() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(0).resolve(&rules);
        let fighter = UnitId::new(1).resolve(&rules);
        let stack = UnitStack::with_fuel(&rules, red, fighter.clone(), 1, 4);
        assert!(!stack.with_moved(&rules, true).moved);
    }

    #[test]
    fn sustain_damage_seeds_undamaged_for_battleship_only() {
        let game_config = red_land_sea().units([&UNIT_BATTLESHIP, &UNIT_CRUISER]).expect_build("battleship sustain");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let power = *PowerId::new(0).resolve(&rules);
        let battleship = UnitId::new(0).resolve(&rules);
        let cruiser = UnitId::new(1).resolve(&rules);
        assert!(battleship.has_ability(UnitAbilityTag::SustainDamage));
        assert!(!cruiser.has_ability(UnitAbilityTag::SustainDamage));
        assert_eq!(UnitStack::new(power, battleship.clone(), 1).sustain_damage(&rules), Ok(false));
        assert_eq!(
            UnitStack::new(power, cruiser.clone(), 1).sustain_damage(&rules),
            Err(StackError::AbilityNotPresent { unit: cruiser.id })
        );
    }

    #[test]
    fn bombarded_seeds_unfired_for_bombard_ships() {
        let game_config = red_land_sea().units([&UNIT_BATTLESHIP, &UNIT_CRUISER, &UNIT_INFANTRY]).expect_build("bombard seed");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let power = *PowerId::new(0).resolve(&rules);
        let battleship = UnitId::new(0).resolve(&rules);
        let cruiser = UnitId::new(1).resolve(&rules);
        let infantry = UnitId::new(2).resolve(&rules);
        assert_eq!(UnitStack::new(power, battleship.clone(), 1).bombarded(&rules), Ok(false));
        assert_eq!(UnitStack::new(power, cruiser.clone(), 1).bombarded(&rules), Ok(false));
        assert_eq!(
            UnitStack::new(power, infantry.clone(), 1).bombarded(&rules),
            Err(StackError::AbilityNotPresent { unit: infantry.id })
        );
    }
}
