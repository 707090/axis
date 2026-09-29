use std::collections::BTreeMap;
use std::fmt;

use crate::domain::api::openapi_gen;
use crate::domain::board::{BoardTopology, CanalSpec};
use crate::domain::catalog::{AllianceId, CatalogResolved, CatalogStrings, Catalogs, TerritoryId};
use crate::domain::ruleset::{Ruleset, ValidateError, validate_wire_setup};
use crate::domain::stack::PlacedUnitStacks;
use crate::domain::structure::PlacedStructures;

#[derive(Debug)]
pub enum GameConfigLoadError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(Vec<ValidateError>),
}

impl fmt::Display for GameConfigLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GameConfigLoadError::Io(err) => write!(f, "failed to read game config: {err}"),
            GameConfigLoadError::Json(err) => write!(f, "failed to parse game config JSON: {err}"),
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

/// OpenAPI [`GameConfig`](openapi_gen::GameConfig) plus the id-keyed catalog projection a session borrows.
///
/// Scenario rules stay on [`Self::game_config`]. [`try_ruleset`] projects that document into a [`Ruleset`].
/// Display strings stay outside this type (server `GameEntry`, client packs).
#[derive(Clone, Debug)]
pub struct LoadedGameConfig {
    pub game_config: openapi_gen::GameConfig,
    pub catalogs: Catalogs,
}

impl LoadedGameConfig {
    pub fn try_new(game_config: openapi_gen::GameConfig) -> Result<Self, Vec<ValidateError>> {
        let catalogs = validate_game_config(&game_config)?;
        Ok(Self { game_config, catalogs })
    }

    pub fn from_openapi(file: openapi_gen::GameConfig) -> Result<Self, Vec<ValidateError>> {
        Self::try_new(file)
    }

    /// Project a composed GameConfig document (Value) into the loaded view, keeping `geometry` and `optional_rules`.
    pub fn from_composed_document(doc: &serde_json::Value) -> Result<Self, GameConfigLoadError> {
        let file: openapi_gen::GameConfig = serde_json::from_value(doc.clone())?;
        Self::try_new(file).map_err(GameConfigLoadError::Invalid)
    }

    /// Load GameConfig JSON and validate a companion strings pack against its catalogs.
    ///
    /// Strings are not stored here — callers that need display names keep the returned [`CatalogStrings`].
    pub fn from_json_with_strings(ruleset_json: &str, strings_json: &str) -> Result<(Self, CatalogStrings), GameConfigLoadError> {
        let loaded = Self::from_json(ruleset_json)?;
        let strings = CatalogStrings::from_json(strings_json).map_err(GameConfigLoadError::Json)?;
        if let Err(errors) = strings.validate_against(&loaded.catalogs) {
            return Err(GameConfigLoadError::Invalid(errors));
        }
        Ok((loaded, strings))
    }

    pub fn from_json(json: &str) -> Result<Self, GameConfigLoadError> {
        Self::from_json_slice(json.as_bytes())
    }

    pub fn from_json_slice(json: &[u8]) -> Result<Self, GameConfigLoadError> {
        let game_config: openapi_gen::GameConfig = serde_json::from_slice(json)?;
        Self::try_new(game_config).map_err(GameConfigLoadError::Invalid)
    }

    pub fn from_json_path(path: impl AsRef<std::path::Path>) -> Result<Self, GameConfigLoadError> {
        let json = std::fs::read_to_string(path)?;
        Self::from_json_slice(json.as_bytes())
    }

    /// Catalog-resolved ruleset view. Panics if the document failed validation.
    pub fn ruleset(&self) -> Ruleset<'_> {
        ruleset(&self.game_config, &self.catalogs)
    }

    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        validate_game_config(&self.game_config).map(|_| ())
    }

    pub fn to_file(&self) -> openapi_gen::GameConfig {
        self.game_config.clone()
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.game_config)
    }
}

/// Project id-keyed catalogs from an OpenAPI game config.
pub fn try_catalogs(game_config: &openapi_gen::GameConfig) -> Result<Catalogs, Vec<ValidateError>> {
    Catalogs::from_openapi_maps(
        game_config.catalogs.alliances.clone(),
        game_config.catalogs.powers.clone(),
        game_config.catalogs.units.clone(),
        game_config.catalogs.territories.clone(),
        game_config.catalogs.structures.clone(),
    )
}

/// Project a catalog-resolved [`Ruleset`] from an OpenAPI game config.
///
/// `catalogs` must be the projection of `game_config.catalogs` ([`try_catalogs`]). The returned
/// ruleset borrows those catalogs; the name and victory thresholds are owned copies.
pub fn try_ruleset<'a>(game_config: &openapi_gen::GameConfig, catalogs: &'a Catalogs) -> Result<Ruleset<'a>, Vec<ValidateError>> {
    let mut errors = Vec::new();
    let edges = pairs_from_openapi_edges(&game_config.ruleset.board.edges, &mut errors);
    let canals = canals_from_openapi(game_config.ruleset.board.canals.as_ref(), &mut errors);
    let (victory_cities_to_win, parse_errors) = parse_victory_cities_to_win(&game_config.ruleset.victory_cities_to_win);
    errors.extend(parse_errors);

    let unit_setup = match crate::domain::api::convert::parse_ruleset_unit_setup(&game_config.ruleset.unit_setup) {
        Ok(setup) => setup,
        Err(_) => {
            errors.push(ValidateError::UnknownTerritory(TerritoryId::new(u16::MAX)));
            return Err(errors);
        }
    };
    let structure_setup = match crate::domain::api::convert::parse_ruleset_structure_setup(&game_config.ruleset.structure_setup) {
        Ok(setup) => setup,
        Err(_) => {
            errors.push(ValidateError::UnknownTerritory(TerritoryId::new(u16::MAX)));
            return Err(errors);
        }
    };

    errors.extend(validate_wire_setup(catalogs, &unit_setup, &structure_setup));
    errors.extend(BoardTopology::validate_edges(catalogs, &edges));
    if !errors.is_empty() {
        return Err(errors);
    }

    let unit_setup = PlacedUnitStacks::from_wire(catalogs, &unit_setup).expect("wire setup validated");
    let structure_setup = PlacedStructures::from_wire(catalogs, &structure_setup).expect("wire setup validated");
    let mut board = BoardTopology::new(catalogs, edges.iter().copied());
    board.set_canals(canals.iter().map(|canal| canal.resolve(catalogs)).collect());

    let ruleset = Ruleset {
        name: game_config.ruleset.name.clone(),
        board,
        unit_setup,
        structure_setup,
        victory_cities_to_win,
    };
    if let Err(mut ruleset_errors) = ruleset.validate(catalogs) {
        errors.append(&mut ruleset_errors);
    }
    if errors.is_empty() { Ok(ruleset) } else { Err(errors) }
}

/// [`try_ruleset`] for a document that has already been validated.
pub fn ruleset<'a>(game_config: &openapi_gen::GameConfig, catalogs: &'a Catalogs) -> Ruleset<'a> {
    try_ruleset(game_config, catalogs).expect("GameConfig must be validated before calling ruleset()")
}

/// Validate catalogs and the ruleset projection.
///
/// On success, returns the catalog projection so callers can keep the borrow [`try_ruleset`] needs.
/// Display-string checks stay with the caller ([`CatalogStrings::validate_against`]).
pub fn validate_game_config(game_config: &openapi_gen::GameConfig) -> Result<Catalogs, Vec<ValidateError>> {
    let mut errors = Vec::new();
    let catalogs = match try_catalogs(game_config) {
        Ok(catalogs) => catalogs,
        Err(mut catalog_errors) => {
            errors.append(&mut catalog_errors);
            return Err(errors);
        }
    };
    if let Err(mut ruleset_errors) = try_ruleset(game_config, &catalogs) {
        errors.append(&mut ruleset_errors);
    }
    if errors.is_empty() { Ok(catalogs) } else { Err(errors) }
}

/// Build an OpenAPI game-config document from already-parsed catalog and ruleset pieces.
pub(crate) fn assemble_game_config(
    catalogs: &Catalogs,
    name: impl Into<String>,
    edges: impl IntoIterator<Item = (TerritoryId, TerritoryId)>,
    canals: &[CanalSpec],
    unit_setup: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
    structure_setup: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
    victory_cities_to_win: &BTreeMap<AllianceId, u16>,
) -> openapi_gen::GameConfig {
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
            Some(openapi_gen::BoardTopologyOverlayCanals { additional_properties })
        }
    };
    openapi_gen::GameConfig {
        catalogs: catalogs.to_openapi_maps(),
        ruleset: openapi_gen::Ruleset {
            name: name.into(),
            board: openapi_gen::BoardTopology { edges: wire_edges, canals },
            unit_setup: crate::domain::api::convert::ruleset_unit_setup_to_wire(unit_setup),
            structure_setup: crate::domain::api::convert::ruleset_structure_setup_to_wire(structure_setup),
            victory_cities_to_win: openapi_gen::RulesetOverlayVictoryCitiesToWin {
                additional_properties: victory_cities_to_win.iter().map(|(alliance, threshold)| (alliance.get().to_string(), *threshold)).collect(),
            },
        },
        geometry: None,
        optional_rules: None,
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

#[cfg(any(test, feature = "test-support"))]
pub mod test;
