use std::collections::BTreeMap;
use std::fmt;

pub use crate::domain::api::openapi_gen::GameConfig;
use crate::domain::api::openapi_gen::{self};
use crate::domain::board::{BoardTopology, CanalSpec};
use crate::domain::catalog::{CatalogResolved, CatalogStrings, Catalogs, GameConfigStrings, TerritoryId};
use crate::domain::research::ResearchRules;
use crate::domain::rules::Rules;
use crate::domain::ruleset::{Ruleset, ValidateError};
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

impl GameConfig {
    /// Project owned domain [`Rules`] from wire `rules` (catalogs, board, victory, options).
    ///
    /// Does not read `setup` — starting placements are init-only from wire [`Setup`](openapi_gen::Setup).
    pub fn try_rules(&self) -> Result<Rules, Vec<ValidateError>> {
        Rules::try_from_wire(&self.rules)
    }

    /// Id-keyed catalog view borrowing this document's catalog maps under `rules`.
    ///
    /// Transitional: prefer [`Self::try_rules`] / [`Rules`] lookups; this projects [`Catalogs`] for
    /// call sites not yet rewired (PR4).
    pub fn try_catalogs(&self) -> Result<Catalogs, Vec<ValidateError>> {
        Ok(self.try_rules()?.to_catalogs())
    }

    /// Project a catalog-resolved [`Ruleset`] borrowing this document's catalogs + setup.
    pub fn try_ruleset(&self) -> Result<Ruleset, Vec<ValidateError>> {
        let rules = self.try_rules()?;
        try_ruleset_with_rules(self, &rules)
    }

    /// [`Self::try_ruleset`] for a document that has already been validated.
    pub fn ruleset(&self) -> Ruleset {
        self.try_ruleset().expect("GameConfig must be validated before calling ruleset()")
    }

    /// Validate rules projection, setup, and locale string packs.
    ///
    /// Requires locale `en` (see TODO on request-scoped locale) and validates every present pack
    /// against catalogs.
    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        let rules = self.try_rules()?;
        let catalogs = rules.to_catalogs();
        if let Err(errors) = self.setup.validate(&catalogs) {
            return Err(errors);
        }
        let mut errors = Vec::new();
        if let Some(research) = rules.options.as_ref().and_then(|r| r.research.as_ref()) {
            if let Err(err) = ResearchRules::from_wire(&catalogs, research) {
                errors.push(err);
            }
        }
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        if let Err(mut string_errors) = Self::validate_strings(&catalogs, self.strings.as_ref(), "en") {
            errors.append(&mut string_errors);
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// Ensure `required_locale` is present and every pack is complete against `catalogs`.
    fn validate_strings(catalogs: &Catalogs, packs: Option<&GameConfigStrings>, required_locale: &str) -> Result<(), Vec<ValidateError>> {
        let Some(packs) = packs else {
            return Err(vec![ValidateError::MissingStringsLocale {
                locale: required_locale.to_string(),
            }]);
        };
        let mut errors = Vec::new();
        if packs.additional_properties.get(required_locale).is_none() {
            errors.push(ValidateError::MissingStringsLocale {
                locale: required_locale.to_string(),
            });
        }
        for pack in packs.additional_properties.values() {
            if let Err(mut pack_errors) = pack.validate_against(catalogs) {
                errors.append(&mut pack_errors);
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// Deserialize and validate a GameConfig JSON document.
    pub fn from_json(json: &str) -> Result<Self, GameConfigLoadError> {
        Self::from_json_slice(json.as_bytes())
    }

    pub fn from_json_slice(json: &[u8]) -> Result<Self, GameConfigLoadError> {
        let game_config: GameConfig = serde_json::from_slice(json)?;
        game_config.validate().map_err(GameConfigLoadError::Invalid)?;
        Ok(game_config)
    }

    pub fn from_json_path(path: impl AsRef<std::path::Path>) -> Result<Self, GameConfigLoadError> {
        let json = std::fs::read_to_string(path)?;
        Self::from_json_slice(json.as_bytes())
    }

    /// Project a composed GameConfig document (Value), keeping `geometry` and `rules.options`.
    pub fn from_composed_document(doc: &serde_json::Value) -> Result<Self, GameConfigLoadError> {
        let file: GameConfig = serde_json::from_value(doc.clone())?;
        file.validate().map_err(GameConfigLoadError::Invalid)?;
        Ok(file)
    }

    /// Load GameConfig JSON and validate a companion strings pack against its catalogs.
    pub fn from_json_with_strings(ruleset_json: &str, strings_json: &str) -> Result<(Self, CatalogStrings), GameConfigLoadError> {
        let mut game_config: GameConfig = serde_json::from_str(ruleset_json).map_err(GameConfigLoadError::Json)?;
        let strings = CatalogStrings::from_json(strings_json).map_err(GameConfigLoadError::Json)?;
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        game_config.strings = Some(GameConfigStrings {
            additional_properties: BTreeMap::from([("en".to_string(), strings.clone())]),
        });
        game_config.validate().map_err(GameConfigLoadError::Invalid)?;
        Ok((game_config, strings))
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

fn try_ruleset_with_rules(game_config: &GameConfig, rules: &Rules) -> Result<Ruleset, Vec<ValidateError>> {
    let catalogs = rules.to_catalogs();
    if let Err(errors) = game_config.setup.validate(&catalogs) {
        return Err(errors);
    }

    let unit_setup = crate::domain::api::convert::parse_setup_units(&game_config.setup.units).expect("wire setup validated");
    let structure_setup = crate::domain::api::convert::parse_setup_structures(&game_config.setup.structures).expect("wire setup validated");
    let edges = pairs_from_openapi_edges(&game_config.rules.board.edges);
    let canals = canals_from_openapi(game_config.rules.board.canals.as_ref());
    let unit_setup = PlacedUnitStacks::from_wire(&catalogs, &unit_setup).expect("wire setup validated");
    let structure_setup = PlacedStructures::from_wire(&catalogs, &structure_setup).expect("wire setup validated");
    let mut board = BoardTopology::new(&catalogs, edges.iter().copied());
    board.set_canals(canals.iter().map(|canal| canal.resolve(&catalogs)).collect());

    Ok(Ruleset {
        name: game_config.name.clone(),
        board,
        unit_setup,
        structure_setup,
        victory_cities_to_win: rules.victory_cities_to_win.clone(),
    })
}

fn pairs_from_openapi_edges(edges: &[Vec<openapi_gen::TerritoryId>]) -> Vec<(TerritoryId, TerritoryId)> {
    edges.iter().filter(|pair| pair.len() == 2).map(|pair| (TerritoryId::new(pair[0]), TerritoryId::new(pair[1]))).collect()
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
