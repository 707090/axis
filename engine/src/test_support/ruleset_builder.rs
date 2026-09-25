use std::collections::BTreeMap;

use crate::domain::api::loaded::LoadedRuleset;
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, TerritoryTrait, Unit, UnitStack};
use crate::domain::board::CanalSpec;
use crate::domain::catalog::AllianceId;
use crate::domain::ruleset::ValidateError;

use super::catalog::{UNIT_INFANTRY, alliances_axis, alliances_axis_allies, powers_red, powers_red_blue};
use super::ids::{BLUE, HOME_A, HOME_B, HOME_C, RED};
use super::units::catalog_unit;

/// Fluent builder for [`LoadedRuleset::from_parts`] used in tests.
#[derive(Clone, Debug, Default)]
pub struct RulesetBuilder {
    name: String,
    alliances: Vec<Alliance>,
    powers: Vec<Power>,
    units: Vec<Unit>,
    territories: Vec<Territory>,
    structures: Vec<Structure>,
    edges: Vec<(u16, u16)>,
    stacks: Vec<(u16, UnitStack)>,
    structure_setup: Vec<(u16, u16)>,
    canals: Vec<CanalSpec>,
    victory_cities_to_win: Option<BTreeMap<AllianceId, u16>>,
}

impl RulesetBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn build(self) -> Result<LoadedRuleset, Vec<ValidateError>> {
        let mut loaded = LoadedRuleset::from_parts(
            self.name,
            self.alliances,
            self.powers,
            self.units,
            self.territories,
            self.structures,
            self.edges,
            self.stacks,
            self.structure_setup,
        )?;
        let mut revalidate = false;
        if let Some(thresholds) = self.victory_cities_to_win {
            loaded.set_victory_cities_to_win(thresholds);
            revalidate = true;
        }
        if !self.canals.is_empty() {
            loaded.set_canals(self.canals);
            revalidate = true;
        }
        if revalidate {
            loaded.validate()?;
        }
        Ok(loaded)
    }

    pub fn expect_build(self, context: &str) -> LoadedRuleset {
        self.build().unwrap_or_else(|errors| panic!("{context}: {errors:?}"))
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn alliance(mut self, name: impl Into<String>) -> Self {
        self.alliances.push(Alliance::new(name));
        self
    }

    pub fn alliances(mut self, alliances: impl IntoIterator<Item = Alliance>) -> Self {
        self.alliances.extend(alliances);
        self
    }

    pub fn power(mut self, name: impl Into<String>, alliance: u16, ipc: u16) -> Self {
        self.powers.push(Power::new(name, alliance, ipc));
        self
    }

    pub fn powers(mut self, powers: impl IntoIterator<Item = Power>) -> Self {
        self.powers.extend(powers);
        self
    }

    pub fn unit(mut self, unit: impl IntoRulesetUnit) -> Self {
        self.units.push(unit.into_unit());
        self
    }

    pub fn with_unit(self, unit: impl IntoRulesetUnit) -> Self {
        self.unit(unit)
    }

    pub fn units(mut self, units: impl IntoIterator<Item = impl IntoRulesetUnit>) -> Self {
        self.units.extend(units.into_iter().map(IntoRulesetUnit::into_unit));
        self
    }

    pub fn clear_units(mut self) -> Self {
        self.units.clear();
        self
    }

    pub fn land(mut self, name: impl Into<String>, ipc: u16, owner: u16) -> Self {
        self.territories.push(Territory::land(name, ipc, owner));
        self
    }

    pub fn land_neutral(mut self, name: impl Into<String>, ipc: u16) -> Self {
        self.territories.push(Territory::land_neutral(name, ipc));
        self
    }

    pub fn sea(mut self, name: impl Into<String>) -> Self {
        self.territories.push(Territory::sea(name));
        self
    }

    /// Two adjacent land territories at [`HOME_A`] and [`HOME_B`].
    pub fn two_land_home_ab(mut self, home_a_owner: u16, home_b_owner: u16) -> Self {
        self.territories.push(Territory::land("Home A", 2, home_a_owner));
        self.territories.push(Territory::land("Home B", 2, home_b_owner));
        self
    }

    /// Red home, channel sea, blue home with ids 0/1/2.
    pub fn linear_land_sea_land(mut self) -> Self {
        self.territories.push(Territory::land("Red Home", 2, RED));
        self.territories.push(Territory::sea("Channel"));
        self.territories.push(Territory::land("Blue Home", 2, BLUE));
        self
    }

    pub fn structure(mut self, structure: Structure) -> Self {
        self.structures.push(structure);
        self
    }

    pub fn structure_at(mut self, territory: u16, structure_id: u16) -> Self {
        self.structure_setup.push((territory, structure_id));
        self
    }

    pub fn edge(mut self, a: u16, b: u16) -> Self {
        self.edges.push((a, b));
        self
    }

    pub fn edges(mut self, pairs: impl IntoIterator<Item = (u16, u16)>) -> Self {
        self.edges.extend(pairs);
        self
    }

    pub fn stack(mut self, territory: u16, stack: UnitStack) -> Self {
        self.stacks.push((territory, stack));
        self
    }

    pub fn stacks(mut self, entries: impl IntoIterator<Item = (u16, UnitStack)>) -> Self {
        self.stacks.extend(entries);
        self
    }

    pub fn clear_territories(mut self) -> Self {
        self.territories.clear();
        self.edges.clear();
        self
    }

    pub fn seas(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        for name in names {
            self.territories.push(Territory::sea(name));
        }
        self
    }

    pub fn canal(mut self, name: impl Into<String>, endpoints: (u16, u16), controllers: impl IntoIterator<Item = u16>) -> Self {
        self.canals.push(CanalSpec::new(name, endpoints.0, endpoints.1, controllers));
        self
    }

    pub fn victory_cities_to_win(mut self, thresholds: impl IntoIterator<Item = (u16, u16)>) -> Self {
        self.victory_cities_to_win = Some(thresholds.into_iter().map(|(alliance, n)| (AllianceId::new(alliance), n)).collect());
        self
    }

    pub fn land_with_trait(mut self, name: impl Into<String>, ipc: u16, owner: u16, trait_: TerritoryTrait) -> Self {
        self.territories.push(Territory::land(name, ipc, owner).with_trait(trait_));
        self
    }
}

/// Axis vs Allies on two adjacent land territories; catalog includes infantry.
pub fn red_blue() -> RulesetBuilder {
    RulesetBuilder::new("red-blue")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .two_land_home_ab(RED, BLUE)
        .edge(HOME_A, HOME_B)
        .unit(&UNIT_INFANTRY)
}

/// Single-axis power with red home land and adjacent sea (territory ids 0/1).
pub fn red_land_sea() -> RulesetBuilder {
    RulesetBuilder::new("red-land-sea").alliances(alliances_axis()).powers(powers_red()).land("Red Home", 2, RED).sea("Channel").edge(HOME_A, 1)
}

/// Single-axis power on two adjacent red land territories; catalog includes infantry.
pub fn red_solo() -> RulesetBuilder {
    RulesetBuilder::new("red-solo").alliances(alliances_axis()).powers(powers_red()).two_land_home_ab(RED, RED).edge(HOME_A, HOME_B).unit(&UNIT_INFANTRY)
}

/// Axis vs Allies with red home, channel, and blue home (territory ids 0/1/2).
pub fn red_blue_channel() -> RulesetBuilder {
    RulesetBuilder::new("red-blue-channel")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .linear_land_sea_land()
        .edges([(HOME_A, 1), (1, HOME_C)])
}

/// Accepts a catalog [`Unit`] or a catalog unit id (e.g. [`super::ids::DESTROYER`]).
pub trait IntoRulesetUnit {
    fn into_unit(self) -> Unit;
}

impl IntoRulesetUnit for Unit {
    fn into_unit(self) -> Unit {
        self
    }
}

impl IntoRulesetUnit for &Unit {
    fn into_unit(self) -> Unit {
        self.clone()
    }
}

impl IntoRulesetUnit for &std::sync::LazyLock<Unit> {
    fn into_unit(self) -> Unit {
        (**self).clone()
    }
}

impl IntoRulesetUnit for u16 {
    fn into_unit(self) -> Unit {
        catalog_unit(self)
    }
}
