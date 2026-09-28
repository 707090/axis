use std::collections::BTreeMap;

use crate::domain::api::game_config::EngineGameConfig;
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, TerritoryTrait, Unit, UnitStack};
use crate::domain::board::CanalSpec;
use crate::domain::catalog::catalogs::test::{NamedUnit, UNIT_INFANTRY, alliances_axis, alliances_axis_allies, catalog_unit, powers_red, powers_red_blue};
use crate::domain::catalog::ids::test::{BLUE, HOME_A, HOME_B, HOME_C, RED};
use crate::domain::catalog::{AllianceId, CatalogStrings};
use crate::domain::ruleset::ValidateError;

/// Fluent builder for [`EngineGameConfig::from_parts`] used in tests.
#[derive(Clone, Debug, Default)]
pub struct GameConfigBuilder {
    name: String,
    alliances: Vec<Alliance>,
    alliance_names: Vec<String>,
    powers: Vec<Power>,
    power_names: Vec<String>,
    units: Vec<Unit>,
    unit_names: Vec<String>,
    territories: Vec<Territory>,
    territory_names: Vec<String>,
    structures: Vec<Structure>,
    structure_names: Vec<String>,
    edges: Vec<(u16, u16)>,
    stacks: Vec<(u16, UnitStack)>,
    structure_setup: Vec<(u16, u16)>,
    canals: Vec<CanalSpec>,
    victory_cities_to_win: Option<BTreeMap<AllianceId, u16>>,
}

impl GameConfigBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn build(self) -> Result<EngineGameConfig, Vec<ValidateError>> {
        Ok(self.build_with_strings()?.0)
    }

    /// Build engine config plus the display-name pack collected from fluent name args.
    pub fn build_with_strings(self) -> Result<(EngineGameConfig, CatalogStrings), Vec<ValidateError>> {
        let mut game_config = EngineGameConfig::from_parts(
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
        let mut strings = CatalogStrings::default();
        for (id, name) in self.alliance_names.into_iter().enumerate() {
            strings.insert_alliance(id as u16, name);
        }
        for (id, name) in self.power_names.into_iter().enumerate() {
            strings.insert_power(id as u16, name);
        }
        for (id, name) in self.unit_names.into_iter().enumerate() {
            strings.insert_unit(id as u16, name);
        }
        for (id, name) in self.territory_names.into_iter().enumerate() {
            strings.insert_territory(id as u16, name);
        }
        for (id, name) in self.structure_names.into_iter().enumerate() {
            strings.insert_structure(id as u16, name);
        }
        let mut revalidate = false;
        if let Some(thresholds) = self.victory_cities_to_win {
            game_config.set_victory_cities_to_win(thresholds);
            revalidate = true;
        }
        if !self.canals.is_empty() {
            game_config.set_canals(self.canals);
            revalidate = true;
        }
        if revalidate {
            game_config.validate()?;
        }
        if let Err(errors) = strings.validate_against(&game_config.catalogs) {
            return Err(errors);
        }
        Ok((game_config, strings))
    }

    pub fn expect_build(self, context: &str) -> EngineGameConfig {
        self.build().unwrap_or_else(|errors| panic!("{context}: {errors:?}"))
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn alliance(mut self, name: impl Into<String>) -> Self {
        self.alliances.push(Alliance::new());
        self.alliance_names.push(name.into());
        self
    }

    pub fn alliances(mut self, alliances: impl IntoIterator<Item = Alliance>) -> Self {
        for alliance in alliances {
            let id = self.alliances.len() as u16;
            let name = match id {
                0 => "Axis".to_string(),
                1 => "Allies".to_string(),
                other => format!("alliance {other}"),
            };
            self.alliance_names.push(name);
            self.alliances.push(alliance);
        }
        self
    }

    pub fn power(mut self, name: impl Into<String>, alliance: u16, ipc: u16) -> Self {
        self.powers.push(Power::new(alliance, ipc));
        self.power_names.push(name.into());
        self
    }

    pub fn powers(mut self, powers: impl IntoIterator<Item = Power>) -> Self {
        for power in powers {
            let id = self.powers.len() as u16;
            let name = match id {
                0 => "Red".to_string(),
                1 => "Blue".to_string(),
                other => format!("power {other}"),
            };
            self.power_names.push(name);
            self.powers.push(power);
        }
        self
    }

    pub fn unit(mut self, unit: impl IntoRulesetUnit) -> Self {
        let (name, unit) = unit.into_named_unit();
        self.unit_names.push(name);
        self.units.push(unit);
        self
    }

    pub fn with_unit(self, unit: impl IntoRulesetUnit) -> Self {
        self.unit(unit)
    }

    pub fn units(mut self, units: impl IntoIterator<Item = impl IntoRulesetUnit>) -> Self {
        for unit in units {
            let (name, unit) = unit.into_named_unit();
            self.unit_names.push(name);
            self.units.push(unit);
        }
        self
    }

    pub fn clear_units(mut self) -> Self {
        self.units.clear();
        self.unit_names.clear();
        self
    }

    pub fn land(mut self, name: impl Into<String>, ipc: u16, owner: u16) -> Self {
        self.territories.push(Territory::land(ipc, owner));
        self.territory_names.push(name.into());
        self
    }

    pub fn land_neutral(mut self, name: impl Into<String>, ipc: u16) -> Self {
        self.territories.push(Territory::land_neutral(ipc));
        self.territory_names.push(name.into());
        self
    }

    pub fn sea(mut self, name: impl Into<String>) -> Self {
        self.territories.push(Territory::sea());
        self.territory_names.push(name.into());
        self
    }

    /// Two adjacent land territories at [`HOME_A`] and [`HOME_B`].
    pub fn two_land_home_ab(mut self, home_a_owner: u16, home_b_owner: u16) -> Self {
        self.territories.push(Territory::land(2, home_a_owner));
        self.territory_names.push("Home A".into());
        self.territories.push(Territory::land(2, home_b_owner));
        self.territory_names.push("Home B".into());
        self
    }

    /// Red home, channel sea, blue home with ids 0/1/2.
    pub fn linear_land_sea_land(mut self) -> Self {
        self.territories.push(Territory::land(2, RED));
        self.territory_names.push("Red Home".into());
        self.territories.push(Territory::sea());
        self.territory_names.push("Channel".into());
        self.territories.push(Territory::land(2, BLUE));
        self.territory_names.push("Blue Home".into());
        self
    }

    pub fn structure(mut self, name: impl Into<String>, structure: Structure) -> Self {
        self.structure_names.push(name.into());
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
        self.territory_names.clear();
        self.edges.clear();
        self
    }

    pub fn seas(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        for name in names {
            self.territories.push(Territory::sea());
            self.territory_names.push(name.into());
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
        self.territories.push(Territory::land(ipc, owner).with_trait(trait_));
        self.territory_names.push(name.into());
        self
    }
}

/// Axis vs Allies on two adjacent land territories; catalog includes infantry.
pub fn red_blue() -> GameConfigBuilder {
    GameConfigBuilder::new("red-blue")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .two_land_home_ab(RED, BLUE)
        .edge(HOME_A, HOME_B)
        .unit(&UNIT_INFANTRY)
}

/// Single-axis power with red home land and adjacent sea (territory ids 0/1).
pub fn red_land_sea() -> GameConfigBuilder {
    GameConfigBuilder::new("red-land-sea").alliances(alliances_axis()).powers(powers_red()).land("Red Home", 2, RED).sea("Channel").edge(HOME_A, 1)
}

/// Single-axis power on two adjacent red land territories; catalog includes infantry.
pub fn red_solo() -> GameConfigBuilder {
    GameConfigBuilder::new("red-solo").alliances(alliances_axis()).powers(powers_red()).two_land_home_ab(RED, RED).edge(HOME_A, HOME_B).unit(&UNIT_INFANTRY)
}

/// Axis vs Allies with red home, channel, and blue home (territory ids 0/1/2).
pub fn red_blue_channel() -> GameConfigBuilder {
    GameConfigBuilder::new("red-blue-channel")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .linear_land_sea_land()
        .edges([(HOME_A, 1), (1, HOME_C)])
}

/// Accepts a catalog [`Unit`] or a catalog unit id (e.g. [`crate::domain::catalog::ids::test::DESTROYER`]).
pub trait IntoRulesetUnit {
    fn into_named_unit(self) -> (String, Unit);
}

impl IntoRulesetUnit for Unit {
    fn into_named_unit(self) -> (String, Unit) {
        ("unit".into(), self)
    }
}

impl IntoRulesetUnit for (String, Unit) {
    fn into_named_unit(self) -> (String, Unit) {
        self
    }
}

impl IntoRulesetUnit for (&str, Unit) {
    fn into_named_unit(self) -> (String, Unit) {
        (self.0.to_string(), self.1)
    }
}

impl IntoRulesetUnit for (&str, &Unit) {
    fn into_named_unit(self) -> (String, Unit) {
        (self.0.to_string(), self.1.clone())
    }
}

impl IntoRulesetUnit for &std::sync::LazyLock<NamedUnit> {
    fn into_named_unit(self) -> (String, Unit) {
        ((**self).name.to_string(), (**self).unit.clone())
    }
}

impl IntoRulesetUnit for &NamedUnit {
    fn into_named_unit(self) -> (String, Unit) {
        (self.name.to_string(), self.unit.clone())
    }
}

impl IntoRulesetUnit for u16 {
    fn into_named_unit(self) -> (String, Unit) {
        let named = catalog_unit(self);
        (named.name.to_string(), named.unit.clone())
    }
}
