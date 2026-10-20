use std::collections::BTreeMap;

use crate::domain::api::convert::wire_stack_count;
use crate::domain::api::openapi_gen::{self, Alliance, GameConfig, GameConfigStrings, Power, Structure, Territory, Unit};
use crate::domain::board::CanalSpec;
use crate::domain::catalog::{AllianceId, CatalogStrings, PowerId, StructureId, TechId, TerritoryId, UnitId};
use crate::domain::rules::{Rules, Victory};
use crate::domain::structure::test::strategic_bombing_source;

/// Build an OpenAPI game-config document from already-parsed catalog maps and board pieces.
///
/// `rules` is a borrowed view used only to clone values into wire maps. After assemble,
/// callers should [`GameConfig::validate`] / [`GameConfig::try_rules`] to project domain [`Rules`](crate::domain::rules::Rules).
pub(crate) fn assemble_game_config(
    rules: &Rules,
    name: impl Into<String>,
    edges: impl IntoIterator<Item = (TerritoryId, TerritoryId)>,
    canals: &[CanalSpec],
    unit_setup: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
    structure_setup: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
    victory: &openapi_gen::Victory,
) -> GameConfig {
    let wire_edges = edges
        .into_iter()
        .map(|(a, b)| {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            vec![lo.get(), hi.get()]
        })
        .collect();
    let canals = {
        let mut additional_properties = BTreeMap::new();
        for canal in canals {
            let (a, b) = if canal.a <= canal.b { (canal.a, canal.b) } else { (canal.b, canal.a) };
            additional_properties.insert(
                canal.id.clone(),
                openapi_gen::Canal {
                    name: canal.name.clone(),
                    endpoints: vec![a.get(), b.get()],
                    controllers: canal.controllers.iter().map(|id| id.get()).collect(),
                },
            );
        }
        if additional_properties.is_empty() {
            None
        } else {
            Some(openapi_gen::BoardOverlayCanals { additional_properties })
        }
    };
    let maps = rules.to_wire_maps();
    GameConfig {
        name: name.into(),
        rules: openapi_gen::Rules {
            alliances: maps.alliances,
            powers: maps.powers,
            units: maps.units,
            structures: maps.structures,
            techs: maps.techs,
            board: openapi_gen::Board {
                territories: maps.territories,
                edges: wire_edges,
                canals,
            },
            victory: victory.clone(),
            options: None,
        },
        setup: openapi_gen::Setup {
            units: crate::domain::api::convert::setup_units_to_wire(unit_setup),
            structures: crate::domain::api::convert::setup_structures_to_wire(structure_setup),
        },
        geometry: None,
        strings: None,
    }
}

impl GameConfig {
    /// Tiny fictional board for examples and tests — not an official map.
    pub fn example_tiny() -> Self {
        use crate::domain::api::openapi_gen::{CargoLayout, CargoSlot, UnitFilter, UnitFilterInclude};
        use crate::domain::api::openapi_gen::{
            CombatStats, HitConstraint, StructureAbility, StructureAbilityBombingTarget, StructureAbilityBombingTargetAbility, StructureAbilityMobilize,
            StructureAbilityMobilizeAbility, StructureCap, TerritoryTrait, UnitAbility, UnitAbilityTag, UnitDomain,
        };

        const AXIS: AllianceId = AllianceId(0);
        const ALLIES: AllianceId = AllianceId(1);
        const RED: PowerId = PowerId(0);
        const BLUE: PowerId = PowerId(1);
        const INFANTRY: UnitId = UnitId(0);
        const FIGHTER: UnitId = UnitId(1);
        const TRANSPORT: UnitId = UnitId(2);
        const EASTLAND: TerritoryId = TerritoryId(0);
        const WESTLAND: TerritoryId = TerritoryId(1);
        const NARROW_SEA: TerritoryId = TerritoryId(2);

        let alliances: BTreeMap<_, _> = [Alliance::new(), Alliance::new()]
            .into_iter()
            .enumerate()
            .map(|(i, v)| (AllianceId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v))
            .collect();
        let powers: BTreeMap<_, _> = [Power::new(AXIS, 20), Power::new(ALLIES, 18)]
            .into_iter()
            .enumerate()
            .map(|(i, v)| (PowerId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v))
            .collect();
        let units: BTreeMap<_, _> = [
            Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new(
                UnitDomain::Air,
                CombatStats::new(3, 4, 4, 10),
                HitConstraint::Any,
                [
                    UnitAbility::stat_adjustment(openapi_gen::UnitAbilityStatAdjustmentStats {
                        attack: Some(1),
                        defense: None,
                        movement: None,
                        cost: None,
                    })
                    .requiring_tech(0),
                    UnitAbility::stat_adjustment(openapi_gen::UnitAbilityStatAdjustmentStats {
                        attack: None,
                        defense: None,
                        movement: Some(1),
                        cost: None,
                    })
                    .requiring_tech(2),
                ],
            ),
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
                                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY.0] }),
                            },
                            CargoSlot {
                                min: 0,
                                max: 1,
                                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY.0] }),
                            },
                        ],
                    }]),
                    UnitAbility::stat_adjustment(openapi_gen::UnitAbilityStatAdjustmentStats {
                        attack: None,
                        defense: None,
                        movement: None,
                        cost: Some(-1),
                    })
                    .requiring_tech(3),
                ],
            ),
            Unit::new(
                UnitDomain::Sea,
                CombatStats::new(2, 2, 2, 8),
                HitConstraint::Any,
                [UnitAbility::stat_adjustment(openapi_gen::UnitAbilityStatAdjustmentStats {
                    attack: None,
                    defense: None,
                    movement: None,
                    cost: Some(-2),
                })
                .requiring_tech(3)],
            ),
            Unit::new(
                UnitDomain::Air,
                CombatStats::new(4, 1, 6, 12),
                HitConstraint::Any,
                [
                    UnitAbility::named(UnitAbilityTag::StrategicBomber),
                    UnitAbility::stat_adjustment(openapi_gen::UnitAbilityStatAdjustmentStats {
                        attack: None,
                        defense: None,
                        movement: Some(1),
                        cost: None,
                    })
                    .requiring_tech(2),
                ],
            ),
            Unit::new(
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Sea,
                [
                    UnitAbility::named(UnitAbilityTag::Submersible).suppressed(UnitAbilityTag::AntiSubmarine),
                    UnitAbility::named(UnitAbilityTag::FirstStrike).suppressed(UnitAbilityTag::AntiSubmarine),
                    UnitAbility::named(UnitAbilityTag::Passive),
                    UnitAbility::named(UnitAbilityTag::SubnauticalMovement).suppressed(UnitAbilityTag::AntiSubmarine),
                    UnitAbility::stat_adjustment(openapi_gen::UnitAbilityStatAdjustmentStats {
                        attack: Some(1),
                        defense: None,
                        movement: None,
                        cost: None,
                    })
                    .requiring_tech(1),
                    UnitAbility::stat_adjustment(openapi_gen::UnitAbilityStatAdjustmentStats {
                        attack: None,
                        defense: None,
                        movement: None,
                        cost: Some(-1),
                    })
                    .requiring_tech(3),
                ],
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, v)| (UnitId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v))
        .collect();
        let territories: BTreeMap<_, _> = [
            Territory::land(3, RED).with_trait(TerritoryTrait::VictoryCity).with_trait(TerritoryTrait::Capital),
            Territory::land(2, BLUE).with_trait(TerritoryTrait::Capital),
            Territory::sea(),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, v)| (TerritoryId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v))
        .collect();
        let structures: BTreeMap<_, _> = [Structure::new(
            15,
            [
                StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                    ability: StructureAbilityMobilizeAbility::Mobilize,
                    cap: StructureCap::territory_ipc(),
                }),
                StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
                    ability: StructureAbilityBombingTargetAbility::BombingTarget,
                    max_damage: StructureCap::double_territory_ipc(),
                    source: strategic_bombing_source(),
                }),
            ],
        )]
        .into_iter()
        .enumerate()
        .map(|(i, v)| (StructureId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v))
        .collect();
        let techs: BTreeMap<_, _> = [0, 1, 2, 3, 4, 7, 8u16].into_iter().map(|id| (TechId::new(id), openapi_gen::Tech {})).collect();

        let rules = Rules::from_maps(
            &alliances,
            &powers,
            &units,
            &territories,
            &structures,
            &techs,
            [] as [(crate::domain::catalog::TerritoryId, crate::domain::catalog::TerritoryId); 0],
            &[],
            Victory::default(),
            None,
        )
        .expect("example rules must be valid");

        let stacks = [
            (EASTLAND, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 3)),
            (EASTLAND, crate::domain::api::convert::test::wire_stack_aircraft(RED, FIGHTER, 1, 4)),
            (WESTLAND, crate::domain::api::convert::test::wire_stack_new(BLUE, INFANTRY, 2)),
            (NARROW_SEA, crate::domain::api::convert::test::wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
        ];
        let mut unit_setup: BTreeMap<TerritoryId, openapi_gen::UnitStacks> = BTreeMap::new();
        for (territory, stack) in stacks {
            if wire_stack_count(&stack) > 0 {
                unit_setup.entry(territory).or_default().push(Box::new(stack));
            }
        }

        // Require both land territories — neither side starts with a win.
        let land_ids = [EASTLAND, WESTLAND];
        let thresholds: BTreeMap<_, _> = rules.alliances.keys().map(|&alliance| (alliance, 2)).collect();
        let victory = Victory::control_thresholds(&land_ids, &thresholds);
        let structure_setup = BTreeMap::from([(
            EASTLAND,
            openapi_gen::StructurePlacement {
                structure: StructureId::new(0).get(),
                damage: 0,
            },
        )]);
        let edges = [(EASTLAND, NARROW_SEA), (WESTLAND, NARROW_SEA)];
        let mut game_config = assemble_game_config(&rules, "tiny", edges, &[], &unit_setup, &structure_setup, &victory);
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        game_config.strings = Some(GameConfigStrings {
            additional_properties: BTreeMap::from([("en".to_string(), Self::example_tiny_strings())]),
        });
        game_config.validate().expect("example ruleset must be valid");
        let _ = game_config.try_rules().expect("example projects Rules");
        game_config
    }

    /// Display names for [`Self::example_tiny`] rules.
    pub fn example_tiny_strings() -> CatalogStrings {
        let mut strings = CatalogStrings::default();
        strings.insert_alliance(0u16, "Axis");
        strings.insert_alliance(1u16, "Allies");
        strings.insert_power(0u16, "Red Empire");
        strings.insert_power(1u16, "Blue Republic");
        strings.insert_unit(0u16, "Infantry");
        strings.insert_unit(1u16, "Fighter");
        strings.insert_unit(2u16, "Transport");
        strings.insert_unit(3u16, "Destroyer");
        strings.insert_unit(4u16, "Bomber");
        strings.insert_unit(5u16, "Submarine");
        strings.insert_territory(0u16, "Eastland");
        strings.insert_territory(1u16, "Westland");
        strings.insert_territory(2u16, "Narrow Sea");
        strings.insert_structure(0u16, "Industrial Complex");
        strings.insert_tech(0u16, "Jet Fighters");
        strings.insert_tech(1u16, "Super Submarines");
        strings.insert_tech(2u16, "Long-Range Aircraft");
        strings.insert_tech(3u16, "Improved Shipyards");
        strings.insert_tech(4u16, "Heavy Bombers");
        strings.insert_tech(7u16, "Increased Factory Production");
        strings.insert_tech(8u16, "Rockets");
        strings
    }
}
