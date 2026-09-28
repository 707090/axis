use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::domain::api::openapi_gen;
use crate::domain::board::{BoardTopology, Canal, CanalSpec};
use crate::domain::catalog::{AllianceId, CatalogResolved, CatalogStrings, Catalogs, TerritoryId};
use crate::domain::ruleset::{Ruleset, ValidateError, validate_wire_setup};
use crate::domain::stack::PlacedUnitStacks;
use crate::domain::structure::PlacedStructures;

#[cfg(any(test, feature = "test-support"))]
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, Unit};
#[cfg(any(test, feature = "test-support"))]
use crate::domain::catalog::StructureId;

#[derive(Debug)]
pub enum GameConfigLoadError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Strings(crate::domain::catalog::RulesetStringsLoadError),
    Invalid(Vec<ValidateError>),
}

impl fmt::Display for GameConfigLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GameConfigLoadError::Io(err) => write!(f, "failed to read game config: {err}"),
            GameConfigLoadError::Json(err) => write!(f, "failed to parse game config JSON: {err}"),
            GameConfigLoadError::Strings(err) => write!(f, "{err}"),
            GameConfigLoadError::Invalid(errors) => {
                write!(f, "game config failed validation ({} errors)", errors.len())?;
                for err in errors {
                    write!(f, "\n  - {err}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for GameConfigLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            GameConfigLoadError::Io(err) => Some(err),
            GameConfigLoadError::Json(err) => Some(err),
            GameConfigLoadError::Strings(err) => Some(err),
            GameConfigLoadError::Invalid(_) => None,
        }
    }
}

impl From<std::io::Error> for GameConfigLoadError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for GameConfigLoadError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

/// Engine view of a composed [`openapi_gen::GameConfig`]: catalogs + board/setup.
/// Frontend-only fields (`geometry`) are dropped; behavioral flags live on
/// [`crate::domain::GameOptions`] / the composed document's `optional_rules`.
///
/// Call [`Self::ruleset`] to resolve a borrowed [`Ruleset`].
#[derive(Clone, Debug)]
pub struct EngineGameConfig {
    pub catalogs: Catalogs,
    pub strings: CatalogStrings,
    pub name: String,
    pub unit_setup: BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
    pub structure_setup: BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
    pub victory_cities_to_win: BTreeMap<AllianceId, u16>,
    edges: Vec<(TerritoryId, TerritoryId)>,
    canals: Vec<CanalSpec>,
}

impl EngineGameConfig {
    pub fn from_openapi(file: openapi_gen::GameConfig, strings: CatalogStrings) -> Result<Self, Vec<ValidateError>> {
        Self::from_game_config(file, strings)
    }

    /// Project a composed GameConfig document (Value) into the engine view, dropping `geometry`.
    pub fn from_composed_document(doc: &serde_json::Value, strings: CatalogStrings) -> Result<Self, GameConfigLoadError> {
        let file: openapi_gen::GameConfig = serde_json::from_value(doc.clone())?;
        Self::from_game_config(file, strings).map_err(GameConfigLoadError::Invalid)
    }

    /// Load GameConfig JSON plus a companion strings JSON document.
    pub fn from_json_with_strings(ruleset_json: &str, strings_json: &str) -> Result<Self, GameConfigLoadError> {
        let strings = CatalogStrings::from_json(strings_json).map_err(GameConfigLoadError::Json)?;
        Self::from_json_slice_with_strings(ruleset_json.as_bytes(), strings)
    }

    /// Prefer [`Self::from_json_with_strings`] or [`Self::from_json_path`] so display names load too.
    pub fn from_json(json: &str) -> Result<Self, GameConfigLoadError> {
        Self::from_json_slice_with_strings(json.as_bytes(), CatalogStrings::default())
    }

    pub fn from_json_slice(json: &[u8]) -> Result<Self, GameConfigLoadError> {
        Self::from_json_slice_with_strings(json, CatalogStrings::default())
    }

    pub fn from_json_slice_with_strings(json: &[u8], strings: CatalogStrings) -> Result<Self, GameConfigLoadError> {
        let file: openapi_gen::GameConfig = serde_json::from_slice(json)?;
        Self::from_game_config(file, strings).map_err(GameConfigLoadError::Invalid)
    }

    pub fn from_json_path(path: impl AsRef<std::path::Path>) -> Result<Self, GameConfigLoadError> {
        let path = path.as_ref();
        let json = std::fs::read_to_string(path)?;
        let strings_path = CatalogStrings::path_for_ruleset(path);
        let strings = CatalogStrings::from_json_path(&strings_path).map_err(GameConfigLoadError::Strings)?;
        Self::from_json_slice_with_strings(json.as_bytes(), strings)
    }

    /// Catalog-resolved ruleset view (board, unit setup, and structure setup use defs).
    pub fn try_ruleset(&self) -> Result<Ruleset<'_>, Vec<ValidateError>> {
        let mut errors = validate_wire_setup(&self.catalogs, &self.unit_setup, &self.structure_setup);
        if !errors.is_empty() {
            return Err(errors);
        }

        let unit_setup = PlacedUnitStacks::from_wire(&self.catalogs, &self.unit_setup).expect("wire setup validated");
        let structure_setup = PlacedStructures::from_wire(&self.catalogs, &self.structure_setup).expect("wire setup validated");
        let mut board = BoardTopology::new(&self.catalogs, self.edges.iter().copied());
        board.set_canals(self.canals.iter().map(|canal| canal.resolve(&self.catalogs)).collect());

        let ruleset = Ruleset {
            name: &self.name,
            board,
            unit_setup,
            structure_setup,
            victory_cities_to_win: self.victory_cities_to_win.clone(),
        };
        if let Err(mut ruleset_errors) = ruleset.validate(&self.catalogs) {
            errors.append(&mut ruleset_errors);
        }
        if errors.is_empty() { Ok(ruleset) } else { Err(errors) }
    }

    /// Catalog-resolved ruleset view. Panics if the engine config failed validation.
    pub fn ruleset(&self) -> Ruleset<'_> {
        self.try_ruleset().expect("EngineGameConfig must be validated before calling ruleset()")
    }

    pub fn canals(&self) -> &[CanalSpec] {
        &self.canals
    }

    pub fn to_file(&self) -> openapi_gen::GameConfig {
        let ruleset = self.ruleset();
        let mut edges = Vec::new();
        let mut seen = BTreeSet::new();
        for territory in self.catalogs.iter_territories() {
            for neighbor in ruleset.board.neighbors(territory.id) {
                let (lo, hi) = if territory.id <= neighbor.id {
                    (territory.id, neighbor.id)
                } else {
                    (neighbor.id, territory.id)
                };
                if seen.insert((lo, hi)) {
                    edges.push(vec![lo.get(), hi.get()]);
                }
            }
        }
        let canals = {
            let mut additional_properties = BTreeMap::new();
            for canal in ruleset.board.canals() {
                additional_properties.insert(canal.id.clone(), canal_to_openapi(canal));
            }
            if additional_properties.is_empty() {
                None
            } else {
                Some(openapi_gen::BoardTopologyOverlayCanals { additional_properties })
            }
        };
        openapi_gen::GameConfig {
            catalogs: self.catalogs.to_openapi_maps(),
            ruleset: openapi_gen::Ruleset {
                name: self.name.clone(),
                board: openapi_gen::BoardTopology { edges, canals },
                unit_setup: crate::domain::api::convert::ruleset_unit_setup_to_wire(&self.unit_setup),
                structure_setup: crate::domain::api::convert::ruleset_structure_setup_to_wire(&self.structure_setup),
                victory_cities_to_win: openapi_gen::RulesetOverlayVictoryCitiesToWin {
                    additional_properties: self.victory_cities_to_win.iter().map(|(alliance, threshold)| (alliance.get().to_string(), *threshold)).collect(),
                },
            },
            geometry: None,
            optional_rules: None,
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.to_file())
    }

    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        if let Err(mut catalog_errors) = self.catalogs.validate() {
            errors.append(&mut catalog_errors);
        }
        if let Err(mut string_errors) = self.strings.validate_against(&self.catalogs) {
            errors.append(&mut string_errors);
        }
        if let Err(mut ruleset_errors) = self.try_ruleset() {
            errors.append(&mut ruleset_errors);
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    fn from_game_config(file: openapi_gen::GameConfig, strings: CatalogStrings) -> Result<Self, Vec<ValidateError>> {
        let mut errors = Vec::new();

        let edges = pairs_from_openapi_edges(&file.ruleset.board.edges, &mut errors);
        let canals = canals_from_openapi(file.ruleset.board.canals.as_ref(), &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }

        let unit_setup = match crate::domain::api::convert::parse_ruleset_unit_setup(&file.ruleset.unit_setup) {
            Ok(setup) => setup,
            Err(_) => {
                errors.push(ValidateError::UnknownTerritory(TerritoryId::new(u16::MAX)));
                return Err(errors);
            }
        };
        let structure_setup = match crate::domain::api::convert::parse_ruleset_structure_setup(&file.ruleset.structure_setup) {
            Ok(setup) => setup,
            Err(_) => {
                errors.push(ValidateError::UnknownTerritory(TerritoryId::new(u16::MAX)));
                return Err(errors);
            }
        };

        let catalogs = match Catalogs::from_openapi_maps(
            file.catalogs.alliances,
            file.catalogs.powers,
            file.catalogs.units,
            file.catalogs.territories,
            file.catalogs.structures,
        ) {
            Ok(catalogs) => catalogs,
            Err(mut catalog_errors) => {
                errors.append(&mut catalog_errors);
                return Err(errors);
            }
        };

        let (victory_cities_to_win, parse_errors) = parse_victory_cities_to_win(&file.ruleset.victory_cities_to_win);
        errors.extend(parse_errors);

        let loaded = Self {
            catalogs,
            strings,
            name: file.ruleset.name,
            unit_setup,
            structure_setup,
            victory_cities_to_win,
            edges,
            canals,
        };

        if let Err(mut string_errors) = loaded.strings.validate_against(&loaded.catalogs) {
            errors.append(&mut string_errors);
        }
        if let Err(mut ruleset_errors) = loaded.try_ruleset() {
            errors.append(&mut ruleset_errors);
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        Ok(loaded)
    }
}

#[cfg(any(test, feature = "test-support"))]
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
            if crate::domain::api::convert::wire_stack_count(&stack) > 0 {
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

        let loaded = Self {
            catalogs,
            strings: CatalogStrings::default(),
            name: name.into(),
            unit_setup,
            structure_setup,
            victory_cities_to_win,
            edges,
            canals: Vec::new(),
        };

        if let Err(mut ruleset_errors) = loaded.try_ruleset() {
            errors.append(&mut ruleset_errors);
        }
        if errors.is_empty() { Ok(loaded) } else { Err(errors) }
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

        let mut loaded = Self::from_parts(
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
                (EASTLAND, crate::domain::api::convert::wire_stack_new(RED, INFANTRY, 3)),
                (EASTLAND, crate::domain::api::convert::wire_stack_aircraft(RED, FIGHTER, 1, 4)),
                (WESTLAND, crate::domain::api::convert::wire_stack_new(BLUE, INFANTRY, 2)),
                (NARROW_SEA, crate::domain::api::convert::wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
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
        loaded.set_strings(strings);
        loaded.validate().expect("example ruleset strings must be valid");
        loaded
    }
}

fn pairs_from_openapi_edges(edges: &[Vec<openapi_gen::TerritoryId>], errors: &mut Vec<ValidateError>) -> Vec<(TerritoryId, TerritoryId)> {
    let mut out = Vec::new();
    for (index, pair) in edges.iter().enumerate() {
        if pair.len() != 2 {
            errors.push(ValidateError::EdgeLength { index, len: pair.len() });
            continue;
        }
        out.push((TerritoryId::new(pair[0]), TerritoryId::new(pair[1])));
    }
    out
}

fn parse_victory_cities_to_win(wire: &openapi_gen::RulesetOverlayVictoryCitiesToWin) -> (BTreeMap<AllianceId, u16>, Vec<ValidateError>) {
    let mut thresholds = BTreeMap::new();
    let mut errors = Vec::new();
    for (key, threshold) in &wire.additional_properties {
        let alliance = match key.parse::<u16>() {
            Ok(id) => AllianceId::new(id),
            Err(_) => {
                errors.push(ValidateError::InvalidVictoryCitiesKey(key.clone()));
                continue;
            }
        };
        thresholds.insert(alliance, *threshold);
    }
    (thresholds, errors)
}

fn canal_to_openapi(canal: &Canal<'_>) -> openapi_gen::Canal {
    let (a, b) = canal.endpoints();
    openapi_gen::Canal {
        name: canal.name.clone(),
        endpoints: vec![a.id.get(), b.id.get()],
        controllers: canal.controllers.iter().map(|c| c.id.get()).collect(),
    }
}

fn canals_from_openapi(canals: Option<&openapi_gen::BoardTopologyOverlayCanals>, errors: &mut Vec<ValidateError>) -> Vec<CanalSpec> {
    let mut out = Vec::new();
    let Some(canals) = canals else {
        return out;
    };
    for (id, canal) in &canals.additional_properties {
        if canal.endpoints.len() != 2 {
            errors.push(ValidateError::CanalEndpointLength {
                name: canal.name.clone(),
                len: canal.endpoints.len(),
            });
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
