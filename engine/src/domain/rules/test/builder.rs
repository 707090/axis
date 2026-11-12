use std::collections::BTreeMap;

use crate::domain::api::game_config::test::assemble_game_config;
use crate::domain::api::openapi_gen::{self, Alliance, GameConfig, Power, Structure, Territory, TerritoryTrait, Unit, UnitStack};
use crate::domain::board::CanalSpec;
use crate::domain::catalog::test::{
    BLUE, HOME_A, HOME_B, HOME_C, RED, UNIT_INFANTRY, alliances_axis, alliances_axis_allies, catalog_unit, powers_red, powers_red_blue,
};
use crate::domain::catalog::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};
use crate::domain::rules::{Rules, ValidateError, Victory};

/// Fluent builder for a validated [`GameConfig`] used in tests.
#[derive(Clone, Debug, Default)]
pub struct GameConfigBuilder {
    name: String,
    alliances: BTreeMap<AllianceId, Alliance>,
    powers: BTreeMap<PowerId, Power>,
    units: Vec<Unit>,
    territories: Vec<Territory>,
    structures: Vec<Structure>,
    edges: Vec<(TerritoryId, TerritoryId)>,
    stacks: Vec<(TerritoryId, UnitStack)>,
    structure_setup: Vec<(TerritoryId, StructureId)>,
    canals: Vec<CanalSpec>,
    /// Per-alliance `control.at_least` over VictoryCity territories (built at `build`).
    victory_cities_to_win: Option<BTreeMap<AllianceId, u16>>,
    /// Explicit wire victory; wins over [`Self::victory_cities_to_win`] when set.
    victory: Option<openapi_gen::Victory>,
}

impl GameConfigBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn build(self) -> Result<GameConfig, Vec<ValidateError>> {
        use crate::domain::api::convert::wire_stack_count;
        use crate::domain::api::openapi_gen::StructurePlacement;

        let units: BTreeMap<_, _> =
            self.units.into_iter().enumerate().map(|(i, v)| (UnitId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v)).collect();
        let territories: BTreeMap<_, _> =
            self.territories.into_iter().enumerate().map(|(i, v)| (TerritoryId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v)).collect();
        let structures: BTreeMap<_, _> =
            self.structures.into_iter().enumerate().map(|(i, v)| (StructureId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v)).collect();
        // Stub tech catalog entries referenced by unit ability `requires_tech` gates so
        // fixtures that carry UnitStatAdjustment (etc.) validate without a separate .tech() call.
        let techs: BTreeMap<TechId, openapi_gen::Tech> = units
            .values()
            .flat_map(|unit| unit.abilities.iter().filter_map(|ability| ability.requires_tech.map(TechId::new)))
            .map(|id| (id, openapi_gen::Tech {}))
            .collect();

        let rules = Rules::from_maps(
            &self.alliances,
            &self.powers,
            &units,
            &territories,
            &structures,
            &techs,
            [] as [(TerritoryId, TerritoryId); 0],
            &[],
            crate::domain::rules::Victory::default(),
            None,
        )?;
        let edges = self.edges;

        let mut unit_setup: BTreeMap<TerritoryId, crate::domain::api::openapi_gen::UnitStacks> = BTreeMap::new();
        for (territory, stack) in self.stacks {
            if wire_stack_count(&stack) > 0 {
                unit_setup.entry(territory).or_default().push(Box::new(stack));
            }
        }

        let structure_setup = self
            .structure_setup
            .into_iter()
            .map(|(territory, structure)| {
                (
                    territory,
                    StructurePlacement {
                        structure: structure.0,
                        damage: 0,
                    },
                )
            })
            .collect();

        let victory = if let Some(victory) = self.victory {
            victory
        } else {
            let control_ids: Vec<TerritoryId> = if self.victory_cities_to_win.is_some() {
                let vc_ids: Vec<TerritoryId> =
                    territories.iter().filter(|(_, territory)| territory.has_trait(TerritoryTrait::VictoryCity)).map(|(&id, _)| id).collect();
                if vc_ids.is_empty() { territories.keys().copied().collect() } else { vc_ids }
            } else {
                // Default: any board territory id (or `[0]` if empty) with an unsatisfiable
                // threshold so tests do not end the game on wrap.
                if territories.is_empty() {
                    vec![TerritoryId::new(0)]
                } else {
                    territories.keys().copied().collect()
                }
            };
            let thresholds = self.victory_cities_to_win.unwrap_or_else(|| rules.alliances.keys().map(|&alliance| (alliance, u16::MAX)).collect());
            if control_ids.is_empty() {
                Victory::default().into()
            } else {
                Victory::control_thresholds(&control_ids, &thresholds)
            }
        };

        let mut game_config = assemble_game_config(&rules, self.name, edges, &self.canals, &unit_setup, &structure_setup, &victory);
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        let mut stub = crate::domain::catalog::CatalogStrings::default();
        for &id in rules.alliances.keys() {
            stub.insert_alliance(id, format!("alliance-{}", id.0));
        }
        for &id in rules.powers.keys() {
            stub.insert_power(id, format!("power-{}", id.0));
        }
        for &id in rules.units.keys() {
            stub.insert_unit(id, format!("unit-{}", id.0));
        }
        for &id in rules.board.territories.keys() {
            stub.insert_territory(id, format!("territory-{}", id.0));
        }
        for &id in rules.structures.keys() {
            stub.insert_structure(id, format!("structure-{}", id.0));
        }
        for &id in rules.techs.keys() {
            stub.insert_tech(id, format!("tech-{}", id.0));
        }
        game_config.strings = Some(crate::domain::api::openapi_gen::GameConfigStrings {
            additional_properties: std::collections::BTreeMap::from([("en".to_string(), stub)]),
        });
        game_config.validate()?;
        let _ = game_config.try_rules()?;
        Ok(game_config)
    }

    pub fn expect_build(self, context: &str) -> GameConfig {
        self.build().unwrap_or_else(|errors| panic!("{context}: {errors:?}"))
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn alliance(mut self) -> Self {
        let id = AllianceId::from_index(self.alliances.len());
        self.alliances.insert(id, Alliance::new());
        self
    }

    pub fn alliances(mut self, alliances: BTreeMap<AllianceId, Alliance>) -> Self {
        self.alliances.extend(alliances);
        self
    }

    pub fn power(mut self, alliance: impl Into<AllianceId>, ipc: u16) -> Self {
        let id = PowerId::from_index(self.powers.len());
        self.powers.insert(id, Power::new(alliance, ipc));
        self
    }

    pub fn powers(mut self, powers: BTreeMap<PowerId, Power>) -> Self {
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
        for unit in units {
            self.units.push(unit.into_unit());
        }
        self
    }

    pub fn clear_units(mut self) -> Self {
        self.units.clear();
        self
    }

    pub fn land(mut self, ipc: u16, owner: impl Into<PowerId>) -> Self {
        self.territories.push(Territory::land(ipc, owner));
        self
    }

    pub fn land_neutral(mut self, ipc: u16) -> Self {
        self.territories.push(Territory::land_neutral(ipc));
        self
    }

    pub fn sea(mut self) -> Self {
        self.territories.push(Territory::sea());
        self
    }

    /// Two adjacent land territories at [`HOME_A`] and [`HOME_B`].
    pub fn two_land_home_ab(mut self, home_a_owner: impl Into<PowerId>, home_b_owner: impl Into<PowerId>) -> Self {
        self.territories.push(Territory::land(2, home_a_owner));
        self.territories.push(Territory::land(2, home_b_owner));
        self
    }

    /// Red home, channel sea, blue home with ids 0/1/2.
    pub fn linear_land_sea_land(mut self) -> Self {
        self.territories.push(Territory::land(2, RED));
        self.territories.push(Territory::sea());
        self.territories.push(Territory::land(2, BLUE));
        self
    }

    pub fn structure(mut self, structure: Structure) -> Self {
        self.structures.push(structure);
        self
    }

    pub fn structure_at(mut self, territory: impl Into<TerritoryId>, structure_id: impl Into<StructureId>) -> Self {
        self.structure_setup.push((territory.into(), structure_id.into()));
        self
    }

    /// Append territories without display names (engine rules are nameless).
    pub fn catalog_territories(mut self, territories: impl IntoIterator<Item = Territory>) -> Self {
        self.territories.extend(territories);
        self
    }

    /// Append structures without display names (engine rules are nameless).
    pub fn catalog_structures(mut self, structures: impl IntoIterator<Item = Structure>) -> Self {
        self.structures.extend(structures);
        self
    }

    pub fn structure_placements(mut self, placements: impl IntoIterator<Item = (impl Into<TerritoryId>, impl Into<StructureId>)>) -> Self {
        self.structure_setup.extend(placements.into_iter().map(|(t, s)| (t.into(), s.into())));
        self
    }

    pub fn edge(mut self, a: impl Into<TerritoryId>, b: impl Into<TerritoryId>) -> Self {
        self.edges.push((a.into(), b.into()));
        self
    }

    pub fn edges(mut self, pairs: impl IntoIterator<Item = (impl Into<TerritoryId>, impl Into<TerritoryId>)>) -> Self {
        self.edges.extend(pairs.into_iter().map(|(a, b)| (a.into(), b.into())));
        self
    }

    pub fn stack(mut self, territory: impl Into<TerritoryId>, stack: UnitStack) -> Self {
        self.stacks.push((territory.into(), stack));
        self
    }

    pub fn stacks(mut self, entries: impl IntoIterator<Item = (impl Into<TerritoryId>, UnitStack)>) -> Self {
        self.stacks.extend(entries.into_iter().map(|(t, s)| (t.into(), s)));
        self
    }

    pub fn clear_territories(mut self) -> Self {
        self.territories.clear();
        self.edges.clear();
        self
    }

    pub fn seas(mut self, count: usize) -> Self {
        for _ in 0..count {
            self.territories.push(Territory::sea());
        }
        self
    }

    pub fn canal(
        mut self,
        name: impl Into<String>,
        endpoints: (impl Into<TerritoryId>, impl Into<TerritoryId>),
        controllers: impl IntoIterator<Item = impl Into<TerritoryId>>,
    ) -> Self {
        self.canals.push(CanalSpec::new(name, endpoints.0, endpoints.1, controllers));
        self
    }

    /// Set per-alliance `control.at_least` over territories tagged `VictoryCity` (or all territories if none).
    pub fn victory_cities_to_win(mut self, thresholds: impl IntoIterator<Item = (impl Into<AllianceId>, u16)>) -> Self {
        self.victory_cities_to_win = Some(thresholds.into_iter().map(|(alliance, n)| (alliance.into(), n)).collect());
        self
    }

    pub fn victory(mut self, victory: openapi_gen::Victory) -> Self {
        self.victory = Some(victory);
        self
    }

    pub fn land_with_trait(mut self, ipc: u16, owner: impl Into<PowerId>, trait_: TerritoryTrait) -> Self {
        self.territories.push(Territory::land(ipc, owner).with_trait(trait_));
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
    GameConfigBuilder::new("red-land-sea").alliances(alliances_axis()).powers(powers_red()).land(2, RED).sea().edge(HOME_A, 1u16)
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
        .edges([(HOME_A, TerritoryId(1)), (TerritoryId(1), HOME_C)])
}

/// Accepts a catalog [`Unit`] or a catalog unit id (e.g. [`crate::domain::catalog::test::DESTROYER`]).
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

impl IntoRulesetUnit for UnitId {
    fn into_unit(self) -> Unit {
        catalog_unit(self)
    }
}

impl IntoRulesetUnit for u16 {
    fn into_unit(self) -> Unit {
        catalog_unit(UnitId::new(self))
    }
}
