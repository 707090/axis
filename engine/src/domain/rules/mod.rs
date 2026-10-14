//! Domain projection of composed [`GameConfig.rules`](crate::domain::api::openapi_gen::Rules).
//!
//! Owns catalog maps, board (territories + adjacency + canals), victory thresholds, and options.
//! Starting placements stay on wire [`Setup`](crate::domain::api::openapi_gen::Setup) (init-only).

mod board;
mod parse;
mod validate;

pub use board::Board;
pub(crate) use parse::CatalogWireMaps;
pub use parse::empty_techs;
pub use validate::{CatalogKind, ValidateError};

use std::collections::BTreeMap;

use crate::domain::api::openapi_gen::{self, Structure as ApiStructure, Tech as ApiTech, Territory as ApiTerritory, Unit as ApiUnit};
use crate::domain::board::CanalSpec;
use crate::domain::catalog::{Alliance, AllianceId, Power, PowerId, Structure, StructureId, Tech, TechId, Territory, TerritoryId, Unit, UnitId};
#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::wasm_bindgen;

/// Owned domain view of `GameConfig.rules` after catalog parse + board graph construction.
///
/// Opaque to wasm-bindgen (`wasm` feature): no fields are exposed to JS, only the catalog-lookup
/// methods added in a `wasm`-gated impl block. The frontend holds this as a handle and passes it
/// back into other exported functions, exactly as native engine code passes `&Rules`.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub struct Rules {
    // `#[wasm_bindgen]` would otherwise auto-expose every `pub` field as a JS getter/setter pair,
    // which fails to compile here (none of these types are wasm-abi-convertible) -- every field
    // is skipped, so this is a fully opaque handle from JS, same as native code's `&Rules`.
    #[cfg_attr(feature = "wasm", wasm_bindgen(skip))]
    pub alliances: BTreeMap<AllianceId, Alliance>,
    #[cfg_attr(feature = "wasm", wasm_bindgen(skip))]
    pub powers: BTreeMap<PowerId, Power>,
    #[cfg_attr(feature = "wasm", wasm_bindgen(skip))]
    pub units: BTreeMap<UnitId, Unit>,
    #[cfg_attr(feature = "wasm", wasm_bindgen(skip))]
    pub structures: BTreeMap<StructureId, Structure>,
    #[cfg_attr(feature = "wasm", wasm_bindgen(skip))]
    pub techs: BTreeMap<TechId, Tech>,
    #[cfg_attr(feature = "wasm", wasm_bindgen(skip))]
    pub board: Board,
    #[cfg_attr(feature = "wasm", wasm_bindgen(skip))]
    pub victory_cities_to_win: BTreeMap<AllianceId, u16>,
    #[cfg_attr(feature = "wasm", wasm_bindgen(skip))]
    pub options: Option<openapi_gen::Options>,
}

impl Rules {
    /// Parse and validate wire [`openapi_gen::Rules`] into an owned domain projection.
    pub fn try_from_wire(wire: &openapi_gen::Rules) -> Result<Self, Vec<ValidateError>> {
        let parsed = parse::parse_from_wire_rules(wire)?;
        let edges = pairs_from_openapi_edges(&wire.board.edges);
        let canals = canals_from_openapi(wire.board.canals.as_ref());
        let mut board = Board::new(parsed.territories, edges.iter().copied());
        board.set_canals(canals.iter().map(CanalSpec::into_canal).collect());
        let rules = Self {
            alliances: parsed.alliances,
            powers: parsed.powers,
            units: parsed.units,
            structures: parsed.structures,
            techs: parsed.techs,
            board,
            victory_cities_to_win: parse_victory_cities_to_win(&wire.victory_cities_to_win),
            options: wire.options.clone(),
        };
        crate::domain::api::impls::catalogs::validate_catalogs(&rules)?;
        wire.validate(&rules)?;
        Ok(rules)
    }

    /// Build from owned catalog maps plus board edges/canals (test / builder staging).
    pub fn from_maps(
        alliances: &BTreeMap<AllianceId, openapi_gen::Alliance>,
        powers: &BTreeMap<PowerId, openapi_gen::Power>,
        units: &BTreeMap<UnitId, ApiUnit>,
        territories: &BTreeMap<TerritoryId, ApiTerritory>,
        structures: &BTreeMap<StructureId, ApiStructure>,
        techs: &BTreeMap<TechId, ApiTech>,
        edges: impl IntoIterator<Item = (TerritoryId, TerritoryId)>,
        canals: &[CanalSpec],
        victory_cities_to_win: &BTreeMap<AllianceId, u16>,
        options: Option<openapi_gen::Options>,
    ) -> Result<Self, Vec<ValidateError>> {
        let parsed = parse::parse_from_maps(alliances, powers, units, territories, structures, techs)?;
        let mut board = Board::new(parsed.territories, edges);
        board.set_canals(canals.iter().map(CanalSpec::into_canal).collect());
        let rules = Self {
            alliances: parsed.alliances,
            powers: parsed.powers,
            units: parsed.units,
            structures: parsed.structures,
            techs: parsed.techs,
            board,
            victory_cities_to_win: victory_cities_to_win.clone(),
            options,
        };
        crate::domain::api::impls::catalogs::validate_catalogs(&rules)?;
        Ok(rules)
    }

    /// Clone catalog values back into OpenAPI string-keyed maps (builders / assemble).
    pub(crate) fn to_wire_maps(&self) -> CatalogWireMaps {
        CatalogWireMaps {
            alliances: openapi_gen::RulesOverlayAlliances {
                additional_properties: self.alliances.iter().map(|(id, entry)| (id.get().to_string(), entry.to_api())).collect(),
            },
            powers: openapi_gen::RulesOverlayPowers {
                additional_properties: self.powers.iter().map(|(id, entry)| (id.get().to_string(), entry.to_api())).collect(),
            },
            units: openapi_gen::RulesOverlayUnits {
                additional_properties: self.units.iter().map(|(id, entry)| (id.get().to_string(), entry.to_api())).collect(),
            },
            structures: openapi_gen::RulesOverlayStructures {
                additional_properties: self.structures.iter().map(|(id, entry)| (id.get().to_string(), entry.to_api())).collect(),
            },
            techs: openapi_gen::RulesOverlayTechs {
                additional_properties: self.techs.iter().map(|(id, entry)| (id.get().to_string(), entry.to_api())).collect(),
            },
            territories: openapi_gen::BoardOverlayTerritories {
                additional_properties: self.board.territories.iter().map(|(id, entry)| (id.get().to_string(), entry.to_api())).collect(),
            },
        }
    }

    pub fn alliance(&self, id: AllianceId) -> Option<&Alliance> {
        self.alliances.get(&id)
    }

    pub fn expect_alliance(&self, id: AllianceId) -> &Alliance {
        self.alliance(id).unwrap_or_else(|| panic!("unknown alliance `{id}`"))
    }

    pub fn try_alliance(&self, id: AllianceId) -> Result<&Alliance, ValidateError> {
        self.alliance(id).ok_or(ValidateError::UnknownAllianceId(id))
    }

    pub fn power(&self, id: PowerId) -> Option<&Power> {
        self.powers.get(&id)
    }

    pub fn expect_power(&self, id: PowerId) -> &Power {
        self.power(id).unwrap_or_else(|| panic!("unknown power `{id}`"))
    }

    pub fn try_power(&self, id: PowerId) -> Result<&Power, ValidateError> {
        self.power(id).ok_or(ValidateError::UnknownPower(id))
    }

    pub fn territory(&self, id: TerritoryId) -> Option<&Territory> {
        self.board.territory(id)
    }

    pub fn expect_territory(&self, id: TerritoryId) -> &Territory {
        self.board.expect_territory(id)
    }

    pub fn try_territory(&self, id: TerritoryId) -> Result<&Territory, ValidateError> {
        self.territory(id).ok_or(ValidateError::UnknownTerritory(id))
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.get(&id)
    }

    pub fn expect_unit(&self, id: UnitId) -> &Unit {
        self.unit(id).unwrap_or_else(|| panic!("unknown unit `{id}`"))
    }

    pub fn try_unit(&self, id: UnitId) -> Result<&Unit, ValidateError> {
        self.unit(id).ok_or(ValidateError::UnknownUnit(id))
    }

    pub fn structure(&self, id: StructureId) -> Option<&Structure> {
        self.structures.get(&id)
    }

    pub fn expect_structure(&self, id: StructureId) -> &Structure {
        self.structure(id).unwrap_or_else(|| panic!("unknown structure `{id}`"))
    }

    pub fn try_structure(&self, id: StructureId) -> Result<&Structure, ValidateError> {
        self.structure(id).ok_or(ValidateError::UnknownStructure(id))
    }

    pub fn tech(&self, id: TechId) -> Option<&Tech> {
        self.techs.get(&id)
    }

    pub fn expect_tech(&self, id: TechId) -> &Tech {
        self.tech(id).unwrap_or_else(|| panic!("unknown tech `{id}`"))
    }

    pub fn try_tech(&self, id: TechId) -> Result<&Tech, ValidateError> {
        self.tech(id).ok_or(ValidateError::UnknownTech(id))
    }

    pub fn iter_alliances(&self) -> impl Iterator<Item = AllianceId> + '_ {
        self.alliances.keys().copied()
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = PowerId> + '_ {
        self.powers.keys().copied()
    }

    pub fn iter_units(&self) -> impl Iterator<Item = &Unit> + '_ {
        self.units.values()
    }

    pub fn iter_territories(&self) -> impl Iterator<Item = TerritoryId> + '_ {
        self.board.iter_territories()
    }

    pub fn iter_structures(&self) -> impl Iterator<Item = &Structure> + '_ {
        self.structures.values()
    }

    pub fn iter_techs(&self) -> impl Iterator<Item = &Tech> + '_ {
        self.techs.values()
    }

    /// The next power among present power ids sorted ascending, wrapping to the first.
    pub fn next_power_after(&self, power: PowerId) -> PowerId {
        let ids: Vec<PowerId> = self.powers.keys().copied().collect();
        let Some(pos) = ids.iter().position(|id| *id == power) else {
            panic!("unknown power `{power}` in next_power_after");
        };
        ids[(pos + 1) % ids.len()]
    }

    /// Highest power id plus one, or `0` when empty — used to size dense IPC wallets.
    pub fn power_index_span(&self) -> usize {
        self.powers.keys().next_back().map(|id| id.as_usize() + 1).unwrap_or(0)
    }
}

impl PartialEq for Rules {
    fn eq(&self, other: &Self) -> bool {
        self.alliances == other.alliances
            && self.powers == other.powers
            && self.units == other.units
            && self.structures == other.structures
            && self.techs == other.techs
            && self.board == other.board
            && self.victory_cities_to_win == other.victory_cities_to_win
            && serde_json::to_value(&self.options).ok() == serde_json::to_value(&other.options).ok()
    }
}

fn pairs_from_openapi_edges(edges: &[Vec<openapi_gen::TerritoryId>]) -> Vec<(TerritoryId, TerritoryId)> {
    edges.iter().filter(|pair| pair.len() == 2).map(|pair| (TerritoryId::new(pair[0]), TerritoryId::new(pair[1]))).collect()
}

fn parse_victory_cities_to_win(wire: &openapi_gen::RulesOverlayVictoryCitiesToWin) -> BTreeMap<AllianceId, u16> {
    wire.additional_properties.iter().filter_map(|(key, &threshold)| key.parse::<u16>().ok().map(|id| (AllianceId::new(id), threshold))).collect()
}

fn canals_from_openapi(canals: Option<&openapi_gen::BoardOverlayCanals>) -> Vec<CanalSpec> {
    let mut out = Vec::new();
    let Some(canals) = canals else {
        return out;
    };
    for (id, canal) in &canals.additional_properties {
        if canal.endpoints.len() != 2 {
            continue;
        }
        out.push(CanalSpec::with_id(
            id.clone(),
            canal.name.clone(),
            TerritoryId::new(canal.endpoints[0]),
            TerritoryId::new(canal.endpoints[1]),
            canal.controllers.iter().copied().map(TerritoryId::new),
        ));
    }
    out
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::test::wire_stack_carrier;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{Power, Territory, TerritoryTrait};
    use crate::domain::catalog::test::{UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis, power_red, powers_red};
    use crate::domain::rules::test::GameConfigBuilder;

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
        assert_eq!(game_config.rules.board.territories.additional_properties.len(), 3);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        assert_eq!(rules.board.neighbors(TerritoryId::new(0)).len(), 1);
        let eastland = rules.try_territory(TerritoryId::new(0)).map(|t| t.clone()).unwrap();
        assert!(eastland.has_trait(TerritoryTrait::VictoryCity));
    }

    #[test]
    fn example_tiny_json_roundtrip() {
        let game_config = GameConfig::example_tiny();
        let strings = GameConfig::example_tiny_strings();
        let json = game_config.to_json_pretty().expect("serialize");
        assert!(json.contains("\"structures\""));
        assert!(json.contains("\"setup\""));
        assert!(json.contains("\"units\""));
        let strings_json = serde_json::to_string(&strings).expect("serialize strings");
        let (roundtrip, roundtrip_strings) = GameConfig::from_json_with_strings(&json, &strings_json).expect("deserialize");
        assert_eq!(roundtrip.name, game_config.name);
        assert_eq!(
            roundtrip.rules.powers.additional_properties.len(),
            game_config.rules.powers.additional_properties.len()
        );
        assert_eq!(
            roundtrip.setup.units.additional_properties.len(),
            game_config.setup.units.additional_properties.len()
        );
        assert_eq!(
            roundtrip.try_rules().unwrap().victory_cities_to_win,
            game_config.try_rules().unwrap().victory_cities_to_win
        );
        assert_eq!(roundtrip_strings, strings);
    }

    #[test]
    fn loads_tiny_config() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../test_config/tiny.json");
        let json = std::fs::read_to_string(path).expect("read tiny.json");
        let game_config: GameConfig = serde_json::from_str(&json).expect("deserialize tiny.json");
        assert_eq!(game_config.name, "tiny");
        assert_eq!(game_config.rules.powers.additional_properties.len(), 2);
        assert_eq!(game_config.setup.units.additional_properties.len(), 3);
        let rules = game_config.try_rules().expect("project rules");
        assert_eq!(rules.board.territory_count(), 3);
        assert_eq!(rules.victory_cities_to_win.len(), 2);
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
        use crate::domain::api::openapi_gen::TerritoryKind;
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
        use std::sync::Arc;

        let game_config = GameConfig::example_tiny();
        let rules = Arc::new(game_config.try_rules().expect("validated"));
        let state = GameState::from_game_config(rules.clone(), &game_config.setup);
        assert_eq!(state.structures.iter().count(), 1);
        let eastland = rules.expect_territory(TerritoryId::new(0)).clone();
        let placement = state.structure_at(eastland.id).expect("IC on Eastland");
        assert_eq!(GameConfig::example_tiny_strings().structure_name(placement.structure), "Industrial Complex");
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
