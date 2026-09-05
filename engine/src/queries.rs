//! Client-facing query helpers over OpenAPI JSON (used by the WASM ABI).

use crate::action::BattleKind;
use crate::domain::api::convert::{ConvertError, game_state_from_openapi};
use crate::domain::api::openapi_gen;
use crate::domain::loaded::{LoadedRuleset, RulesetLoadError};

#[derive(Debug)]
pub enum QueryError {
    Ruleset(RulesetLoadError),
    Json(serde_json::Error),
    Convert(ConvertError),
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryError::Ruleset(err) => write!(f, "{err}"),
            QueryError::Json(err) => write!(f, "{err}"),
            QueryError::Convert(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for QueryError {}

impl From<RulesetLoadError> for QueryError {
    fn from(err: RulesetLoadError) -> Self {
        Self::Ruleset(err)
    }
}

impl From<serde_json::Error> for QueryError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

impl From<ConvertError> for QueryError {
    fn from(err: ConvertError) -> Self {
        Self::Convert(err)
    }
}

fn battle_kind_to_openapi(kind: BattleKind) -> openapi_gen::BattleKind {
    match kind {
        BattleKind::Amphibious => openapi_gen::BattleKind::Amphibious,
        BattleKind::StrategicBombing => openapi_gen::BattleKind::StrategicBombing,
        BattleKind::Regular => openapi_gen::BattleKind::Regular,
    }
}

/// Load catalogs + board from a ruleset JSON document (`RulesetFile`).
pub fn load_ruleset_json(ruleset_json: &str) -> Result<LoadedRuleset, QueryError> {
    Ok(LoadedRuleset::from_json(ruleset_json)?)
}

fn decode_live_state<'a>(loaded: &'a LoadedRuleset, state_json: &str) -> Result<crate::domain::state::GameState<'a>, QueryError> {
    let wire: openapi_gen::GameState = serde_json::from_str(state_json)?;
    Ok(game_state_from_openapi(&loaded.catalogs, &wire)?)
}

/// Reconstruct live state from wire JSON and return OpenAPI `PendingBattle` values.
pub fn pending_battles_json(loaded: &LoadedRuleset, state_json: &str) -> Result<Vec<openapi_gen::PendingBattle>, QueryError> {
    let live = decode_live_state(loaded, state_json)?;
    Ok(live
        .pending_battles(&loaded.ruleset.board)
        .into_iter()
        .map(|battle| openapi_gen::PendingBattle {
            territory: battle.territory.get(),
            kind: battle_kind_to_openapi(battle.kind),
        })
        .collect())
}

/// Reconstruct live state from wire JSON and return OpenAPI `MobilizationSite` values.
pub fn mobilization_sites_json(loaded: &LoadedRuleset, state_json: &str) -> Result<Vec<openapi_gen::MobilizationSite>, QueryError> {
    let live = decode_live_state(loaded, state_json)?;
    Ok(crate::domain::structure::mobilization_sites(&live)
        .into_iter()
        .map(|site| openapi_gen::MobilizationSite {
            territory: site.territory.id.get(),
            capacity: site.capacity,
            damage: site.placement.damage,
        })
        .collect())
}
