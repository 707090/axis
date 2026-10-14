use std::collections::BTreeMap;
use std::fmt;

pub use crate::domain::api::openapi_gen::GameConfig;
use crate::domain::catalog::{CatalogResolved, CatalogStrings, GameConfigStrings};
use crate::domain::research::ResearchRules;
use crate::domain::rules::{Rules, ValidateError};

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
    /// Project owned domain [`Rules`] from wire `rules` (rules, board, victory, options).
    ///
    /// Does not read `setup` — starting placements are init-only from wire [`Setup`](openapi_gen::Setup).
    pub fn try_rules(&self) -> Result<Rules, Vec<ValidateError>> {
        Rules::try_from_wire(&self.rules)
    }

    /// Validate rules projection, setup, and locale string packs.
    ///
    /// Requires locale `en` (see TODO on request-scoped locale) and validates every present pack
    /// against rules.
    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        let rules = self.try_rules()?;
        if let Err(errors) = self.setup.validate(&rules) {
            return Err(errors);
        }
        let mut errors = Vec::new();
        if let Some(research) = rules.options.as_ref().and_then(|r| r.research.as_ref()) {
            if let Err(err) = ResearchRules::from_wire(&rules, research) {
                errors.push(err);
            }
        }
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        if let Err(mut string_errors) = Self::validate_strings(&rules, self.strings.as_ref(), "en") {
            errors.append(&mut string_errors);
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// Ensure `required_locale` is present and every pack is complete against `rules`.
    fn validate_strings(rules: &Rules, packs: Option<&GameConfigStrings>, required_locale: &str) -> Result<(), Vec<ValidateError>> {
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
            if let Err(mut pack_errors) = pack.validate_against(rules) {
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

    /// Load GameConfig JSON and validate a companion strings pack against its rules.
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

#[cfg(any(test, feature = "test-support"))]
pub mod test;
