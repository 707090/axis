use std::collections::BTreeMap;

use super::EngineGameConfig;
use crate::domain::api::convert::wire_stack_count;
use crate::domain::api::openapi_gen::{self, Alliance, Power, Structure, Territory, Unit};
use crate::domain::board::{BoardTopology, CanalSpec};
use crate::domain::catalog::{AllianceId, CatalogStrings, Catalogs, StructureId, TerritoryId};
use crate::domain::ruleset::ValidateError;

impl EngineGameConfig {
    pub fn set_canals(&mut self, canals: Vec<CanalSpec>) {
        self.canals = canals;
    }

    pub fn set_edges(&mut self, edges: Vec<(TerritoryId, TerritoryId)>) {
        self.edges = edges;
    }

    pub fn set_victory_cities_to_win(&mut self, victory_cities_to_win: BTreeMap<AllianceId, u16>) {
        self.victory_cities_to_win = victory_cities_to_win;
    }

    pub fn set_strings(&mut self, strings: CatalogStrings) {
        self.strings = strings;
    }

    pub fn from_parts<E, A, B, P, T, S, U>(
        name: impl Into<String>,
        alliances: Vec<Alliance>,
        powers: Vec<Power>,
        units: Vec<Unit>,
        territories: Vec<Territory>,
        structures: Vec<Structure>,
        edges: E,
        stacks: P,
        structure_setup: S,
    ) -> Result<Self, Vec<ValidateError>>
    where
        E: IntoIterator<Item = (A, B)>,
        A: Into<TerritoryId>,
        B: Into<TerritoryId>,
        P: IntoIterator<Item = (T, openapi_gen::UnitStack)>,
        T: Into<TerritoryId>,
        S: IntoIterator<Item = (T, U)>,
        U: Into<StructureId>,
    {
        let edges: Vec<(TerritoryId, TerritoryId)> = edges.into_iter().map(|(a, b)| (a.into(), b.into())).collect();
        let mut errors = Vec::new();

        let catalogs = match Catalogs::from_parts(alliances, powers, units, territories, structures) {
            Ok(catalogs) => catalogs,
            Err(mut catalog_errors) => {
                errors.append(&mut catalog_errors);
                return Err(errors);
            }
        };
        errors.extend(BoardTopology::validate_edges(&catalogs, &edges));

        let mut unit_setup: BTreeMap<TerritoryId, openapi_gen::UnitStacks> = BTreeMap::new();
        for (territory, stack) in stacks {
            if wire_stack_count(&stack) > 0 {
                unit_setup.entry(territory.into()).or_default().push(Box::new(stack));
            }
        }

        let structure_setup: BTreeMap<TerritoryId, openapi_gen::StructurePlacement> = structure_setup
            .into_iter()
            .map(|(territory, structure)| {
                (
                    territory.into(),
                    openapi_gen::StructurePlacement {
                        structure: structure.into().get(),
                        damage: 0,
                    },
                )
            })
            .collect();

        let victory_cities_to_win = (0..catalogs.alliances.len()).map(|index| (AllianceId::from_index(index), u16::MAX)).collect();

        let game_config = Self {
            catalogs,
            strings: CatalogStrings::default(),
            name: name.into(),
            unit_setup,
            structure_setup,
            victory_cities_to_win,
            edges,
            canals: Vec::new(),
        };

        if let Err(mut ruleset_errors) = game_config.try_ruleset() {
            errors.append(&mut ruleset_errors);
        }
        if errors.is_empty() { Ok(game_config) } else { Err(errors) }
    }

    /// Tiny fictional board for examples and tests — not an official map.
    pub fn example_tiny() -> Self {
        use crate::domain::api::openapi_gen::{CargoLayout, CargoSlot, UnitFilter, UnitFilterInclude};
        use crate::domain::api::openapi_gen::{
            CombatStats, HitConstraint, Structure, StructureAbility, StructureAbilityBombingTarget, StructureAbilityBombingTargetAbility,
            StructureAbilityMobilize, StructureAbilityMobilizeAbility, StructureCap, TerritoryTrait, UnitAbility, UnitAbilityTag, UnitDomain,
        };

        const AXIS: u16 = 0;
        const ALLIES: u16 = 1;
        const RED: u16 = 0;
        const BLUE: u16 = 1;
        const INFANTRY: u16 = 0;
        const FIGHTER: u16 = 1;
        const TRANSPORT: u16 = 2;
        const EASTLAND: u16 = 0;
        const WESTLAND: u16 = 1;
        const NARROW_SEA: u16 = 2;

        let mut game_config = Self::from_parts(
            "tiny",
            vec![Alliance::new(), Alliance::new()],
            vec![Power::new(AXIS, 20), Power::new(ALLIES, 18)],
            vec![
                Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
                Unit::new(UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, []),
                Unit::new(
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [
                        UnitAbility::named(UnitAbilityTag::LastCasualty),
                        UnitAbility::named(UnitAbilityTag::MoveLoading),
                        UnitAbility::named(UnitAbilityTag::Passive),
                        UnitAbility::cargo([CargoLayout {
                            slots: vec![
                                CargoSlot {
                                    min: 0,
                                    max: 1,
                                    filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
                                },
                                CargoSlot {
                                    min: 0,
                                    max: 1,
                                    filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
                                },
                            ],
                        }]),
                    ],
                ),
                Unit::new(UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, []),
            ],
            vec![
                Territory::land(3, RED).with_trait(TerritoryTrait::VictoryCity).with_trait(TerritoryTrait::Capital),
                Territory::land(2, BLUE).with_trait(TerritoryTrait::Capital),
                Territory::sea(),
            ],
            vec![Structure::new(
                15,
                [
                    StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                        ability: StructureAbilityMobilizeAbility::Mobilize,
                        cap: StructureCap::TerritoryIpc,
                    }),
                    StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
                        ability: StructureAbilityBombingTargetAbility::BombingTarget,
                        max_damage: StructureCap::DoubleTerritoryIpc,
                    }),
                ],
            )],
            vec![(EASTLAND, NARROW_SEA), (WESTLAND, NARROW_SEA)],
            vec![
                (EASTLAND, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 3)),
                (EASTLAND, crate::domain::api::convert::test::wire_stack_aircraft(RED, FIGHTER, 1, 4)),
                (WESTLAND, crate::domain::api::convert::test::wire_stack_new(BLUE, INFANTRY, 2)),
                (NARROW_SEA, crate::domain::api::convert::test::wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
            ],
            vec![(EASTLAND, 0u16)],
        )
        .expect("example ruleset must be valid");
        let mut strings = CatalogStrings::default();
        strings.insert_alliance(0, "Axis");
        strings.insert_alliance(1, "Allies");
        strings.insert_power(0, "Red Empire");
        strings.insert_power(1, "Blue Republic");
        strings.insert_unit(0, "Infantry");
        strings.insert_unit(1, "Fighter");
        strings.insert_unit(2, "Transport");
        strings.insert_unit(3, "Destroyer");
        strings.insert_territory(0, "Eastland");
        strings.insert_territory(1, "Westland");
        strings.insert_territory(2, "Narrow Sea");
        strings.insert_structure(0, "Industrial Complex");
        game_config.set_strings(strings);
        game_config.validate().expect("example ruleset strings must be valid");
        game_config
    }
}
