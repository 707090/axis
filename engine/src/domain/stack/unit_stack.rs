use std::ops::{Add, Sub};

use super::error::StackError;
use super::unit_stacks::UnitStacks;
use crate::action::MovementError;
use crate::domain::api::openapi_gen::{self, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId, UnitDef, UnitId};
use crate::domain::ruleset::ValidateError;

/// Runtime state for catalog abilities that carry per-stack data.
///
/// Prefer this struct over `BTreeMap<StatefulAbilityKind, _>` while the set of
/// stateful abilities stays small (Cargo, Fuel, SustainDamage, …). Each `Option`
/// field is one discriminant slot — at most one runtime entry per kind. Switch
/// to a map when many heterogeneous payloads make new fields unwieldy.
///
/// Marker abilities (`FirstStrike`, etc.) stay on [`UnitDef::abilities`] only,
/// except [`Self::sustain_damage`] which pairs the `SustainDamage` marker with
/// a per-stack damaged bool, and [`Self::bombarded`] which pairs `Bombard` with
/// a per-stack already-fired bool.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AbilityState<'a> {
    /// Present when the unit has the Cargo catalog ability. An empty hold is
    /// `Some` with no stacks, not `None`.
    pub cargo: Option<UnitStacks<'a>>,
    pub fuel: Option<u16>,
    /// Present when the unit has [`UnitAbilityTag::SustainDamage`].
    /// `false` = undamaged; `true` = damaged.
    pub sustain_damage: Option<bool>,
    /// Present when the unit has catalog `Bombard`.
    /// `false` = has not bombarded this turn; `true` = already bombarded.
    pub bombarded: Option<bool>,
}

impl<'a> AbilityState<'a> {
    pub fn for_unit(unit: UnitDef<'a>) -> Self {
        let mut abilities = Self::default();
        if unit.cargo_profile().is_some() {
            abilities.cargo = Some(UnitStacks::new());
        }
        if unit.domain == UnitDomain::Air {
            abilities.fuel = Some(unit.stats.movement);
        }
        if unit.has_ability(UnitAbilityTag::SustainDamage) {
            abilities.sustain_damage = Some(false);
        }
        if unit.bombard_attack().is_some() {
            abilities.bombarded = Some(false);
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

#[cfg(any(test, feature = "test-support"))]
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
}

impl<'a> UnitStack<'a> {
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

    /// Clear spent-movement flags (recurses into cargo). Also resets [`AbilityState::bombarded`].
    pub fn clear_moved(&mut self) {
        self.moved = false;
        if self.abilities.bombarded.is_some() {
            self.abilities.bombarded = Some(false);
        }
        if let Some(cargo) = &mut self.abilities.cargo {
            cargo.clear_moved();
        }
    }

    /// Hits one ship in this stack can still absorb (undamaged sustain = 2).
    pub fn absorb_capacity(&self) -> u16 {
        match self.abilities.sustain_damage {
            Some(false) => 2,
            _ => 1,
        }
    }

    /// Clone with [`AbilityState::sustain_damage`] set (for damage/destroy intents).
    pub fn with_sustain_damage(&self, damaged: bool) -> Self {
        let mut stack = self.clone();
        stack.abilities.sustain_damage = Some(damaged);
        stack
    }

    /// Casualty intent that damages an undamaged sustain unit (1 hit).
    pub fn is_sustain_damage_intent(&self) -> bool {
        self.abilities.sustain_damage == Some(false)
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

impl<'a> CatalogResolved<'a> for UnitStack<'a> {
    type Input = openapi_gen::UnitStack;
    type Output = UnitStack<'a>;

    fn from_wire(catalogs: &'a Catalogs, stack: &openapi_gen::UnitStack) -> Result<UnitStack<'a>, ValidateError> {
        let power = PowerDef::from_wire(&catalogs, &(PowerId::new(stack.power)))?;
        let unit = UnitDef::from_wire(&catalogs, &(UnitId::new(stack.unit)))?;
        let expected = AbilityState::for_unit(unit);
        let wire = stack.abilities.as_ref();

        if wire.cargo.is_some() && expected.cargo.is_none() {
            return Err(ValidateError::UnexpectedStackAbility {
                unit: unit.id,
                ability: "cargo",
            });
        }
        if wire.fuel.is_some() && expected.fuel.is_none() {
            return Err(ValidateError::UnexpectedStackAbility {
                unit: unit.id,
                ability: "fuel",
            });
        }
        if wire.sustain_damage.is_some() && expected.sustain_damage.is_none() {
            return Err(ValidateError::UnexpectedStackAbility {
                unit: unit.id,
                ability: "sustain_damage",
            });
        }
        if wire.bombarded.is_some() && expected.bombarded.is_none() {
            return Err(ValidateError::UnexpectedStackAbility {
                unit: unit.id,
                ability: "bombarded",
            });
        }

        let cargo = if let Some(cargo) = &wire.cargo {
            Some(UnitStacks::from_wire(&catalogs, cargo.as_ref())?)
        } else if expected.cargo.is_some() {
            Some(UnitStacks::new())
        } else {
            None
        };

        let fuel = if let Some(fuel) = wire.fuel {
            Some(u16::try_from(fuel).map_err(|_| ValidateError::ValueOutOfRange {
                field: "abilities.fuel",
                value: u16::MAX,
            })?)
        } else {
            expected.fuel
        };

        let sustain_damage = wire.sustain_damage.or(expected.sustain_damage);
        let bombarded = wire.bombarded.or(expected.bombarded);

        Ok(UnitStack {
            power,
            unit,
            count: stack.count,
            moved: stack.moved.unwrap_or(false),
            abilities: AbilityState {
                cargo,
                fuel,
                sustain_damage,
                bombarded,
            },
        })
    }

    fn to_wire(catalogs: &Catalogs, stack: &UnitStack<'_>) -> openapi_gen::UnitStack {
        openapi_gen::UnitStack {
            power: stack.power.id.get(),
            unit: stack.unit.id.get(),
            count: stack.count,
            moved: Some(stack.moved),
            abilities: Box::new(openapi_gen::AbilityState {
                cargo: if let Some(cargo) = &stack.abilities.cargo {
                    Some(Box::new(UnitStacks::to_wire(&catalogs, cargo)))
                } else if stack.unit.cargo_profile().is_some() {
                    Some(Box::new(openapi_gen::UnitStacks::new()))
                } else {
                    None
                },
                fuel: stack.abilities.fuel.map(i64::from),
                sustain_damage: stack.abilities.sustain_damage,
                bombarded: stack.abilities.bombarded,
            }),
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
    use crate::domain::api::loaded::EngineGameConfig;
    use crate::domain::api::openapi_gen::UnitAbilityTag;
    use crate::domain::catalog::{PowerId, UnitId};

    #[test]
    fn spends_fuel_for_air_stacks_only() {
        let loaded = EngineGameConfig::example_tiny();
        let red = PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(0)));
        let fighter = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(1)));
        let infantry = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(0)));
        assert!(UnitStack::new(red, fighter, 1).spends_fuel());
        assert!(!UnitStack::new(red, infantry, 1).spends_fuel());
    }

    #[test]
    fn with_moved_is_noop_for_fuel_stacks() {
        let loaded = EngineGameConfig::example_tiny();
        let red = PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(0)));
        let fighter = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(1)));
        let stack = UnitStack::with_fuel(red, fighter, 1, 4);
        assert!(!stack.with_moved(true).moved);
    }

    #[test]
    fn sustain_damage_seeds_undamaged_for_battleship_only() {
        let loaded = EngineGameConfig::from_json_with_strings(
            include_str!("../../../../config/components/1942/base.json"),
            include_str!("../../../../config/strings/aa_1942.en.json"),
        )
        .expect("aa_1942");
        let power = PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(0)));
        let battleship = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(10)));
        let cruiser = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(8)));
        assert_eq!(UnitStack::new(power, battleship, 1).abilities.sustain_damage, Some(false));
        assert!(battleship.has_ability(UnitAbilityTag::SustainDamage));
        assert_eq!(UnitStack::new(power, cruiser, 1).abilities.sustain_damage, None);
        assert!(!cruiser.has_ability(UnitAbilityTag::SustainDamage));
    }

    #[test]
    fn bombarded_seeds_unfired_for_bombard_ships() {
        let loaded = EngineGameConfig::from_json_with_strings(
            include_str!("../../../../config/components/1942/base.json"),
            include_str!("../../../../config/strings/aa_1942.en.json"),
        )
        .expect("aa_1942");
        let power = PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(0)));
        let battleship = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(10)));
        let cruiser = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(8)));
        let infantry = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(0)));
        assert_eq!(UnitStack::new(power, battleship, 1).abilities.bombarded, Some(false));
        assert_eq!(UnitStack::new(power, cruiser, 1).abilities.bombarded, Some(false));
        assert_eq!(UnitStack::new(power, infantry, 1).abilities.bombarded, None);
    }
}
