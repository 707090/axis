//! Client-facing query helpers over OpenAPI JSON (used by the WASM ABI).

use crate::action::BattleKind;
use crate::domain::api::convert::{ConvertError, game_state_from_openapi};
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{PowerId, TerritoryId};
use crate::domain::loaded::{LoadedRuleset, RulesetLoadError};
use crate::domain::ruleset::ValidateError;

#[derive(Debug)]
pub enum QueryError {
    Ruleset(RulesetLoadError),
    Json(serde_json::Error),
    Convert(ConvertError),
    Validate(ValidateError),
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryError::Ruleset(err) => write!(f, "{err}"),
            QueryError::Json(err) => write!(f, "{err}"),
            QueryError::Convert(err) => write!(f, "{err}"),
            QueryError::Validate(err) => write!(f, "{err}"),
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

impl From<ValidateError> for QueryError {
    fn from(err: ValidateError) -> Self {
        Self::Validate(err)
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

fn pending_battle_to_openapi(battle: crate::action::PendingBattle) -> openapi_gen::PendingBattle {
    openapi_gen::PendingBattle {
        territory: battle.territory.get(),
        kind: battle_kind_to_openapi(battle.kind),
    }
}

/// Reconstruct live state from wire JSON and return OpenAPI `PendingBattle` values.
pub fn pending_battles_json(loaded: &LoadedRuleset, state_json: &str) -> Result<Vec<openapi_gen::PendingBattle>, QueryError> {
    let live = decode_live_state(loaded, state_json)?;
    Ok(live.pending_battles(&loaded.ruleset.board).into_iter().map(pending_battle_to_openapi).collect())
}

/// Pending battles that may be resolved now (battle-order filtered).
pub fn resolvable_battles_json(loaded: &LoadedRuleset, state_json: &str) -> Result<Vec<openapi_gen::PendingBattle>, QueryError> {
    let live = decode_live_state(loaded, state_json)?;
    let pending = live.pending_battles(&loaded.ruleset.board);
    Ok(crate::action::resolvable_battles(&pending).into_iter().map(pending_battle_to_openapi).collect())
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

fn territory_relation(
    loaded: &LoadedRuleset,
    state_json: &str,
    territory: u16,
    power: u16,
    predicate: impl FnOnce(&crate::domain::state::GameState<'_>, crate::domain::catalog::TerritoryDef<'_>, crate::domain::catalog::PowerDef<'_>) -> bool,
) -> Result<bool, QueryError> {
    let live = decode_live_state(loaded, state_json)?;
    let territory = loaded.catalogs.territory(TerritoryId::new(territory))?;
    let power = loaded.catalogs.power(PowerId::new(power))?;
    Ok(predicate(&live, territory, power))
}

/// Whether `territory` is hostile to `power` in the reconstructed wire state.
pub fn is_territory_hostile_json(loaded: &LoadedRuleset, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
    territory_relation(loaded, state_json, territory, power, |state, territory, power| {
        state.is_territory_hostile(territory, power)
    })
}

/// Whether `territory` is friendly to `power` in the reconstructed wire state.
pub fn is_territory_friendly_json(loaded: &LoadedRuleset, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
    territory_relation(loaded, state_json, territory, power, |state, territory, power| {
        state.is_territory_friendly(territory, power)
    })
}

/// Whether `territory` is attackable by `power` in the reconstructed wire state.
pub fn is_territory_attackable_json(loaded: &LoadedRuleset, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
    territory_relation(loaded, state_json, territory, power, |state, territory, power| {
        state.is_territory_attackable(territory, power)
    })
}

fn battle_side_to_openapi(side: crate::domain::BattleSide) -> openapi_gen::BattleSide {
    match side {
        crate::domain::BattleSide::Attacker => openapi_gen::BattleSide::Attacker,
        crate::domain::BattleSide::Defender => openapi_gen::BattleSide::Defender,
    }
}

/// Required casualty side/hits plus eligible stacks for the current phase.
pub fn casualty_selection_json(loaded: &LoadedRuleset, state_json: &str) -> Result<openapi_gen::CasualtySelection, QueryError> {
    use crate::domain::api::convert::combat_hits_to_openapi;
    use crate::domain::{eligible_casualty_stacks, required_casualty_selection};

    let live = decode_live_state(loaded, state_json)?;
    let required = required_casualty_selection(&live).map(|selection| openapi_gen::RequiredCasualtySelection {
        side: battle_side_to_openapi(selection.side),
        hits: combat_hits_to_openapi(&selection.hits),
        total: selection.hits.total(),
    });
    let eligible = loaded.catalogs.stacks_ids(&eligible_casualty_stacks(&live));
    Ok(openapi_gen::CasualtySelection {
        required,
        eligible: Box::new(eligible),
    })
}

/// PowerId of the seat entitled to submit the next action.
pub fn acting_power_json(loaded: &LoadedRuleset, state_json: &str) -> Result<u16, QueryError> {
    let live = decode_live_state(loaded, state_json)?;
    Ok(live.acting_power().id.get())
}

/// Canonical bytes to Ed25519-sign for `playAction`.
pub fn action_signing_message_json(game_id: &str, history_len: u64, action_json: &str) -> Result<Vec<u8>, QueryError> {
    let action: openapi_gen::PhaseAction = serde_json::from_str(action_json)?;
    Ok(crate::domain::api::action_signing::action_signing_message(game_id, history_len, &action)?)
}
