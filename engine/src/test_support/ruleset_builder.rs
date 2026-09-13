use crate::domain::api::loaded::LoadedRuleset;
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, Unit, UnitStack};
use crate::domain::board::CanalSpec;
use crate::domain::ruleset::ValidateError;

use super::ids::{ALLIES, AXIS, BLUE, HOME_A, HOME_B, HOME_C, RED};
use super::units::{catalog_unit, infantry_unit};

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
        if !self.canals.is_empty() {
            loaded.set_canals(self.canals);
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

    pub fn alliances_axis_allies(mut self) -> Self {
        self.alliances.push(Alliance::new("Axis"));
        self.alliances.push(Alliance::new("Allies"));
        self
    }

    pub fn alliances_axis_only(mut self) -> Self {
        self.alliances.push(Alliance::new("Axis"));
        self
    }

    pub fn power(mut self, name: impl Into<String>, alliance: u16, ipc: u16) -> Self {
        self.powers.push(Power::new(name, alliance, ipc));
        self
    }

    pub fn powers_red_blue(mut self) -> Self {
        self.powers.push(Power::new("Red", AXIS, 20));
        self.powers.push(Power::new("Blue", ALLIES, 20));
        self
    }

    pub fn power_red_only(mut self) -> Self {
        self.powers.push(Power::new("Red", AXIS, 20));
        self
    }

    pub fn unit(mut self, unit: impl IntoRulesetUnit) -> Self {
        self.units.push(unit.into_unit());
        self
    }

    pub fn with_unit(self, unit: impl IntoRulesetUnit) -> Self {
        self.unit(unit)
    }

    pub fn units(mut self, units: impl IntoIterator<Item = Unit>) -> Self {
        self.units.extend(units);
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
}

/// Axis vs Allies on two adjacent land territories; catalog includes infantry.
pub fn red_blue() -> RulesetBuilder {
    RulesetBuilder::new("red-blue").alliances_axis_allies().powers_red_blue().two_land_home_ab(RED, BLUE).edge(HOME_A, HOME_B).unit(infantry_unit())
}

/// Single-axis power with red home land and adjacent sea (territory ids 0/1).
pub fn red_land_sea() -> RulesetBuilder {
    RulesetBuilder::new("red-land-sea").alliances_axis_only().power_red_only().land("Red Home", 2, RED).sea("Channel").edge(HOME_A, 1)
}

/// Single-axis power on two adjacent red land territories; catalog includes infantry.
pub fn red_solo() -> RulesetBuilder {
    RulesetBuilder::new("red-solo").alliances_axis_only().power_red_only().two_land_home_ab(RED, RED).edge(HOME_A, HOME_B).unit(infantry_unit())
}

/// Axis vs Allies with red home, channel, and blue home (territory ids 0/1/2).
pub fn red_blue_channel() -> RulesetBuilder {
    RulesetBuilder::new("red-blue-channel").alliances_axis_allies().powers_red_blue().linear_land_sea_land().edges([(HOME_A, 1), (1, HOME_C)])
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

impl IntoRulesetUnit for u16 {
    fn into_unit(self) -> Unit {
        catalog_unit(self)
    }
}
