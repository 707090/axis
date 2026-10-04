use std::collections::BTreeMap;
use std::fmt;

use super::board::BoardTopology;
use super::catalog::{AllianceId, CatalogResolved, Catalogs, PowerId, StructureId, TechDef, TechId, TerritoryId, UnitDef, UnitId};
use super::stack::PlacedUnitStacks;
use super::structure::PlacedStructures;
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogKind {
    Alliance,
    Power,
    Unit,
    Territory,
    Structure,
    Tech,
}

impl fmt::Display for CatalogKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            CatalogKind::Alliance => "alliance",
            CatalogKind::Power => "power",
            CatalogKind::Unit => "unit",
            CatalogKind::Territory => "territory",
            CatalogKind::Structure => "structure",
            CatalogKind::Tech => "tech",
        };
        f.write_str(label)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValidateError {
    NoValues {
        kind: CatalogKind,
    },
    DuplicateName {
        kind: CatalogKind,
        name: String,
    },
    /// Catalog id has no entry (or an empty name) in the strings pack.
    MissingStringName {
        kind: CatalogKind,
        id: u16,
    },
    /// Strings pack entry whose id is not present in the catalogs.
    OrphanStringName {
        kind: CatalogKind,
        id_key: String,
    },
    /// Required locale is missing from `GameConfig.strings`.
    MissingStringsLocale {
        locale: String,
    },
    InvalidCatalogKey {
        kind: CatalogKind,
        key: String,
    },
    UnknownAlliance {
        power: PowerId,
        alliance: AllianceId,
    },
    UnknownAllianceId(AllianceId),
    UnknownOriginalOwner {
        territory: TerritoryId,
        power: PowerId,
    },
    UnknownTerritory(TerritoryId),
    UnknownPower(PowerId),
    UnknownUnit(UnitId),
    UnknownStructure(StructureId),
    UnknownTech(TechId),
    DuplicateStructureAbility {
        structure: StructureId,
        ability: &'static str,
    },
    /// A research chart entry references an unknown tech id.
    UnknownResearchChartTech {
        chart: u16,
        face: u16,
        tech: TechId,
    },
    /// `shipyard_discounts` key is not a unit catalog id.
    UnknownShipyardDiscountUnit(UnitId),
    /// A research chart does not contain exactly six tech ids.
    InvalidResearchChartLength {
        chart: u16,
        len: usize,
    },
    StructureSetupUncontrolledTerritory {
        territory: TerritoryId,
    },
    StructureSetupNonLandTerritory {
        structure: StructureId,
        territory: TerritoryId,
        kind: TerritoryKind,
    },
    SelfAdjacency(TerritoryId),
    DuplicateConnection {
        a: TerritoryId,
        b: TerritoryId,
    },
    EmptyCanalName,
    CanalEndpointsNotDistinct {
        name: String,
    },
    CanalEndpointsNotAdjacent {
        name: String,
        a: TerritoryId,
        b: TerritoryId,
    },
    CanalEndpointNotSea {
        name: String,
        territory: TerritoryId,
    },
    CanalControllerNotLand {
        name: String,
        territory: TerritoryId,
    },
    EmptyCanalControllers {
        name: String,
    },
    DuplicateCanal {
        a: TerritoryId,
        b: TerritoryId,
    },
    DuplicateCanalController {
        name: String,
        territory: TerritoryId,
    },
    CanalEndpointLength {
        name: String,
        len: usize,
    },
    DomainMismatch {
        unit: UnitId,
        domain: UnitDomain,
        territory: TerritoryId,
        kind: TerritoryKind,
    },
    ZeroStackCount {
        territory: TerritoryId,
        stack: openapi_gen::UnitStack,
    },
    /// Two setup stacks in the same territory (or carrier cargo) would merge at runtime.
    MergibleSetupStacks {
        territory: TerritoryId,
        a: openapi_gen::UnitStack,
        b: openapi_gen::UnitStack,
    },
    EdgeLength {
        index: usize,
        len: usize,
    },
    ValueOutOfRange {
        field: &'static str,
        value: u16,
    },
    EmptyCargoLayouts {
        unit: UnitId,
    },
    EmptyCargoLayout {
        unit: UnitId,
        layout: usize,
    },
    EmptyIncludeFilter {
        unit: UnitId,
        layout: usize,
        slot: usize,
    },
    InvalidCargoSlotBounds {
        unit: UnitId,
        layout: usize,
        slot: usize,
        min: u16,
        max: u16,
    },
    UnknownCargoFilterUnit {
        unit: UnitId,
        filter_unit: UnitId,
    },
    EmptySupportIncludeFilter {
        unit: UnitId,
    },
    UnknownSupportFilterUnit {
        unit: UnitId,
        filter_unit: UnitId,
    },
    InvalidSupportCapacity {
        unit: UnitId,
        capacity_per_supporter: u16,
    },
    InvalidSetupCargo {
        territory: TerritoryId,
        carrier_unit: UnitId,
    },
    UnexpectedStackAbility {
        unit: UnitId,
        ability: &'static str,
    },
    InvalidStructureRepairKey(String),
    EmptyVictoryCitiesToWin,
    ZeroVictoryCitiesToWin {
        alliance: AllianceId,
    },
    MissingVictoryCitiesThreshold {
        alliance: AllianceId,
    },
    InvalidVictoryCitiesKey(String),
    /// Malformed component / merge JSON while composing a GameConfig document.
    InvalidOptionalRulesJson(String),
}

impl fmt::Display for ValidateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValidateError::NoValues { kind } => {
                write!(f, "no {kind} values provided")
            }
            ValidateError::DuplicateName { kind, name } => {
                write!(f, "duplicate {kind} name `{name}`")
            }
            ValidateError::MissingStringName { kind, id } => {
                write!(f, "missing {kind} display name for id `{id}`")
            }
            ValidateError::OrphanStringName { kind, id_key } => {
                write!(f, "orphan {kind} display name for key `{id_key}`")
            }
            ValidateError::MissingStringsLocale { locale } => {
                write!(f, "composed game config missing strings locale `{locale}`")
            }
            ValidateError::InvalidCatalogKey { kind, key } => {
                write!(f, "invalid {kind} catalog key `{key}` (expected decimal id)")
            }
            ValidateError::UnknownAlliance { power, alliance } => {
                write!(f, "power `{power}` references unknown alliance `{alliance}`")
            }
            ValidateError::UnknownAllianceId(id) => write!(f, "unknown alliance `{id}`"),
            ValidateError::UnknownOriginalOwner { territory, power } => {
                write!(f, "territory `{territory}` has unknown original owner `{power}`")
            }
            ValidateError::UnknownTerritory(id) => {
                write!(f, "unknown territory `{id}`")
            }
            ValidateError::UnknownPower(id) => write!(f, "unknown power `{id}`"),
            ValidateError::UnknownUnit(id) => write!(f, "unknown unit type `{id}`"),
            ValidateError::UnknownStructure(id) => write!(f, "unknown structure `{id}`"),
            ValidateError::UnknownTech(id) => write!(f, "unknown tech `{id}`"),
            ValidateError::DuplicateStructureAbility { structure, ability } => {
                write!(f, "structure `{structure}` has duplicate `{ability}` ability")
            }
            ValidateError::UnknownResearchChartTech { chart, face, tech } => {
                write!(f, "research chart {chart} face {face} references unknown tech `{tech}`")
            }
            ValidateError::UnknownShipyardDiscountUnit(id) => write!(f, "shipyard_discounts references unknown unit `{id}`"),
            ValidateError::InvalidResearchChartLength { chart, len } => {
                write!(f, "research chart {chart} must have exactly 6 tech ids, got {len}")
            }
            ValidateError::StructureSetupUncontrolledTerritory { territory } => {
                write!(f, "structure setup in `{territory}` has no starting controller")
            }
            ValidateError::StructureSetupNonLandTerritory { structure, territory, kind } => {
                write!(f, "structure `{structure}` cannot be placed on {kind:?} territory `{territory}`")
            }
            ValidateError::SelfAdjacency(id) => {
                write!(f, "territory `{id}` cannot be adjacent to itself")
            }
            ValidateError::DuplicateConnection { a, b } => {
                write!(f, "duplicate connection between `{a}` and `{b}`")
            }
            ValidateError::EmptyCanalName => write!(f, "canal name must not be empty"),
            ValidateError::CanalEndpointsNotDistinct { name } => {
                write!(f, "canal `{name}` endpoints must be two distinct territories")
            }
            ValidateError::CanalEndpointsNotAdjacent { name, a, b } => {
                write!(f, "canal `{name}` endpoints `{a}` and `{b}` are not adjacent")
            }
            ValidateError::CanalEndpointNotSea { name, territory } => {
                write!(f, "canal `{name}` endpoint `{territory}` is not a sea zone")
            }
            ValidateError::CanalControllerNotLand { name, territory } => {
                write!(f, "canal `{name}` controller `{territory}` is not land")
            }
            ValidateError::EmptyCanalControllers { name } => {
                write!(f, "canal `{name}` has no controlling territories")
            }
            ValidateError::DuplicateCanal { a, b } => {
                write!(f, "duplicate canal on connection `{a}`–`{b}`")
            }
            ValidateError::DuplicateCanalController { name, territory } => {
                write!(f, "canal `{name}` lists controller `{territory}` more than once")
            }
            ValidateError::CanalEndpointLength { name, len } => {
                write!(f, "canal `{name}` endpoints must be a pair, got {len} entries")
            }
            ValidateError::DomainMismatch { unit, domain, territory, kind } => {
                write!(f, "{domain:?} unit `{unit}` cannot be placed on {kind:?} territory `{territory}`")
            }
            ValidateError::ZeroStackCount { territory, stack } => {
                write!(
                    f,
                    "stack of `{}` for `{}` in `{territory}` has count 0",
                    crate::domain::api::convert::wire_stack_unit(stack),
                    crate::domain::api::convert::wire_stack_power(stack),
                )
            }
            ValidateError::MergibleSetupStacks { territory, a, b } => {
                write!(
                    f,
                    "mergible setup stacks in `{territory}`: `{}`×{} and `{}`×{} for power `{}` (combine into one placement)",
                    crate::domain::api::convert::wire_stack_unit(a),
                    crate::domain::api::convert::wire_stack_count(a),
                    crate::domain::api::convert::wire_stack_unit(b),
                    crate::domain::api::convert::wire_stack_count(b),
                    crate::domain::api::convert::wire_stack_power(a),
                )
            }
            ValidateError::EdgeLength { index, len } => {
                write!(f, "edge {index} must be a pair, got {len} entries")
            }
            ValidateError::ValueOutOfRange { field, value } => {
                write!(f, "catalog field `{field}` value {value} exceeds u8::MAX")
            }
            ValidateError::EmptyCargoLayouts { unit } => {
                write!(f, "unit `{unit}` Cargo ability has no layouts")
            }
            ValidateError::EmptyCargoLayout { unit, layout } => {
                write!(f, "unit `{unit}` Cargo layout {layout} has no slots")
            }
            ValidateError::EmptyIncludeFilter { unit, layout, slot } => {
                write!(f, "unit `{unit}` Cargo layout {layout} slot {slot} has empty Include filter")
            }
            ValidateError::InvalidCargoSlotBounds { unit, layout, slot, min, max } => {
                write!(f, "unit `{unit}` Cargo layout {layout} slot {slot} has invalid bounds min={min} max={max}")
            }
            ValidateError::UnknownCargoFilterUnit { unit, filter_unit } => {
                write!(f, "unit `{unit}` Cargo filter references unknown unit `{filter_unit}`")
            }
            ValidateError::EmptySupportIncludeFilter { unit } => {
                write!(f, "unit `{unit}` Support ability has empty Include filter")
            }
            ValidateError::UnknownSupportFilterUnit { unit, filter_unit } => {
                write!(f, "unit `{unit}` Support filter references unknown unit `{filter_unit}`")
            }
            ValidateError::InvalidSupportCapacity { unit, capacity_per_supporter } => {
                write!(f, "unit `{unit}` Support capacity_per_supporter must be >= 1, got {capacity_per_supporter}")
            }
            ValidateError::InvalidSetupCargo { territory, carrier_unit } => {
                write!(
                    f,
                    "setup cargo on carrier unit `{carrier_unit}` in territory `{territory}` does not match Cargo profile"
                )
            }
            ValidateError::UnexpectedStackAbility { unit, ability } => {
                write!(f, "unit `{unit}` does not support stack ability `{ability}`")
            }
            ValidateError::InvalidStructureRepairKey(key) => {
                write!(f, "invalid structure repair key `{key}`")
            }
            ValidateError::EmptyVictoryCitiesToWin => {
                write!(f, "victory_cities_to_win must not be empty")
            }
            ValidateError::ZeroVictoryCitiesToWin { alliance } => {
                write!(f, "victory_cities_to_win for alliance `{alliance}` must be at least 1")
            }
            ValidateError::MissingVictoryCitiesThreshold { alliance } => {
                write!(f, "victory_cities_to_win missing threshold for alliance `{alliance}`")
            }
            ValidateError::InvalidVictoryCitiesKey(key) => {
                write!(f, "invalid victory_cities_to_win key `{key}`")
            }
            ValidateError::InvalidOptionalRulesJson(msg) => {
                write!(f, "invalid component merge JSON: {msg}")
            }
        }
    }
}

impl std::error::Error for ValidateError {}

/// Resolved research tables from [`openapi_gen::ResearchRules`]
/// (`optional_rules.research`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResearchRules<'a> {
    pub dice_cost: u16,
    /// Success when the die face is greater than or equal to this value.
    pub success_threshold: u16,
    /// Each chart is six techs for die faces 1–6.
    pub charts: Vec<[TechDef<'a>; 6]>,
    /// Improved Shipyards IPC discount per unit (subtracted from purchase cost).
    pub shipyard_discounts: BTreeMap<UnitDef<'a>, u16>,
}

impl<'a> CatalogResolved<'a> for ResearchRules<'a> {
    type Input = openapi_gen::ResearchRules;
    type Output = ResearchRules<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, wire: &openapi_gen::ResearchRules) -> Result<ResearchRules<'a>, ValidateError> {
        let mut charts = Vec::with_capacity(wire.charts.len());
        for (chart_idx, chart) in wire.charts.iter().enumerate() {
            let chart_idx = u16::try_from(chart_idx).unwrap_or(u16::MAX);
            if chart.len() != 6 {
                return Err(ValidateError::InvalidResearchChartLength {
                    chart: chart_idx,
                    len: chart.len(),
                });
            }
            let mut faces = Vec::with_capacity(6);
            for (face_idx, &tech_raw) in chart.iter().enumerate() {
                let face = u16::try_from(face_idx + 1).unwrap_or(u16::MAX);
                let tech_id = TechId::new(tech_raw);
                let tech = TechDef::from_wire(catalogs, &tech_id).map_err(|_| ValidateError::UnknownResearchChartTech {
                    chart: chart_idx,
                    face,
                    tech: tech_id,
                })?;
                faces.push(tech);
            }
            charts.push(faces.try_into().expect("chart length checked"));
        }
        let mut shipyard_discounts = BTreeMap::new();
        if let Some(discounts) = wire.shipyard_discounts.as_ref() {
            for (key, &discount) in &discounts.additional_properties {
                let Ok(raw) = key.parse::<u16>() else {
                    return Err(ValidateError::InvalidCatalogKey {
                        kind: CatalogKind::Unit,
                        key: key.clone(),
                    });
                };
                let unit_id = UnitId::new(raw);
                let unit = UnitDef::from_wire(catalogs, &unit_id).map_err(|_| ValidateError::UnknownShipyardDiscountUnit(unit_id))?;
                shipyard_discounts.insert(unit, discount);
            }
        }
        Ok(ResearchRules {
            dice_cost: wire.dice_cost,
            success_threshold: wire.success_threshold,
            charts,
            shipyard_discounts,
        })
    }

    fn to_wire(catalogs: &Catalogs<'_>, research: &ResearchRules<'_>) -> openapi_gen::ResearchRules {
        let charts = research.charts.iter().map(|chart| chart.iter().map(|tech| TechDef::to_wire(catalogs, tech).get()).collect()).collect();
        let shipyard_discounts = if research.shipyard_discounts.is_empty() {
            None
        } else {
            Some(openapi_gen::ResearchRulesShipyardDiscounts {
                additional_properties: research
                    .shipyard_discounts
                    .iter()
                    .map(|(unit, &discount)| (UnitDef::to_wire(catalogs, unit).get().to_string(), discount))
                    .collect(),
            })
        };
        openapi_gen::ResearchRules {
            dice_cost: research.dice_cost,
            success_threshold: research.success_threshold,
            charts,
            shipyard_discounts,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ruleset<'a> {
    pub name: String,
    pub board: BoardTopology<'a>,
    pub unit_setup: PlacedUnitStacks<'a>,
    pub structure_setup: PlacedStructures<'a>,
    pub victory_cities_to_win: BTreeMap<AllianceId, u16>,
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::api::convert::test::wire_stack_carrier;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{Power, Territory, TerritoryTrait};
    use crate::domain::catalog::test::{UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis, power_red, powers_red};
    use crate::domain::catalog::{CatalogResolved, TerritoryDef};
    use crate::domain::ruleset::test::GameConfigBuilder;
    const RED: u16 = 0;
    const INFANTRY: u16 = 0;
    const FIGHTER: u16 = 0;
    const TRANSPORT: u16 = 0;
    const HOME: u16 = 0;
    const SEA: u16 = 1;

    #[test]
    fn example_tiny_is_valid() {
        let game_config = GameConfig::example_tiny();
        game_config.validate().expect("tiny example should validate");
        assert_eq!(game_config.catalogs.territories.additional_properties.len(), 3);
        assert_eq!(game_config.ruleset().board.neighbors(TerritoryId::new(0)).len(), 1);
        let eastland = TerritoryDef::from_wire(&game_config.try_catalogs().expect("validated"), &(TerritoryId::new(0))).unwrap();
        assert!(eastland.has_trait(TerritoryTrait::VictoryCity));
    }

    #[test]
    fn example_tiny_json_roundtrip() {
        let game_config = GameConfig::example_tiny();
        let strings = GameConfig::example_tiny_strings();
        let json = game_config.to_json_pretty().expect("serialize");
        assert!(json.contains("\"structures\""));
        assert!(json.contains("\"unit_setup\""));
        assert!(json.contains("\"structure_setup\""));
        let strings_json = serde_json::to_string(&strings).expect("serialize strings");
        let (roundtrip, roundtrip_strings) = GameConfig::from_json_with_strings(&json, &strings_json).expect("deserialize");
        assert_eq!(roundtrip.ruleset.name, game_config.ruleset.name);
        assert_eq!(
            roundtrip.catalogs.powers.additional_properties.len(),
            game_config.catalogs.powers.additional_properties.len()
        );
        assert_eq!(
            roundtrip.ruleset.unit_setup.additional_properties.len(),
            game_config.ruleset.unit_setup.additional_properties.len()
        );
        assert_eq!(roundtrip.ruleset().victory_cities_to_win, game_config.ruleset().victory_cities_to_win);
        assert_eq!(roundtrip_strings, strings);
    }

    #[test]
    fn loads_tiny_config() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../test_config/tiny.json");
        let json = std::fs::read_to_string(&path).expect("read tiny");
        let strings_json = serde_json::to_string(&GameConfig::example_tiny_strings()).expect("serialize strings");
        let (game_config, _) = GameConfig::from_json_with_strings(&json, &strings_json).expect("load tiny");
        let example = GameConfig::example_tiny();
        assert_eq!(game_config.ruleset.name, example.ruleset.name);
        assert_eq!(
            game_config.catalogs.powers.additional_properties.len(),
            example.catalogs.powers.additional_properties.len()
        );
        assert_eq!(
            game_config.ruleset.unit_setup.additional_properties.len(),
            example.ruleset.unit_setup.additional_properties.len()
        );
        assert_eq!(game_config.ruleset().victory_cities_to_win, example.ruleset().victory_cities_to_win);
    }

    #[test]
    fn rejects_no_values() {
        let errors = GameConfigBuilder::new("bad").alliances(BTreeMap::new()).powers(BTreeMap::new()).build().unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::NoValues { .. })));
    }

    #[test]
    fn rejects_unknown_alliance() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), Power::new(9u16, 0))]))
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED)])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownAlliance { .. })));
    }

    #[test]
    fn rejects_self_adjacency_and_missing_territory() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(0))]))
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED)])
            .edges([(HOME, HOME), (HOME, 9u16)])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::SelfAdjacency(_))));
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownTerritory(_))));
    }

    #[test]
    fn rejects_land_unit_on_sea() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(0))]))
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED), Territory::sea()])
            .stacks([(SEA, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 1))])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DomainMismatch { .. })));
    }

    #[test]
    fn rejects_sea_unit_on_land() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(0))]))
            .units([&UNIT_TRANSPORT])
            .catalog_territories(vec![Territory::land(1, RED)])
            .stacks([(HOME, crate::domain::api::convert::test::wire_stack_new(RED, TRANSPORT, 1))])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DomainMismatch { .. })));
    }

    #[test]
    fn rejects_structure_on_sea() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(0))]))
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::sea()])
            .catalog_structures(vec![crate::domain::structure::test::industrial_complex()])
            .structure_placements([(0u16, 0u16)])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| {
            matches!(
                e,
                ValidateError::StructureSetupNonLandTerritory {
                    structure,
                    territory,
                    kind: TerritoryKind::Sea,
                } if *structure == StructureId::new(0) && *territory == TerritoryId::new(0)
            )
        }));
        assert!(!errors.iter().any(|e| matches!(e, ValidateError::DomainMismatch { .. })));
    }

    #[test]
    fn allows_air_on_land_and_sea() {
        let game_config = GameConfigBuilder::new("ok")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_FIGHTER)
            .land(1, RED)
            .sea()
            .edge(HOME, SEA)
            .stack(HOME, crate::domain::api::convert::test::wire_stack_new(RED, FIGHTER, 1))
            .stack(SEA, crate::domain::api::convert::test::wire_stack_new(RED, FIGHTER, 1))
            .expect_build("air units may start on land or sea");
        game_config.validate().unwrap();
    }

    #[test]
    fn rejects_duplicate_connection() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(0))]))
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, RED)])
            .edges([(0u16, 1u16), (1u16, 0u16)])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DuplicateConnection { .. })));
    }

    #[test]
    fn rejects_canal_endpoints_not_adjacent() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_INFANTRY)
            .sea()
            .sea()
            .land(1, RED)
            .edges([(0, 2), (1, 2)])
            .canal("Gap", (0, 1), [2])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::CanalEndpointsNotAdjacent { .. })));
    }

    #[test]
    fn rejects_canal_land_endpoint() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_INFANTRY)
            .land(1, RED)
            .sea()
            .land(1, RED)
            .edges([(0, 1), (0, 2), (1, 2)])
            .canal("Wrong", (0, 1), [2])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::CanalEndpointNotSea { .. })));
    }

    #[test]
    fn rejects_canal_sea_controller() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_INFANTRY)
            .sea()
            .sea()
            .sea()
            .edges([(0, 1), (0, 2), (1, 2)])
            .canal("Wrong", (0, 1), [2])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::CanalControllerNotLand { .. })));
    }

    #[test]
    fn rejects_duplicate_canal_on_same_edge() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_INFANTRY)
            .sea()
            .sea()
            .land(1, RED)
            .edges([(0, 1), (0, 2), (1, 2)])
            .canal("One", (0, 1), [2])
            .canal("Two", (1, 0), [2])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DuplicateCanal { .. })));
    }

    #[test]
    fn rejects_unknown_placement_refs() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(0))]))
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED)])
            .stacks([
                (HOME, crate::domain::api::convert::test::wire_stack_new(9u16, INFANTRY, 1)),
                (HOME, crate::domain::api::convert::test::wire_stack_new(RED, 9u16, 1)),
                (9u16, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 1)),
            ])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownPower(_))));
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownUnit(_))));
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownTerritory(_))));
    }

    #[test]
    fn rejects_mergible_setup_stacks() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(0))]))
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED)])
            .stacks([
                (HOME, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 2)),
                (HOME, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 3)),
            ])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. })));
    }

    #[test]
    fn rejects_mergible_carrier_duplicates() {
        let errors = GameConfigBuilder::new("ok")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(0))]))
            .units([&UNIT_TRANSPORT])
            .catalog_territories(vec![Territory::sea()])
            .stacks([
                (HOME, crate::domain::api::convert::test::wire_stack_carrier(RED, TRANSPORT, Vec::new())),
                (HOME, crate::domain::api::convert::test::wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            ])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. })));
    }

    #[test]
    fn game_state_seeds_structure_placements_from_setup() {
        use crate::domain::state::GameState;

        let game_config = GameConfig::example_tiny();
        let state = GameState::from_game_config(&game_config.try_catalogs().expect("validated"), &game_config.ruleset());
        assert_eq!(state.structures.iter().count(), 1);
        let eastland = TerritoryDef::expect_from_wire(&game_config.try_catalogs().expect("validated"), &(TerritoryId::new(0)));
        let placement = state.structure_at(eastland.id).expect("IC on Eastland");
        assert_eq!(GameConfig::example_tiny_strings().structure_name(placement.structure.id), "Industrial Complex");
        assert_eq!(placement.damage, 0);
    }

    #[test]
    fn rejects_duplicate_carrier_stacks_in_setup() {
        let errors = GameConfigBuilder::new("carriers")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(10))]))
            .units([&UNIT_TRANSPORT])
            .catalog_territories(vec![Territory::sea()])
            .stacks([
                (0u16, wire_stack_carrier(RED, 0u16, Vec::new())),
                (0u16, wire_stack_carrier(RED, 0u16, Vec::new())),
            ])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. })));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
