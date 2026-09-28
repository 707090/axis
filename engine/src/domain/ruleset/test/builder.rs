use std::collections::BTreeMap;

use crate::domain::api::game_config::EngineGameConfig;
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, TerritoryTrait, Unit, UnitStack};
use crate::domain::board::CanalSpec;
use crate::domain::catalog::catalogs::test::{NamedUnit, UNIT_INFANTRY, alliances_axis, alliances_axis_allies, catalog_unit, powers_red, powers_red_blue};
use crate::domain::catalog::ids::test::{BLUE, HOME_A, HOME_B, HOME_C, RED};
use crate::domain::catalog::{AllianceId, CatalogStrings, PowerId};
use crate::domain::ruleset::ValidateError;

/// Fluent builder for [`EngineGameConfig`] used in tests.
#[derive(Clone, Debug, Default)]
pub struct GameConfigBuilder {
    name: String,
    alliances: BTreeMap<AllianceId, Alliance>,
    alliance_names: BTreeMap<AllianceId, String>,
    powers: BTreeMap<PowerId, Power>,
    power_names: BTreeMap<PowerId, String>,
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
        use crate::domain::api::convert::wire_stack_count;
        use crate::domain::api::openapi_gen::StructurePlacement;
        use crate::domain::catalog::{Catalogs, StructureId, TerritoryId, UnitId};

        let catalogs = Catalogs::from_maps(
            self.alliances,
            self.powers,
            self.units.into_iter().enumerate().map(|(i, v)| (UnitId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v)).collect(),
            self.territories.into_iter().enumerate().map(|(i, v)| (TerritoryId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v)).collect(),
            self.structures.into_iter().enumerate().map(|(i, v)| (StructureId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v)).collect(),
        )?;
        let edges: Vec<(TerritoryId, TerritoryId)> = self.edges.into_iter().map(|(a, b)| (TerritoryId::new(a), TerritoryId::new(b))).collect();

        let mut unit_setup: BTreeMap<TerritoryId, crate::domain::api::openapi_gen::UnitStacks> = BTreeMap::new();
        for (territory, stack) in self.stacks {
            if wire_stack_count(&stack) > 0 {
                unit_setup.entry(TerritoryId::new(territory)).or_default().push(Box::new(stack));
            }
        }

        let structure_setup =
            self.structure_setup.into_iter().map(|(territory, structure)| (TerritoryId::new(territory), StructurePlacement { structure, damage: 0 })).collect();

        let victory_cities_to_win = self.victory_cities_to_win.unwrap_or_else(|| catalogs.alliances.keys().map(|&alliance| (alliance, u16::MAX)).collect());

        let mut strings = CatalogStrings::default();
        for (id, name) in self.alliance_names {
            strings.insert_alliance(id.get(), name);
        }
        for (id, name) in self.power_names {
            strings.insert_power(id.get(), name);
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

        let game_config = EngineGameConfig {
            catalogs,
            strings,
            name: self.name,
            unit_setup,
            structure_setup,
            victory_cities_to_win,
            edges,
            canals: self.canals,
        };
        game_config.validate()?;
        Ok(game_config)
    }

    pub fn expect_build(self, context: &str) -> EngineGameConfig {
        self.build().unwrap_or_else(|errors| panic!("{context}: {errors:?}"))
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn alliance(mut self, name: impl Into<String>) -> Self {
        let id = AllianceId::from_index(self.alliances.len());
        self.alliances.insert(id, Alliance::new());
        self.alliance_names.insert(id, name.into());
        self
    }

    pub fn alliances(mut self, alliances: BTreeMap<AllianceId, Alliance>) -> Self {
        for &id in alliances.keys() {
            self.alliance_names.entry(id).or_insert_with(|| match id.get() {
                0 => "Axis".to_string(),
                1 => "Allies".to_string(),
                other => format!("alliance {other}"),
            });
        }
        self.alliances.extend(alliances);
        self
    }

    pub fn power(mut self, name: impl Into<String>, alliance: u16, ipc: u16) -> Self {
        let id = PowerId::from_index(self.powers.len());
        self.powers.insert(id, Power::new(alliance, ipc));
        self.power_names.insert(id, name.into());
        self
    }

    pub fn powers(mut self, powers: BTreeMap<PowerId, Power>) -> Self {
        for &id in powers.keys() {
            self.power_names.entry(id).or_insert_with(|| match id.get() {
                0 => "Red".to_string(),
                1 => "Blue".to_string(),
                other => format!("power {other}"),
            });
        }
        self.powers.extend(powers);
        self
    }

    pub fn unit(mut self, unit: impl IntoRulesetUnit) -> Self {
        let (name, unit) = unit.into_named_unit();
        let name = if self.unit_names.iter().any(|existing| existing == &name) {
            format!("U{}", self.units.len())
        } else {
            name
        };
        self.unit_names.push(name);
        self.units.push(unit);
        self
    }

    pub fn with_unit(self, unit: impl IntoRulesetUnit) -> Self {
        self.unit(unit)
    }

    pub fn units(mut self, units: impl IntoIterator<Item = impl IntoRulesetUnit>) -> Self {
        for unit in units {
            self = self.unit(unit);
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

    /// Append territories with placeholder display names (`T0`, `T1`, …).
    pub fn catalog_territories(mut self, territories: impl IntoIterator<Item = Territory>) -> Self {
        for territory in territories {
            let id = self.territories.len();
            self.territory_names.push(format!("T{id}"));
            self.territories.push(territory);
        }
        self
    }

    /// Append structures with placeholder display names (`S0`, `S1`, …).
    pub fn catalog_structures(mut self, structures: impl IntoIterator<Item = Structure>) -> Self {
        for structure in structures {
            let id = self.structures.len();
            self.structure_names.push(format!("S{id}"));
            self.structures.push(structure);
        }
        self
    }

    pub fn structure_placements(mut self, placements: impl IntoIterator<Item = (u16, u16)>) -> Self {
        self.structure_setup.extend(placements);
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
