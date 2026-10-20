//! In-memory [`ComponentLibrary`] fixtures for compose / lobby / server tests.
//!
//! Never scans live `config/` — builds tiny-scale documents programmatically
//! (new GameConfig layer keys: `name` / `rules` / `setup` / `geometry` / `strings`).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::domain::api::compose::{ComponentLibrary, ComposeError};
use crate::domain::api::openapi_gen::{
    GameConfigLayerReference, GameConfigProfile, GameConfigProfileLayer, GameConfigProfileLayerSlot, GameConfigProfileOption, GameConfigProfileOptionChoice,
    GameConfigProfileOptionChoices, GameConfigProfileOptions,
};
use crate::domain::catalog::test::{BLUE, FIGHTER, INFANTRY, RED, TRANSPORT, WESTLAND};
use crate::domain::catalog::{AllianceId, CatalogStrings, StructureId, TerritoryId};
use crate::domain::rules::Rules;

const EASTLAND: TerritoryId = TerritoryId(0);
const NARROW_SEA: TerritoryId = TerritoryId(2);
const OUTER_SEA: TerritoryId = TerritoryId(3);

fn ref_choice(component: &str) -> GameConfigProfileOptionChoice {
    GameConfigProfileOptionChoice::GameConfigLayerReference(GameConfigLayerReference { component: component.into() })
}

fn ref_profile_layer(component: &str) -> GameConfigProfileLayer {
    GameConfigProfileLayer::GameConfigLayerReference(GameConfigLayerReference { component: component.into() })
}

/// Tiny profile + components (`tiny/base`, `tiny/solo`, optional research) built from
/// [`GameConfig::example_tiny`] / on-disk solo twin.
pub fn tiny_profile_library() -> ComponentLibrary {
    let mut library = ComponentLibrary::default();
    let base = crate::domain::api::openapi_gen::GameConfig::example_tiny();
    let base_layer = serde_json::to_value(&base).expect("serialize tiny base");
    library.insert_component("tiny/base", base_layer).expect("insert tiny/base");
    let solo_layer: Value = serde_json::from_str(include_str!("../../../../../test_config/components/tiny/solo.json")).expect("tiny/solo.json");
    library.insert_component("tiny/solo", solo_layer).expect("insert tiny/solo");
    library
        .insert_component(
            "tiny/research_and_development",
            json!({
                "rules": {
                    "options": {
                        "research": {
                            "dice_cost": 5,
                            "success_threshold": 1,
                            "charts": [[0, 1, 2, 3, 4, 8]]
                        }
                    }
                }
            }),
        )
        .expect("insert tiny/research_and_development");
    library.insert_profile(tiny_profile()).expect("insert tiny profile");
    library
}

/// Multi-slot `edition` profile for compose / lobby derivation tests (not live 1942).
pub fn edition_fixture_library() -> ComponentLibrary {
    let mut library = ComponentLibrary::default();
    let (base, strings) = edition_base_and_strings();
    let mut base_obj = base.as_object().expect("object").clone();
    base_obj.insert(
        "strings".into(),
        serde_json::to_value(std::collections::BTreeMap::from([("en".to_string(), strings)])).expect("serialize edition strings"),
    );
    library.insert_component("edition/base", Value::Object(base_obj)).expect("insert edition/base");
    library
        .insert_component(
            "edition/geometry",
            json!({
                "geometry": {
                    "width": 100.0,
                    "height": 100.0,
                    "powers": {},
                    "units": {},
                    "territories": {},
                    "structures": {}
                }
            }),
        )
        .expect("insert geometry");
    library
        .insert_component(
            "edition/larry_harris",
            json!({
                "setup": {
                    "units": {
                        "0": [],
                        "2": [{ "power": 1, "unit": 2, "count": 1, "abilities": {} }]
                    }
                }
            }),
        )
        .expect("insert larry_harris");
    library
        .insert_component(
            "edition/straits",
            json!({
                "name": "Edition Fixture (Straits)",
                "rules": {
                    "board": {
                        "canals": {
                            "fixture_straits": {
                                "name": "Fixture Straits",
                                "endpoints": [NARROW_SEA.0, OUTER_SEA.0],
                                "controllers": [EASTLAND.0]
                            }
                        }
                    }
                }
            }),
        )
        .expect("insert straits");
    library
        .insert_component(
            "edition/total_victory",
            json!({
                "rules": {
                    "victory": {
                      "when": "EndOfRound",
                      "alliances": {
                        "0": { "any": [{ "all": [{ "control": { "territories": [0, 1], "at_least": 2 } }] }] },
                        "1": { "any": [{ "all": [{ "control": { "territories": [0, 1], "at_least": 2 } }] }] }
                      }
                    }
                }
            }),
        )
        .expect("insert total_victory");
    library.insert_component("edition/low_luck", json!({ "rules": { "options": { "dice_mode": "LowLuck" } } })).expect("insert low_luck");
    library
        .insert_component(
            "edition/sbr_escorts_on",
            json!({ "rules": { "options": { "sbr_escorts_interceptors": true } } }),
        )
        .expect("insert sbr_escorts_on");
    library.insert_profile(edition_profile()).expect("insert edition profile");
    library
}

/// Combined library used by lobby/server tests that need both tiny and edition profiles.
pub fn lobby_test_library() -> Result<ComponentLibrary, ComposeError> {
    let mut library = tiny_profile_library();
    let edition = edition_fixture_library();
    for (id, doc) in edition.components {
        library.insert_component(id, doc)?;
    }
    for (_, profile) in edition.profiles {
        library.insert_profile(profile)?;
    }
    Ok(library)
}

fn tiny_profile() -> GameConfigProfile {
    let null_choice = None::<GameConfigProfileOptionChoice>;
    GameConfigProfile {
        id: "tiny".into(),
        name: "Tiny test map".into(),
        layers: vec![
            GameConfigProfileLayer::GameConfigProfileLayerSlot(GameConfigProfileLayerSlot { slot: "force".into() }),
            GameConfigProfileLayer::GameConfigProfileLayerSlot(GameConfigProfileLayerSlot { slot: "research".into() }),
        ],
        options: GameConfigProfileOptions {
            additional_properties: BTreeMap::from([
                (
                    "force".into(),
                    GameConfigProfileOption {
                        default: "dual".into(),
                        choices: GameConfigProfileOptionChoices {
                            additional_properties: BTreeMap::from([
                                ("dual".into(), Some(ref_choice("tiny/base"))),
                                ("solo".into(), Some(ref_choice("tiny/solo"))),
                            ]),
                        },
                    },
                ),
                (
                    "research".into(),
                    GameConfigProfileOption {
                        default: "off".into(),
                        choices: GameConfigProfileOptionChoices {
                            additional_properties: BTreeMap::from([
                                ("off".into(), null_choice),
                                ("on".into(), Some(ref_choice("tiny/research_and_development"))),
                            ]),
                        },
                    },
                ),
            ]),
        },
    }
}

fn edition_profile() -> GameConfigProfile {
    let null_choice = None::<GameConfigProfileOptionChoice>;
    GameConfigProfile {
        id: "edition".into(),
        name: "Edition Fixture".into(),
        layers: vec![
            ref_profile_layer("edition/base"),
            ref_profile_layer("edition/geometry"),
            GameConfigProfileLayer::GameConfigProfileLayerSlot(GameConfigProfileLayerSlot { slot: "initial_setup".into() }),
            GameConfigProfileLayer::GameConfigProfileLayerSlot(GameConfigProfileLayerSlot { slot: "straits".into() }),
            GameConfigProfileLayer::GameConfigProfileLayerSlot(GameConfigProfileLayerSlot { slot: "victory".into() }),
            GameConfigProfileLayer::GameConfigProfileLayerSlot(GameConfigProfileLayerSlot { slot: "dice_mode".into() }),
            GameConfigProfileLayer::GameConfigProfileLayerSlot(GameConfigProfileLayerSlot { slot: "sbr_escorts".into() }),
        ],
        options: GameConfigProfileOptions {
            additional_properties: BTreeMap::from([
                (
                    "initial_setup".into(),
                    GameConfigProfileOption {
                        default: "standard".into(),
                        choices: GameConfigProfileOptionChoices {
                            additional_properties: BTreeMap::from([
                                ("standard".into(), null_choice.clone()),
                                ("larry_harris".into(), Some(ref_choice("edition/larry_harris"))),
                            ]),
                        },
                    },
                ),
                (
                    "straits".into(),
                    GameConfigProfileOption {
                        default: "off".into(),
                        choices: GameConfigProfileOptionChoices {
                            additional_properties: BTreeMap::from([("off".into(), null_choice.clone()), ("on".into(), Some(ref_choice("edition/straits")))]),
                        },
                    },
                ),
                (
                    "victory".into(),
                    GameConfigProfileOption {
                        default: "standard".into(),
                        choices: GameConfigProfileOptionChoices {
                            additional_properties: BTreeMap::from([
                                ("standard".into(), null_choice.clone()),
                                ("total".into(), Some(ref_choice("edition/total_victory"))),
                            ]),
                        },
                    },
                ),
                (
                    "dice_mode".into(),
                    GameConfigProfileOption {
                        default: "Normal".into(),
                        choices: GameConfigProfileOptionChoices {
                            additional_properties: BTreeMap::from([
                                ("Normal".into(), null_choice.clone()),
                                ("LowLuck".into(), Some(ref_choice("edition/low_luck"))),
                            ]),
                        },
                    },
                ),
                (
                    "sbr_escorts".into(),
                    GameConfigProfileOption {
                        default: "off".into(),
                        choices: GameConfigProfileOptionChoices {
                            additional_properties: BTreeMap::from([("off".into(), null_choice), ("on".into(), Some(ref_choice("edition/sbr_escorts_on")))]),
                        },
                    },
                ),
            ]),
        },
    }
}

fn edition_base_and_strings() -> (Value, CatalogStrings) {
    use crate::domain::api::convert::wire_stack_count;
    use crate::domain::api::openapi_gen::{
        self, Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Structure, StructureAbility, StructureAbilityBombingTarget,
        StructureAbilityBombingTargetAbility, StructureAbilityMobilize, StructureAbilityMobilizeAbility, StructureCap, Territory, TerritoryTrait, Unit,
        UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter, UnitFilterInclude,
    };
    use crate::domain::catalog::{PowerId, StructureId, TerritoryId, UnitId};
    use crate::domain::structure::test::strategic_bombing_source;

    const AXIS: AllianceId = AllianceId(0);
    const ALLIES: AllianceId = AllianceId(1);
    const RED: PowerId = PowerId(0);
    const BLUE: PowerId = PowerId(1);
    const INFANTRY: UnitId = UnitId(0);
    const FIGHTER: UnitId = UnitId(1);
    const TRANSPORT: UnitId = UnitId(2);
    const WESTLAND: TerritoryId = TerritoryId(1);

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
                UnitAbility::stat_adjustment(crate::domain::api::openapi_gen::UnitAbilityStatAdjustmentStats {
                    attack: Some(1),
                    defense: None,
                    movement: None,
                    cost: None,
                })
                .requiring_tech(0),
                UnitAbility::stat_adjustment(crate::domain::api::openapi_gen::UnitAbilityStatAdjustmentStats {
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
            ],
        ),
        Unit::new(UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, []),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, v)| (UnitId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")), v))
    .collect();
    let territories: BTreeMap<_, _> = [
        Territory::land(3, RED).with_trait(TerritoryTrait::VictoryCity).with_trait(TerritoryTrait::Capital),
        Territory::land(2, BLUE).with_trait(TerritoryTrait::Capital),
        Territory::sea(),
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
    let techs: BTreeMap<_, _> = [0u16, 2].into_iter().map(|id| (crate::domain::catalog::TechId::new(id), openapi_gen::Tech {})).collect();
    let rules = Rules::from_maps(
        &alliances,
        &powers,
        &units,
        &territories,
        &structures,
        &techs,
        [] as [(crate::domain::catalog::TerritoryId, crate::domain::catalog::TerritoryId); 0],
        &[],
        crate::domain::rules::Victory::default(),
        None,
    )
    .expect("edition rules must be valid");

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

    let mut strings = CatalogStrings::default();
    strings.insert_alliance(0u16, "Axis");
    strings.insert_alliance(1u16, "Allies");
    strings.insert_power(0u16, "Red Empire");
    strings.insert_power(1u16, "Blue Republic");
    strings.insert_unit(0u16, "Infantry");
    strings.insert_unit(1u16, "Fighter");
    strings.insert_unit(2u16, "Transport");
    strings.insert_unit(3u16, "Destroyer");
    strings.insert_territory(0u16, "Eastland");
    strings.insert_territory(1u16, "Westland");
    strings.insert_territory(2u16, "Narrow Sea");
    strings.insert_territory(3u16, "Outer Sea");
    strings.insert_structure(0u16, "Industrial Complex");
    strings.insert_tech(0u16, "Jet Fighters");
    strings.insert_tech(2u16, "Long-Range Aircraft");

    let structure_setup = BTreeMap::from([(
        EASTLAND,
        openapi_gen::StructurePlacement {
            structure: StructureId::new(0).get(),
            damage: 0,
        },
    )]);
    let land_ids = [EASTLAND, WESTLAND];
    let thresholds = BTreeMap::from([(AllianceId::from_index(0), 1), (AllianceId::from_index(1), 1)]);
    let victory = crate::domain::rules::Victory::control_thresholds(&land_ids, &thresholds);
    let edges = [(EASTLAND, NARROW_SEA), (WESTLAND, NARROW_SEA), (NARROW_SEA, OUTER_SEA)];
    let document = crate::domain::api::game_config::test::assemble_game_config(&rules, "Edition Fixture", edges, &[], &unit_setup, &structure_setup, &victory);
    let mut document = document;
    // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
    document.strings = Some(crate::domain::api::openapi_gen::GameConfigStrings {
        additional_properties: BTreeMap::from([("en".to_string(), strings.clone())]),
    });
    document.validate().expect("edition base must be valid");
    let view = document.try_rules().expect("edition catalogs");
    strings.validate_against(&view).expect("edition strings must be valid");

    (serde_json::to_value(document).expect("serialize edition base"), strings)
}
